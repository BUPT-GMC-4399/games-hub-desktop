//! The host chooses the only allowed UDP destination. A client sends to
//! localhost first, so packets from peers can never select a local port.
use crate::room::{GAME, MTU, Room};
use anyhow::{Result, ensure};
use bytes::Bytes;
use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
};
use tokio::{net::UdpSocket, sync::mpsc};
use tokio_util::sync::{CancellationToken, DropGuard};

pub struct Tunnel {
    pub port: u16,
    pub input: mpsc::Sender<(u32, Bytes)>,
    stop: CancellationToken,
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

pub fn disable(room: &Room) {
    room.tunnel.lock().take();
    if room.id == 0 {
        room.state.write().game_open = false;
    }
    room.changed();
}

pub async fn enable(room: Arc<Room>, port: u16) -> Result<()> {
    ensure!(port >= 1024, "请输入 1024 到 65535 的 UDP 端口");
    let host = room.id == 0;
    ensure!(host || room.state.read().game_open, "房主尚未开启 UDP 联机");
    let socket = if host {
        None
    } else {
        Some(UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).await?)
    };
    let (input, mut rx) = mpsc::channel(128);
    let stop = room.stop.child_token();
    *room.tunnel.lock() = Some(Tunnel {
        port,
        input,
        stop: stop.clone(),
    });
    if host {
        room.state.write().game_open = true;
    }
    room.changed();
    tokio::spawn(async move {
        let mut buf = [0; MTU + 1];
        if let Some(socket) = socket {
            let mut player: Option<SocketAddr> = None;
            loop {
                tokio::select! {
                    _=stop.cancelled()=>break,
                    p=rx.recv()=>if let (Some((_,data)),Some(to))=(p,player){let _=socket.send_to(&data,to).await;},
                    res=socket.recv_from(&mut buf)=>{
                        let Ok((n,addr))=res else{break};
                        if n<=MTU && addr.ip().is_loopback()&&player.is_none_or(|p|p==addr){
                            player=Some(addr);
                            room.datagram(0,GAME,room.id,&buf[..n]);
                        }
                    }
                }
            }
        } else {
            let mut sockets = BTreeMap::<u32, (Arc<UdpSocket>, DropGuard)>::new();
            let mut updates = room.subscribe();
            loop {
                let packet = tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = updates.changed() => {
                        let state = room.state.read();
                        sockets.retain(|id, _| state.members.contains_key(id));
                        continue;
                    }
                    packet = rx.recv() => packet,
                };
                let Some((peer, data)) = packet else { break };
                if !room.state.read().members.contains_key(&peer) {
                    continue;
                }
                if let std::collections::btree_map::Entry::Vacant(e) = sockets.entry(peer) {
                    let Ok(socket) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await else {
                        continue;
                    };
                    if socket.connect((Ipv4Addr::LOCALHOST, port)).await.is_err() {
                        continue;
                    }
                    let socket = Arc::new(socket);
                    let done = stop.child_token();
                    e.insert((socket.clone(), done.clone().drop_guard()));
                    let r = room.clone();
                    tokio::spawn(async move {
                        let mut reply = [0; MTU + 1];
                        loop {
                            tokio::select! {
                                _=done.cancelled()=>break,
                                result=socket.recv(&mut reply)=>match result{
                                    Ok(n) if n<=MTU=>r.datagram(peer,GAME,0,&reply[..n]),
                                    Ok(_)=>{},
                                    Err(_)=>tokio::time::sleep(std::time::Duration::from_millis(100)).await,
                                }
                            }
                        }
                    });
                }
                if let Some((s, _)) = sockets.get(&peer) {
                    let _ = s.send(&data).await;
                }
            }
        }
    });
    Ok(())
}
