#![windows_subsystem = "windows"]
mod actions;
mod auth;
mod browser;
mod hub;
mod input;
mod library;
mod mcp;
#[cfg(test)]
mod network_tests;
mod player;
mod room;
mod spatial;
mod tunnel;
mod ui;
mod voice;

use anyhow::{Context as _, Result};
use gpui::{
    App, AppContext, Bounds, Context, Entity, RenderImage, ScrollHandle, TitlebarOptions, Window,
    WindowBounds, WindowOptions, px, size,
};
use input::TextInput;
use library::{Installed, Preferences};
use room::Room;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Library,
    Chat,
    Lobby,
    Studio,
    Settings,
    Portal,
    Player,
    Feedback,
    Confirm,
    AddServer,
    AddChannel(bool),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Native,
    Stars,
    Recent,
}

struct Catalog {
    games: Vec<hub::Game>,
    covers: HashMap<String, Arc<RenderImage>>,
}

impl Catalog {
    async fn load(
        client: reqwest::Client,
        old: Self,
        updates: async_channel::Sender<Event>,
    ) -> Result<Self> {
        let games = hub::catalog(&client).await?;
        let mut cache = HashMap::new();
        for g in old.games {
            if let (Some(url), Some(img)) = (g.cover_url, old.covers.get(&g.slug)) {
                cache.insert(url, img.clone());
            }
        }
        let _ = updates.try_send(Event::Titles(games.clone()));
        let mut pending = tokio::task::JoinSet::new();
        let mut covers = HashMap::new();
        for game in &games {
            if let Some(url) = game.cover_url.clone() {
                if let Some(img) = cache.get(&url) {
                    covers.insert(game.slug.clone(), img.clone());
                    continue;
                }
                let client = client.clone();
                let slug = game.slug.clone();
                let notify = updates.clone();
                pending.spawn(async move {
                    let image = match hub::cover(&client, &url).await {
                        Ok(image) => Ok(image),
                        Err(_) => hub::cover(&client, &url).await,
                    };
                    if let Ok(art) = &image {
                        let _ = notify.try_send(Event::Cover(slug.clone(), art.clone()));
                    }
                    (slug, image)
                });
            }
            if pending.len() >= 6
                && let Some(Ok((slug, Ok(cover)))) = pending.join_next().await
            {
                covers.insert(slug, cover);
            }
        }
        while let Some(item) = pending.join_next().await {
            if let Ok((slug, Ok(cover))) = item {
                covers.insert(slug, cover);
            }
        }
        Ok(Self { games, covers })
    }
}

enum Event {
    Titles(Vec<hub::Game>),
    Cover(String, Arc<RenderImage>),
    Catalog(Catalog),
    CatalogError(String),
    TransferError(String),
    Installed(Installed),
    DraftSaved,
    Player(uuid::Uuid, player::Signal),
    Running(String),
    Ended(String, u64),
    Notice(String),
    Invite(Arc<Room>, String),
    Connected(Arc<Room>),
    Progress(u64, u64),
    Sent,
    Tick,
    Failed(String),
}

struct Desktop {
    root: PathBuf,
    prefs: Preferences,
    room: Arc<Room>,
    current: usize,
    revision: u64,
    page: Page,
    filter: Filter,
    channel: String,
    chat_scroll: ScrollHandle,
    library_scroll: ScrollHandle,
    featured: String,
    catalog: Catalog,
    loading: bool,
    portal: Rc<hub::Portal>,
    player: Option<player::Player>,
    account: hub::User,
    stop: tokio_util::sync::CancellationToken,
    client: reqwest::Client,
    logo: Arc<RenderImage>,
    tx: async_channel::Sender<Event>,
    search: Entity<TextInput>,
    composer: Entity<TextInput>,
    field: Entity<TextInput>,
    version: Entity<TextInput>,
    mic: Option<voice::Session>,
    mcp: Option<mcp::Link>,
    notice: Option<(String, bool)>,
    progress: Option<(u64, u64)>,
    running: HashSet<String>,
    pending: Option<Installed>,
    png: Option<PathBuf>,
    capture: bool,
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.shutdown();
    }
}
impl Desktop {
    fn shutdown(&mut self) {
        if self.stop.is_cancelled() {
            return;
        }
        self.stop.cancel();
        self.player.take();
        self.mcp.take();
        self.mic.take();
        self.room.close();
        if !self.capture {
            let _ = self.save();
        }
    }
    fn new(
        gate: &auth::Gate,
        account: hub::User,
        portal: Rc<hub::Portal>,
        prefs: Preferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let room = Room::local(prefs.servers[0].clone(), account.name());
        room.audio.flat.store(prefs.flat_audio, Relaxed);
        let channel = room.state.read().server.text[0].clone();
        let (tx, rx) = async_channel::unbounded();
        let search = cx.new(|cx| TextInput::new("搜索游戏", cx));
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        let mut app = Self {
            root: gate.root.clone(),
            prefs,
            room,
            current: 0,
            revision: 0,
            page: Page::Library,
            filter: Filter::All,
            channel,
            featured: String::new(),
            catalog: Catalog {
                games: vec![],
                covers: HashMap::new(),
            },
            loading: false,
            portal,
            account,
            stop: Default::default(),
            client: gate.client.clone(),
            logo: gate.logo.clone(),
            search,
            tx,
            composer: cx.new(|cx| TextInput::new("发送消息", cx)),
            field: cx.new(|cx| TextInput::new("在这里输入", cx)),
            version: cx.new(|cx| TextInput::new("版本号，如 1.0.0", cx)),
            player: None,
            mic: None,
            mcp: None,
            notice: None,
            progress: None,
            running: Default::default(),
            pending: None,
            png: None,
            capture: gate.capture,
            chat_scroll: ScrollHandle::new(),
            library_scroll: ScrollHandle::new(),
        };
        cx.spawn_in(window, async move |view, cx| {
            while let Ok(msg) = rx.recv().await {
                if view.update_in(cx, |a, w, cx| a.event(msg, w, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let timer = app.tx.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                if timer.send(Event::Tick).await.is_err() {
                    break;
                }
            }
        });
        app.refresh();
        app
    }
    fn save(&mut self) -> Result<()> {
        if self.room.id == 0 {
            self.prefs.servers[self.current] = self.room.state.read().server.clone();
        }
        if let Some(link) = &self.mcp {
            link.update(self.shared());
        }
        self.prefs.save(&self.root)
    }
    fn shared(&self) -> mcp::Shared {
        let native = self
            .prefs
            .games
            .iter()
            .map(|g| &g.build)
            .collect::<Vec<_>>();
        mcp::Shared {
            room: self.room.clone(),
            library: serde_json::json!({"native":native,"web":self.catalog.games}),
        }
    }
    fn job(&self, fut: impl Future<Output = Result<Event>> + Send + 'static) {
        let tx = self.tx.clone();
        let stop = self.stop.clone();
        tokio::spawn(async move {
            if let Some(result) = stop.run_until_cancelled(fut).await {
                let msg = result.unwrap_or_else(|e| Event::Failed(format!("{e:#}")));
                if let Err(async_channel::SendError(Event::Connected(room))) = tx.send(msg).await {
                    room.close();
                }
            }
        });
    }
    fn warn(&mut self, s: String) {
        self.notice = Some((s, true));
    }
    fn note(&mut self, s: impl Into<String>) {
        self.notice = Some((s.into(), false));
    }
    fn refresh(&mut self) {
        if !self.loading {
            self.loading = true;
            let client = self.client.clone();
            let old = Catalog {
                games: self.catalog.games.clone(),
                covers: self.catalog.covers.clone(),
            };
            let tx = self.tx.clone();
            self.job(async move {
                Ok(match Catalog::load(client, old, tx).await {
                    Ok(c) => Event::Catalog(c),
                    Err(e) => Event::CatalogError(format!("游戏目录同步失败，请重试。{e}")),
                })
            });
        }
    }
    fn event(&mut self, msg: Event, w: &mut Window, cx: &mut Context<Self>) {
        if self.stop.is_cancelled() {
            if let Event::Connected(r) = msg {
                r.close();
            }
            return;
        }
        match msg {
            Event::Player(id, message) => {
                if !self.player_message(id, message) {
                    return;
                }
            }
            Event::Tick => {
                if self
                    .player
                    .as_ref()
                    .and_then(|p| p.last_pose)
                    .is_some_and(|at| at.elapsed() > Duration::from_secs(3))
                {
                    self.reset_player_pose();
                }
                if self.page == Page::Player
                    && self
                        .player
                        .as_ref()
                        .is_some_and(|p| !p.ready && p.started.elapsed().as_secs() <= 15)
                {
                    cx.notify();
                }
                let error = self.room.audio.error.lock().take();
                if let Some(e) = error {
                    if let Err(err) = self.leave_voice() {
                        self.warn(format!("{e}，{err}"));
                    } else {
                        self.warn(e);
                    }
                } else if self.revision == self.room.revision() {
                    return;
                }
                self.revision = self.room.revision();
                if self.room.disconnected.load(Relaxed) {
                    self.mic = None;
                    self.warn("连接已断开，请重新加入服务器".into());
                }
                if self.page == Page::Chat {
                    self.chat_scroll.scroll_to_bottom();
                }
                if self.room.id == 0
                    && let Err(e) = self.save()
                {
                    self.warn(e.to_string());
                }
            }
            Event::Titles(games) => self.catalog.games = games,
            Event::Cover(id, cover) => {
                self.catalog.covers.insert(id, cover);
            }
            Event::CatalogError(s) => {
                self.loading = false;
                self.warn(s);
            }
            Event::TransferError(s) => {
                self.progress = None;
                self.warn(s);
            }
            Event::Catalog(c) => {
                self.catalog = c;
                self.loading = false;
                if let Some(link) = &self.mcp {
                    link.update(self.shared());
                }
            }
            Event::DraftSaved => {
                self.progress = None;
                self.note("已保存私人草稿。请在创作中心的「作品与反馈看板」补充信息并发布。");
            }
            Event::Installed(game) => {
                self.progress = None;
                if let Some(remote) = self
                    .catalog
                    .games
                    .iter()
                    .find(|g| g.native() && g.exe_hash() == Some(game.build.hash.as_str()))
                    && self.prefs.stars.remove(&remote.slug)
                {
                    self.prefs.stars.insert(game.build.hash.clone());
                }
                self.featured = game.build.hash.clone();
                self.prefs.install(game);
                self.note("已加入游戏库，启动前请核对来源与哈希。");
                if let Err(e) = self.save() {
                    self.warn(e.to_string());
                }
            }
            Event::Running(id) => {
                self.prefs.record(id.clone());
                self.running.insert(id);
                self.note("游戏运行中");
            }
            Event::Ended(id, secs) => {
                self.running.remove(&id);
                *self.prefs.minutes.entry(id).or_default() += secs.div_ceil(60);
                self.note("游戏已退出");
                if let Err(e) = self.save() {
                    self.warn(e.to_string());
                }
            }
            Event::Progress(n, total) => self.progress = Some((n, total)),
            Event::Sent => {
                self.png = None;
                self.field.update(cx, |i, cx| i.reset(w, cx));
                if self.page == Page::Feedback {
                    self.page = Page::Library;
                }
                self.note("反馈已发送给开发者");
            }
            Event::Notice(s) => self.note(s),
            Event::Invite(r, s) => {
                if Arc::ptr_eq(&r, &self.room) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(s));
                    self.note("邀请码已复制，请仅发给信任的队友。本次开房结束后失效。");
                }
            }
            Event::Connected(r) => {
                if self.page == Page::AddServer {
                    self.switch(r, self.current);
                    self.page = Page::Lobby;
                } else {
                    r.close();
                    return;
                }
                self.note("已连接到房主");
            }
            Event::Failed(s) => self.warn(s),
        }
        cx.notify();
    }
    fn switch(&mut self, r: Arc<Room>, index: usize) {
        self.mic = None;
        self.reset_player_pose();
        self.room.close();
        self.channel = r.state.read().server.text[0].clone();
        self.current = index;
        self.room = r;
        self.revision = 0;
        self.room.audio.flat.store(self.prefs.flat_audio, Relaxed);
        if let Some(link) = &self.mcp {
            link.update(self.shared());
        }
    }
    fn name(&self) -> String {
        self.account.name()
    }
}

fn main() -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let _guard = runtime.enter();
    let client = hub::client()?;
    let logo = hub::decode(include_bytes!(concat!(env!("OUT_DIR"), "/mark.png")))?;
    #[cfg(feature = "capture")]
    let capture = std::env::args().any(|a| a == "--capture");
    #[cfg(not(feature = "capture"))]
    let capture = false;
    #[cfg(feature = "capture")]
    let scratch = if capture {
        std::fs::create_dir_all("target/capture")?;
        Some(tempfile::tempdir_in(
            std::env::current_dir()?.join("target"),
        )?)
    } else {
        None
    };
    #[cfg(not(feature = "capture"))]
    let scratch: Option<tempfile::TempDir> = None;
    let root = if let Some(dir) = &scratch {
        dir.path().to_owned()
    } else {
        directories::BaseDirs::new()
            .context("找不到本地数据目录")?
            .data_local_dir()
            .join("GamesHubDesktop")
    };
    std::fs::create_dir_all(&root)?;
    gpui_platform::application().run(move |cx: &mut App| {
        input::bind(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1360.), px(860.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(980.), px(640.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Games Hub".into()),
                    ..Default::default()
                }),
                show: !capture,
                focus: !capture,
                ..Default::default()
            },
            move |w, cx| cx.new(|cx| auth::Gate::new(root, client, logo, capture, w, cx)),
        );
        cx.spawn(async move |cx| {
            let handle = opened.await.expect("create GPUI desktop");
            #[cfg(feature = "capture")]
            if capture {
                ui::capture(handle, cx).await.expect("offscreen checks");
                cx.update(|cx| cx.quit());
            }
            #[cfg(not(feature = "capture"))]
            let _ = (handle, cx);
        })
        .detach();
    });
    drop(_guard);
    runtime.shutdown_background();
    Ok(())
}
