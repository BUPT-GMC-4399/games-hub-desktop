//! Small session-scoped API for Windows games. The room host stamps player IDs
//! and groups streams by executable digest. No microphone data goes to an EXE.
use crate::{
    room::{MTU, Room},
    voice::Pose,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    net::Ipv4Addr,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};
use tokio::net::UdpSocket;
use tokio_util::sync::DropGuard;
use uuid::Uuid;

pub const UPDATE: u8 = 3;
pub const SNAPSHOT: u8 = 4;
const TIMEOUT: Duration = Duration::from_secs(3);
const INTERVAL: Duration = Duration::from_millis(30);

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Input {
    pub pose: Pose,
    #[serde(default)]
    pub pulse: u32,
    #[serde(default)]
    pub seq: u32,
}

#[derive(Serialize, Deserialize)]
struct Update {
    hash: String,
    input: Input,
}

#[derive(Serialize, Deserialize)]
struct Frame {
    hash: String,
    seq: u32,
    players: Vec<(u32, f32, f32, f32, f32, u32)>,
}

#[derive(Default)]
pub struct Stage {
    // Host only. A member occupies at most one seat across all games.
    seats: BTreeMap<u32, (Instant, Update)>,
    last: Option<(Instant, Frame)>,
    owner: Option<(Uuid, Instant)>,
}

impl Stage {
    fn collect(&mut self, room: &Room, from: u32, u: Update) -> Option<Frame> {
        if !u.input.pose.valid()
            || u.hash.len() != 64
            || !u.hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        let state = room.state.read();
        if !state.members.contains_key(&from) {
            return None;
        }
        self.seats
            .retain(|id, (at, _)| at.elapsed() < TIMEOUT && state.members.contains_key(id));
        if self
            .seats
            .get(&from)
            .is_some_and(|(at, _)| at.elapsed() < INTERVAL)
        {
            return None;
        }
        let mut frame = Frame {
            hash: u.hash.clone(),
            seq: u.input.seq,
            players: vec![],
        };
        if self
            .seats
            .iter()
            .filter(|(id, (_, other))| **id != from && other.hash == u.hash)
            .count()
            < 8
        {
            self.seats.insert(from, (Instant::now(), u));
            for (&id, (_, s)) in &self.seats {
                if s.hash == frame.hash {
                    let p = s.input.pose;
                    frame
                        .players
                        .push((id, p.x, p.y, p.z, p.yaw, s.input.pulse));
                }
            }
        }
        Some(frame)
    }
}

impl Room {
    pub fn web_pose(&self, pose: Pose) -> bool {
        let stage = self.stage.lock();
        if !pose.valid() || stage.owner.is_some() {
            return false;
        }
        *self.audio.pose.write() = pose;
        true
    }

    pub fn game_packet(&self, kind: u8, from: u32, payload: &[u8]) {
        match kind {
            UPDATE if self.id == 0 => {
                let Ok(req) = serde_json::from_slice::<Update>(payload) else {
                    return;
                };
                let reply = self.stage.lock().collect(self, from, req);
                if let Some(frame) = reply
                    && let Ok(bytes) = serde_json::to_vec(&frame)
                    && bytes.len() <= MTU
                {
                    self.datagram(from, SNAPSHOT, 0, &bytes);
                }
            }
            SNAPSHOT if self.id != 0 && from == 0 => {
                if let Ok(frame) = serde_json::from_slice::<Frame>(payload)
                    && frame.players.len() <= 8
                {
                    self.stage.lock().last = Some((Instant::now(), frame));
                }
            }
            _ => {}
        }
    }
}

#[derive(Deserialize)]
struct Request {
    token: Uuid,
    input: Input,
}
pub struct Link {
    pub port: u16,
    pub token: Uuid,
    _stop: DropGuard,
}

// Set the pose only while the launching game has a live local session.
fn reset(room: &Room, token: Uuid) {
    let mut s = room.stage.lock();
    if s.owner.is_some_and(|(id, _)| id == token) {
        s.owner = None;
        s.seats.remove(&room.id);
        s.last = None;
        *room.audio.pose.write() = Pose::default();
    }
}

impl Link {
    pub async fn open(room: Arc<Room>, hash: String) -> Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = socket.local_addr()?.port();
        let token = Uuid::new_v4();
        let cancel = room.stop.child_token();
        let stop = cancel.clone().drop_guard();
        tokio::spawn(async move {
            let mut buf = [0; 769];
            let mut sender = None;
            let mut last = None::<Instant>;
            let mut timer = tokio::time::interval(Duration::from_secs(1));
            loop {
                let result = tokio::select! {
                    _=cancel.cancelled()=>break,
                    _=timer.tick()=>{
                        if last.is_some_and(|t| t.elapsed()>TIMEOUT){reset(&room,token);last=None;}
                        continue;
                    }
                    packet=socket.recv_from(&mut buf)=>packet,
                };
                let Ok((n, addr)) = result else { break };
                if n >= buf.len()
                    || !addr.ip().is_loopback()
                    || sender.is_some_and(|a| a != addr)
                    || last.is_some_and(|t| t.elapsed() < INTERVAL)
                {
                    continue;
                }
                let Ok(req) = serde_json::from_slice::<Request>(&buf[..n]) else {
                    continue;
                };
                if req.token != token || !req.input.pose.valid() {
                    continue;
                }
                sender = Some(addr);
                last = Some(Instant::now());
                let update = Update {
                    hash: hash.clone(),
                    input: req.input,
                };
                let response = {
                    let mut stage = room.stage.lock();
                    if stage
                        .owner
                        .is_some_and(|(id, at)| id != token && at.elapsed() < TIMEOUT)
                    {
                        continue;
                    }
                    stage.owner = Some((token, Instant::now()));
                    if room.id == 0 {
                        if let Some(frame) = stage.collect(&room, room.id, update) {
                            stage.last = Some((Instant::now(), frame));
                        }
                    } else if let Ok(packet) = serde_json::to_vec(&update) {
                        room.datagram(0, UPDATE, room.id, &packet);
                    }
                    let frame = stage
                        .last
                        .as_ref()
                        .filter(|(t, f)| t.elapsed() < TIMEOUT && f.hash == hash)
                        .map(|(_, f)| f);
                    let state = room.state.read();
                    let voice = room.local_voice(&state);
                    let joined = frame.is_some_and(|f| f.players.iter().any(|p| p.0 == room.id));
                    if joined {
                        *room.audio.pose.write() = req.input.pose;
                    } else {
                        *room.audio.pose.write() = Pose::default();
                    }
                    serde_json::json!({
                        "id":room.id,"seq":frame.map(|f|f.seq),
                        "players":frame.map(|f|&f.players),
                        "voice":voice.is_some(),"muted":room.audio.muted.load(Relaxed),"deaf":room.audio.deaf.load(Relaxed),
                        "spatial":!room.audio.flat.load(Relaxed)
                    }).to_string()
                };
                let _ = socket.send_to(response.as_bytes(), addr).await;
            }
            reset(&room, token);
        });
        Ok(Self {
            port,
            token,
            _stop: stop,
        })
    }
}
