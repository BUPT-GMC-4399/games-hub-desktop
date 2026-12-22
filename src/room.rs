//! One invitation grants access to a single live, player-hosted server.
//! Commands and snapshots share one ordered stream. Each download uses a new stream.
use crate::{
    library::{self, Build, Installed, valid_label},
    voice::{Audio, FRAME},
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use bytes::Bytes;
use iroh::{
    Endpoint, EndpointAddr,
    endpoint::{Connection, RecvStream, SendStream, presets},
};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{Semaphore, mpsc, watch},
    time::timeout,
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const ALPN: &[u8] = b"games-hub/desktop/1";
const MAX_PEERS: usize = 16;
const MAX_PACKET: usize = 1024 * 1024;
const WAIT: Duration = Duration::from_secs(15);
const VOICE: u8 = 1;
pub const GAME: u8 = 2;
pub const MTU: usize = 1100;

#[derive(Clone, Serialize, Deserialize)]
pub struct Message {
    pub channel: String,
    pub author: String,
    pub text: String,
    pub time: u64,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub text: Vec<String>,
    pub voice: Vec<String>,
    pub history: Vec<Message>,
}
impl Server {
    pub fn new(name: String) -> Self {
        Self {
            name,
            text: ["综合讨论", "组队大厅", "开发交流", "Bug 反馈"]
                .map(String::from)
                .into(),
            voice: ["开黑房间", "空间语音"].map(String::from).into(),
            history: Vec::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Member {
    pub name: String,
    pub voice: Option<String>,
    pub builds: Vec<Build>,
}
impl Member {
    fn new(name: String) -> Self {
        Self {
            name,
            voice: None,
            builds: vec![],
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub server: Server,
    pub members: BTreeMap<u32, Member>,
    pub game_open: bool,
}

impl Snapshot {
    fn validate(&self, me: u32) -> Result<()> {
        let server = &self.server;
        ensure!(
            self.members.contains_key(&0)
                && self.members.contains_key(&me)
                && self.members.len() <= MAX_PEERS + 1,
            "房间成员无效"
        );
        ensure!(
            valid_label(&server.name, 24)
                && !server.text.is_empty()
                && server.text.len() <= 20
                && server.voice.len() <= 20
                && server.history.len() <= 100,
            "房间容量超限"
        );
        for list in [&server.text, &server.voice] {
            for (i, n) in list.iter().enumerate() {
                ensure!(valid_label(n, 24) && !list[..i].contains(n), "频道名无效");
            }
        }
        for message in &server.history {
            ensure!(
                server.text.contains(&message.channel)
                    && valid_label(&message.author, 32)
                    && valid_label(&message.text, 1000),
                "历史记录无效"
            );
        }
        for m in self.members.values() {
            ensure!(
                valid_label(&m.name, 32)
                    && m.voice.as_ref().is_none_or(|c| server.voice.contains(c))
                    && m.builds.len() <= 16,
                "成员信息无效"
            );
            for (i, b) in m.builds.iter().enumerate() {
                b.validate()?;
                ensure!(!m.builds[..i].iter().any(|e| e.hash == b.hash), "构建重复");
            }
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
pub enum Command {
    Post(String, String),
    Voice(Option<String>),
    Channel { voice: bool, name: String },
    Share(Build),
    Remove(String),
    Nick(String),
}

// Voice is a desired state, not chat history. Keep only the most recent
// choice so a saturated message queue can never discard a disconnect.
struct Outbox {
    ordered: mpsc::Sender<Command>,
    voice: watch::Sender<Option<String>>,
}

pub struct Room {
    pub state: RwLock<Snapshot>,
    pub id: u32,
    links: RwLock<BTreeMap<u32, Connection>>,
    next: AtomicU32,
    files: RwLock<BTreeMap<String, Installed>>,
    pub audio: Arc<Audio>,
    pub stage: Mutex<crate::spatial::Stage>,
    pub tunnel: Mutex<Option<crate::tunnel::Tunnel>>,
    token: Uuid,
    endpoint: Mutex<Option<Endpoint>>,
    commands: Option<Outbox>,
    changes: watch::Sender<u64>,
    pub stop: CancellationToken,
    pub disconnected: AtomicBool,
    transfers: Arc<Semaphore>,
}

impl Room {
    pub fn local(server: Server, name: String) -> Arc<Self> {
        let state = Snapshot {
            server,
            members: BTreeMap::from([(0, Member::new(name))]),
            game_open: false,
        };
        Self::new(0, state, None)
    }
    fn new(id: u32, state: Snapshot, commands: Option<Outbox>) -> Arc<Self> {
        Arc::new(Self {
            id,
            state: RwLock::new(state),
            links: Default::default(),
            next: AtomicU32::new(1),
            files: Default::default(),
            audio: Default::default(),
            stage: Default::default(),
            tunnel: Default::default(),
            token: Uuid::new_v4(),
            endpoint: Default::default(),
            commands,
            changes: watch::channel(0).0,
            stop: CancellationToken::new(),
            disconnected: AtomicBool::new(false),
            transfers: Arc::new(Semaphore::new(4)),
        })
    }
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }
    pub fn revision(&self) -> u64 {
        *self.changes.borrow()
    }
    pub fn changed(&self) {
        self.changes.send_modify(|v| *v += 1);
    }
    pub fn hosting(&self) -> bool {
        self.id == 0 && self.endpoint.lock().is_some()
    }
    pub fn close(&self) {
        self.stop.cancel();
        self.tunnel.lock().take();
        for conn in self.links.read().values() {
            conn.close(0u32.into(), b"leave");
        }
        if let Some(ep) = self.endpoint.lock().take() {
            tokio::spawn(async move {
                ep.close().await;
            });
        }
    }
    pub fn local_voice(&self, state: &Snapshot) -> Option<String> {
        if self.stop.is_cancelled() || self.disconnected.load(Relaxed) {
            return None;
        }
        if let Some(out) = &self.commands {
            return out.voice.borrow().clone();
        }
        state.members.get(&self.id)?.voice.clone()
    }
    pub fn send(&self, cmd: Command) -> Result<()> {
        if let Some(out) = &self.commands {
            ensure!(!self.disconnected.load(Relaxed), "服务器已断开");
            if let Command::Voice(choice) = cmd {
                ensure!(
                    choice
                        .as_ref()
                        .is_none_or(|c| self.state.read().server.voice.contains(c)),
                    "不存在该语音频道"
                );
                out.voice
                    .send(choice)
                    .map_err(|_| anyhow::anyhow!("语音连接已关闭"))?;
                self.changed();
            } else {
                out.ordered
                    .try_send(cmd)
                    .map_err(|_| anyhow::anyhow!("发送队列繁忙"))?;
            }
        } else {
            self.apply(0, cmd)?;
        }
        Ok(())
    }
    fn apply(&self, id: u32, cmd: Command) -> Result<()> {
        let mut s = self.state.write();
        let name = s.members.get(&id).context("成员已离开")?.name.clone();
        match cmd {
            Command::Post(channel, text) => {
                ensure!(
                    s.server.text.contains(&channel) && valid_label(&text, 1000),
                    "请输入 1 到 1000 字的消息"
                );
                let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
                let log = &mut s.server.history;
                log.push(Message {
                    channel,
                    author: name,
                    text,
                    time,
                });
                if log.len() > 100 {
                    log.remove(0);
                }
            }
            Command::Voice(channel) => {
                ensure!(
                    channel.as_ref().is_none_or(|c| s.server.voice.contains(c)),
                    "不存在该语音频道"
                );
                s.members.get_mut(&id).context("成员已离开")?.voice = channel;
            }
            Command::Channel { voice, name } => {
                ensure!(
                    id == 0 && valid_label(&name, 24),
                    "仅房主可以添加频道，名称限 24 字"
                );
                let list = if voice {
                    &mut s.server.voice
                } else {
                    &mut s.server.text
                };
                ensure!(
                    list.len() < 20 && !list.contains(&name),
                    "频道已存在或已达 20 个"
                );
                list.push(name);
            }
            Command::Nick(n) => {
                ensure!(valid_label(&n, 32), "昵称限 32 字");
                s.members.get_mut(&id).context("成员已离开")?.name = n;
            }
            Command::Share(build) => {
                build.validate()?;
                let list = &mut s.members.get_mut(&id).context("成员已离开")?.builds;
                list.retain(|b| b.hash != build.hash);
                ensure!(list.len() < 16, "每人最多分享 16 个版本");
                list.push(build);
            }
            Command::Remove(hash) => s
                .members
                .get_mut(&id)
                .context("成员已离开")?
                .builds
                .retain(|b| b.hash != hash),
        }
        drop(s);
        self.changed();
        Ok(())
    }

    pub fn publish(&self, game: Installed) -> Result<()> {
        let hash = game.build.hash.clone();
        let mut files = self.files.write();
        ensure!(
            files.len() < 16 || files.contains_key(&hash),
            "最多分享 16 个版本"
        );
        self.send(Command::Share(game.build.clone()))?;
        files.insert(hash, game);
        Ok(())
    }
    pub fn unpublish(&self, hash: &str) -> Result<()> {
        self.files.write().remove(hash);
        self.send(Command::Remove(hash.to_owned()))
    }
    pub fn sharing(&self, hash: &str) -> bool {
        self.files.read().contains_key(hash)
    }

    pub async fn host(self: &Arc<Self>, public: bool) -> Result<String> {
        ensure!(self.id == 0, "只有房主能创建邀请");
        let existing = self.endpoint.lock().clone();
        let ep = if let Some(e) = existing {
            e
        } else {
            let ep = endpoint(public, true).await?;
            let mut slot = self.endpoint.lock();
            ensure!(
                slot.is_none() && !self.stop.is_cancelled(),
                "房间状态已变化"
            );
            *slot = Some(ep.clone());
            let room = self.clone();
            let service = ep.clone();
            tokio::spawn(async move {
                let pending = Arc::new(Semaphore::new(MAX_PEERS));
                loop {
                    let next = tokio::select! {_=room.stop.cancelled()=>break,incoming=service.accept()=>incoming};
                    let Some(incoming) = next else { break };
                    let Ok(permit) = pending.clone().try_acquire_owned() else {
                        incoming.refuse();
                        continue;
                    };
                    let r = room.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        if let Ok(Ok(c)) = timeout(WAIT, incoming).await {
                            let _ = r.accept(c.clone()).await;
                            c.close(0u32.into(), b"session ended");
                        }
                    });
                }
            });
            ep
        };
        if public {
            let _ = timeout(Duration::from_secs(3), ep.online()).await;
        }
        let addr = ep.addr();
        let ips = addr.ip_addrs().copied().take(8).collect::<Vec<_>>();
        Ok(format!(
            "gh1.{}",
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&(addr.id, ips, self.token))?)
        ))
    }
    async fn accept(self: Arc<Self>, conn: Connection) -> Result<()> {
        let (mut tx, mut rx, (token, name)) = timeout(WAIT, async {
            let (tx, mut rx) = conn.accept_bi().await?;
            let hello: (Uuid, String) = read_json(&mut rx, 512).await?;
            Ok::<_, anyhow::Error>((tx, rx, hello))
        })
        .await??;
        ensure!(
            token == self.token && valid_label(&name, 32),
            "无效邀请或昵称"
        );
        let id = self.next.fetch_add(1, Relaxed);
        let mut updates = self.subscribe();
        self.state.write().members.insert(id, Member::new(name));
        self.links.write().insert(id, conn.clone());
        self.changed();
        let run = async {
            let initial = (id, self.state.read().clone());
            write_json(&mut tx, &initial).await?;
            let send = async {
                loop {
                    updates.changed().await?;
                    let snapshot = self.state.read().clone();
                    write_json(&mut tx, &snapshot).await?;
                }
            };
            let receive = async {
                loop {
                    let cmd = read_json(&mut rx, 8192).await?;
                    self.apply(id, cmd)?;
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
            };
            tokio::select! {v=send=>v,v=receive=>v,v=self.transport(id,&conn)=>v}
        }
        .await;
        self.links.write().remove(&id);
        self.state.write().members.remove(&id);
        self.changed();
        run
    }

    pub async fn join(ticket: &str, name: String, public: bool) -> Result<Arc<Self>> {
        ensure!(ticket.len() <= 2048, "邀请码过长");
        let raw = URL_SAFE_NO_PAD.decode(
            ticket
                .trim()
                .strip_prefix("gh1.")
                .context("请粘贴 gh1 邀请码")?,
        )?;
        let (id, ips, token): (iroh::EndpointId, Vec<std::net::SocketAddr>, Uuid) =
            serde_json::from_slice(&raw)?;
        ensure!(ips.len() <= 8, "无效地址");
        let mut addr = EndpointAddr::new(id);
        for ip in ips {
            if !ip.ip().is_unspecified() && !ip.ip().is_multicast() && ip.port() != 0 {
                addr = addr.with_ip_addr(ip);
            }
        }
        let ep = endpoint(public, false).await?;
        let (conn, mut tx, mut rx, me, snapshot) = timeout(WAIT, async {
            let conn = ep.connect(addr, ALPN).await?;
            let (mut tx, mut rx) = conn.open_bi().await?;
            write_json(&mut tx, &(token, name)).await?;
            let (me, state): (u32, Snapshot) = read_json(&mut rx, MAX_PACKET).await?;
            ensure!(me != 0, "无效服务器");
            state.validate(me)?;
            Ok::<_, anyhow::Error>((conn, tx, rx, me, state))
        })
        .await
        .context("连接超时，请检查房主是否在线")??;
        let (ordered, mut commands) = mpsc::channel(32);
        let (voice, mut choices) = watch::channel(None);
        let room = Self::new(me, snapshot, Some(Outbox { ordered, voice }));
        *room.endpoint.lock() = Some(ep);
        room.links.write().insert(0, conn.clone());
        let r = room.clone();
        tokio::spawn(async move {
            let send = async {
                loop {
                    let cmd = tokio::select! {
                        biased;
                        changed = choices.changed() => {
                            if changed.is_err() {break;}
                            Command::Voice(choices.borrow_and_update().clone())
                        }
                        next = commands.recv() => match next { Some(c)=>c, None=>break },
                    };
                    write_json(&mut tx, &cmd).await?;
                }
                Ok::<_, anyhow::Error>(())
            };
            let receive = async {
                loop {
                    let state: Snapshot = read_json(&mut rx, MAX_PACKET).await?;
                    state.validate(me)?;
                    if !state.game_open {
                        r.tunnel.lock().take();
                    }
                    *r.state.write() = state;
                    r.changed();
                }
            };
            let _ = tokio::select! {v=send=>v,v=receive=>v,v=r.transport(0,&conn)=>v};
            r.disconnected.store(true, Relaxed);
            r.close();
            r.changed();
        });
        Ok(room)
    }

    async fn transport(self: &Arc<Self>, peer: u32, c: &Connection) -> Result<()> {
        loop {
            tokio::select! {
                _=self.stop.cancelled()=>return Ok(()),
                data=c.read_datagram()=> {
                    let data=data?;
                    if data.len()<5||data.len()>MTU+5{continue}
                    let from=if self.id==0{peer}else{u32::from_le_bytes(data[1..5].try_into()?)};
                    match data[0]{
                        VOICE=>self.route_voice(from,&data[5..]),
                        GAME=>if let Some(t)=self.tunnel.lock().as_ref(){let _=t.input.try_send((from,data.slice(5..)));},
                        crate::spatial::UPDATE | crate::spatial::SNAPSHOT=>self.game_packet(data[0],from,&data[5..]),
                        _=>{}
                    }
                },
                stream=c.accept_bi()=>{
                    let (tx,rx)=stream?;
                    if let Ok(permit)=self.transfers.clone().try_acquire_owned(){
                        let r=self.clone();
                        tokio::spawn(async move{
                            let _permit=permit;
                            let _=timeout(Duration::from_secs(3600),r.serve(tx,rx,peer)).await;
                        });
                    }
                }
            }
        }
    }
    fn request_link(&self, owner: u32) -> Result<Connection> {
        let next = if self.id == 0 { owner } else { 0 };
        self.links
            .read()
            .get(&next)
            .cloned()
            .context("发布者已离线")
    }
    async fn pull(&self, owner: u32, hash: &str) -> Result<RecvStream> {
        let (mut tx, rx) = self.request_link(owner)?.open_bi().await?;
        write_json(&mut tx, &(owner, hash)).await?;
        tx.finish()?;
        Ok(rx)
    }
    async fn serve(&self, mut tx: SendStream, mut rx: RecvStream, peer: u32) -> Result<()> {
        let (owner, hash): (u32, String) = timeout(WAIT, read_json(&mut rx, 256)).await??;
        if owner == self.id {
            let game = self.files.read().get(&hash).cloned().context("已下架")?;
            let file =
                tokio::task::spawn_blocking(move || game.verified_file(&game.path)).await??;
            ensure!(self.sharing(&hash), "已下架");
            let mut input = tokio::fs::File::from_std(file);
            tokio::io::copy(&mut input, &mut tx).await?;
        } else {
            ensure!(self.id == 0 && owner != peer, "无效转发");
            let build = self.offer(owner, &hash)?.0;
            let stream = self.pull(owner, &hash).await?;
            tokio::io::copy(&mut stream.take(build.bytes + 1), &mut tx).await?;
        }
        tx.finish()?;
        Ok(())
    }
    fn offer(&self, owner: u32, hash: &str) -> Result<(Build, String)> {
        let s = self.state.read();
        let m = s.members.get(&owner).context("发布者已离开")?;
        let b = m
            .builds
            .iter()
            .find(|b| b.hash == hash)
            .context("版本已下架")?;
        b.validate()?;
        Ok((b.clone(), format!("{} / {}", s.server.name, m.name)))
    }
    pub async fn download(
        &self,
        owner: u32,
        hash: &str,
        dir: &Path,
        progress: impl Fn(u64),
    ) -> Result<Installed> {
        let (b, origin) = self.offer(owner, hash)?;
        let rx = timeout(WAIT, self.pull(owner, hash)).await??;
        timeout(
            Duration::from_secs(3600),
            library::receive(rx, dir, b, origin, progress),
        )
        .await?
    }
    pub fn datagram(&self, to: u32, kind: u8, from: u32, payload: &[u8]) {
        if let Some(c) = self.links.read().get(&to) {
            let mut frame = Vec::with_capacity(payload.len() + 5);
            frame.push(kind);
            frame.extend_from_slice(&from.to_le_bytes());
            frame.extend_from_slice(payload);
            let _ = c.send_datagram(Bytes::from(frame));
        }
    }
    pub fn route_voice(&self, from: u32, data: &[u8]) {
        if data.len() != FRAME {
            return;
        }
        let s = self.state.read();
        let Some(channel) = s.members.get(&from).and_then(|m| m.voice.as_ref()) else {
            return;
        };
        // Do not transmit or play queued samples while waiting for a
        // channel switch to be acknowledged by the host.
        if let Some(out) = &self.commands
            && out.voice.borrow().as_ref() != Some(channel)
        {
            return;
        }
        if self.id == 0 {
            for (&id, m) in &s.members {
                if id != 0 && id != from && m.voice.as_ref() == Some(channel) {
                    self.datagram(id, VOICE, from, data);
                }
            }
        } else if from == self.id {
            self.datagram(0, VOICE, from, data);
        }
        if self.id != from
            && s.members.get(&self.id).and_then(|m| m.voice.as_ref()) == Some(channel)
        {
            self.audio.incoming(from, data);
        }
    }
}

async fn endpoint(public: bool, host: bool) -> Result<Endpoint> {
    let mut builder = if public {
        Endpoint::builder(presets::N0)
    } else {
        Endpoint::builder(presets::Minimal)
    };
    if host {
        builder = builder.alpns(vec![ALPN.to_vec()]);
    }
    Ok(builder.bind().await?)
}
async fn write_json(tx: &mut SendStream, value: &impl Serialize) -> Result<()> {
    let buf = serde_json::to_vec(value)?;
    ensure!(buf.len() <= MAX_PACKET, "消息过长");
    tx.write_u32(buf.len() as u32).await?;
    tx.write_all(&buf).await?;
    Ok(())
}
async fn read_json<T: DeserializeOwned>(rx: &mut RecvStream, max: usize) -> Result<T> {
    let len = rx.read_u32().await? as usize;
    if len > max {
        bail!("消息超限")
    }
    let mut buf = vec![0; len];
    rx.read_exact(&mut buf).await?;
    Ok(serde_json::from_slice(&buf)?)
}
