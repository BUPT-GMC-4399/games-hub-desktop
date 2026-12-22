use crate::{
    Desktop, Event, Filter, Page,
    auth::AccountAction,
    hub,
    library::{self, Build, Installed},
    mcp,
    room::{Command, Room},
    tunnel,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{ClipboardItem, Context, Window};
use std::{sync::atomic::Ordering::Relaxed, time::Instant};

#[derive(Clone)]
pub enum Action {
    Show(Page),
    Web(String),
    Refresh,
    Select(String),
    Filter(Filter),
    Star(String),
    Play(String),
    Download(String),
    Restart,
    Console,
    Expand,
    EndGame,
    Launch,
    Import,
    UploadDraft(String),
    Remove(String),
    Share(String),
    Fetch(u32, String),
    Report(String),
    Screenshot,
    Submit,
    Server(usize),
    Leave,
    Create,
    Join,
    Invite,
    Channel,
    Chat(String),
    Post,
    Voice(String),
    LeaveVoice,
    Mute,
    Deaf,
    Theme,
    Spatial,
    Logout,
    ChooseDir,
    ToggleLink,
    CopyKey,
    Bridge,
    Dismiss,
}
impl Desktop {
    pub fn go(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        if self.stop.is_cancelled() {
            return;
        }
        self.notice = None;
        if let Err(e) = self.act(a, w, cx) {
            self.warn(format!("{e:#}"))
        }
        cx.notify();
    }
    fn reset_field(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.field.update(cx, |i, cx| i.reset(w, cx));
    }
    fn page(&mut self, p: Page, w: &Window, cx: &mut Context<Self>) -> Result<()> {
        if self.page == Page::Player && p != Page::Player {
            if let Some(player) = &mut self.player {
                player.hide()?;
                player.wide = false;
            }
            self.reset_player_pose();
        }
        if self.page == Page::Portal && p != Page::Portal {
            self.portal.close()?;
            cx.emit(AccountAction::Recheck);
            self.refresh();
        }
        if p != self.page {
            self.reset_field(w, cx);
            self.png = None;
            self.pending = None;
        }
        self.page = p;
        Ok(())
    }
    pub fn leave_voice(&mut self) -> Result<()> {
        self.mic = None;
        self.reset_player_pose();
        self.room.audio.clear();
        self.room.send(Command::Voice(None))
    }
    fn local(&self, id: &str) -> Result<Installed> {
        self.prefs
            .games
            .iter()
            .find(|g| g.build.hash == id)
            .cloned()
            .context("请先导入此游戏")
    }
    fn web(&mut self, path: String, w: &Window, cx: &mut Context<Self>) -> Result<()> {
        let portal = &self.portal;
        portal.bounds(w, Self::left(w), Self::TOP)?;
        portal.open(&path)?;
        self.page(Page::Portal, w, cx)
    }
    fn act(&mut self, a: Action, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        use Action::*;
        if matches!(self.page, Page::Portal | Page::Player)
            && !matches!(a, Logout | LeaveVoice)
            && !self.portal.session().is_ok_and(|s| !s.is_empty())
        {
            cx.emit(AccountAction::Recheck);
            return Ok(());
        }
        let field = self.field.read(cx).content.trim().to_owned();
        match a {
            Dismiss => {}
            Show(page) => self.page(page, w, cx)?,
            Web(path) => self.web(path, w, cx)?,
            Refresh => self.refresh(),
            Select(id) => {
                self.featured = id;
                self.library_scroll.set_offset(Default::default());
            }
            Filter(filter) => {
                self.filter = filter;
                self.featured.clear();
                self.library_scroll.set_offset(Default::default());
            }
            Star(id) => {
                if !self.prefs.stars.remove(&id) {
                    self.prefs.stars.insert(id);
                }
                self.save()?;
            }
            Play(id) => {
                if let Ok(game) = self.local(&id) {
                    ensure!(!self.running.contains(&id), "游戏已启动");
                    self.page(Page::Confirm, w, cx)?;
                    self.pending = Some(game);
                } else if self.player.as_ref().is_some_and(|p| p.slug == id) {
                    self.page(Page::Player, w, cx)?;
                } else {
                    let game = self
                        .catalog
                        .games
                        .iter()
                        .find(|g| g.slug == id)
                        .context("未找到游戏")?;
                    let player = crate::player::Player::start(self, w, game)?;
                    self.reset_player_pose();
                    self.player = Some(player);
                    self.page(Page::Player, w, cx)?;
                    self.prefs.record(id);
                    self.save()?;
                }
            }
            Restart => {
                self.reset_player_pose();
                self.player.as_mut().context("游戏已关闭")?.restart()?;
            }
            Console => self.player.as_ref().context("游戏已关闭")?.console()?,
            Expand => {
                let player = self.player.as_mut().context("游戏已关闭")?;
                player.wide = !player.wide;
            }
            EndGame => {
                self.page(Page::Library, w, cx)?;
                self.player.take();
            }
            Download(id) => {
                let game = self
                    .catalog
                    .games
                    .iter()
                    .find(|g| g.slug == id && g.exe_hash().is_some())
                    .cloned()
                    .context("没有可用的 Windows 版")?;
                ensure!(self.progress.is_none(), "请等待当前传输完成");
                let session = self.portal.session()?;
                let bytes = game.exe_bytes();
                let tx = self.tx.clone();
                let client = self.client.clone();
                let dir = self
                    .prefs
                    .download_dir
                    .clone()
                    .unwrap_or_else(|| self.root.join("Games"));
                self.progress = Some((0, bytes));
                self.note("正在下载 Windows 游戏，完成后可在本机库启动");
                self.job(async move {
                    let mut last = 0;
                    let res = game
                        .download(hub::SITE, &client, session, &dir, move |n| {
                            if n > last + 512 * 1024 {
                                last = n;
                                let _ = tx.try_send(Event::Progress(n, bytes));
                            }
                        })
                        .await;
                    Ok(match res {
                        Ok(g) => Event::Installed(g),
                        Err(e) => Event::TransferError(format!("下载失败，{e:#}")),
                    })
                });
            }
            Launch => {
                let game = self.pending.take().context("请选择游戏")?;
                self.page(Page::Library, w, cx)?;
                let tx = self.tx.clone();
                let room = self.room.clone();
                self.note("正在核对游戏文件…");
                let stop = self.stop.clone();
                self.job(async move {
                    let id = game.build.hash.clone();
                    let link = crate::spatial::Link::open(room, id.clone()).await?;
                    let (mut child, _link) = tokio::task::spawn_blocking(move || {
                        game.launch(&stop, &link).map(|child| (child, link))
                    })
                    .await??;
                    tx.send(Event::Running(id.clone())).await?;
                    let time = Instant::now();
                    let status = tokio::task::spawn_blocking(move || child.wait()).await??;
                    let _ = tx.send(Event::Ended(id, time.elapsed().as_secs())).await;
                    ensure!(
                        status.success(),
                        "游戏异常结束 ({status})，可到 Bug 反馈频道提交问题"
                    );
                    Ok(Event::Notice("游戏已退出".into()))
                });
            }
            UploadDraft(id) => {
                ensure!(self.progress.is_none(), "请等待当前传输完成");
                let game = self.local(&id)?;
                let session = self.portal.session()?;
                let client = self.client.clone();
                self.progress = Some((0, 0));
                self.note("正在上传私人草稿…");
                self.job(async move {
                    Ok(
                        match hub::upload_draft(hub::SITE, client, session, game).await {
                            Ok(_) => Event::DraftSaved,
                            Err(e) => Event::TransferError(format!("上传失败，{e:#}")),
                        },
                    )
                });
            }
            Import => {
                let Some(file) = rfd::FileDialog::new()
                    .add_filter("Windows 游戏", &["exe"])
                    .pick_file()
                else {
                    return Ok(());
                };
                let path = file.canonicalize()?;
                ensure!(path.is_file(), "请选择游戏文件");
                let title = path
                    .file_stem()
                    .context("缺少文件名")?
                    .to_string_lossy()
                    .to_string();
                let mut version = self.version.read(cx).content.trim().to_owned();
                if version.is_empty() {
                    version = "1.0.0".into();
                }
                self.note("正在核对 EXE 并计算 SHA-256…");
                self.job(async move {
                    let game = tokio::task::spawn_blocking(move || -> Result<_> {
                        let build = Build::inspect(&path, title, version)?;
                        Ok(Installed {
                            build,
                            path,
                            source: "本机导入".into(),
                        })
                    })
                    .await??;
                    Ok(Event::Installed(game))
                });
            }
            Remove(id) => {
                if self.room.sharing(&id) {
                    self.room.unpublish(&id)?;
                }
                self.prefs.games.retain(|g| g.build.hash != id);
                self.prefs.recent.retain(|s| s != &id);
                self.prefs.stars.remove(&id);
                self.save()?;
                self.note("已从库中移除，原文件仍在磁盘上");
            }
            Share(id) => {
                if self.room.sharing(&id) {
                    self.room.unpublish(&id)?;
                    self.note("已停止分享");
                } else {
                    self.room.publish(self.local(&id)?)?;
                    self.note("已发布到当前服务器，成员可在联机大厅下载。离开即停止分享。");
                }
            }
            Fetch(owner, hash) => {
                ensure!(self.progress.is_none(), "请等待当前下载完成");
                let room = self.room.clone();
                let dir = self
                    .prefs
                    .download_dir
                    .clone()
                    .unwrap_or_else(|| self.root.join("Games"));
                let tx = self.tx.clone();
                let bytes = room
                    .state
                    .read()
                    .members
                    .get(&owner)
                    .and_then(|m| m.builds.iter().find(|b| b.hash == hash))
                    .context("版本已下架")?
                    .bytes;
                self.progress = Some((0, bytes));
                self.job(async move {
                    let last = std::cell::Cell::new(0);
                    let game = room
                        .download(owner, &hash, &dir, move |n| {
                            if n > last.get() + 1024 * 1024 {
                                last.set(n);
                                let _ = tx.try_send(Event::Progress(n, bytes));
                            }
                        })
                        .await;
                    Ok(match game {
                        Ok(g) => Event::Installed(g),
                        Err(e) => Event::TransferError(format!("下载失败，{e:#}")),
                    })
                });
            }
            Report(id) => {
                self.featured = id;
                self.page(Page::Feedback, w, cx)?;
            }
            Screenshot => {
                self.png = rfd::FileDialog::new()
                    .add_filter("游戏截图", &["png", "jpg", "jpeg", "webp"])
                    .pick_file()
            }
            Submit => {
                ensure!(
                    library::valid_label(&field, 2000),
                    "请填写复现步骤（最多 2000 字）"
                );
                if let Ok(game) = self.local(&self.featured) {
                    let text = format!(
                        "[{} · {} · {}] {}",
                        game.build.title,
                        game.build.version,
                        &game.build.hash[..8],
                        field
                    );
                    ensure!(
                        text.chars().count() <= 1000,
                        "请缩短复现步骤，含游戏信息限 1000 字"
                    );
                    self.room.send(Command::Post("Bug 反馈".into(), text))?;
                    self.channel = "Bug 反馈".into();
                    self.page(Page::Chat, w, cx)?;
                    self.chat_scroll.scroll_to_bottom();
                } else {
                    let id = self
                        .catalog
                        .games
                        .iter()
                        .find(|g| g.slug == self.featured)
                        .context("未找到游戏")?
                        .id;
                    let png = self.png.clone().context("请选择游戏截图")?;
                    let client = self.client.clone();
                    let session = self.portal.session()?;
                    self.note("正在提交截图与复现步骤…");
                    self.job(async move {
                        hub::feedback(&client, session, id, field, &png).await?;
                        Ok(Event::Sent)
                    });
                }
            }
            Server(index) if self.room.id == 0 && index == self.current => {
                self.page(Page::Lobby, w, cx)?
            }
            Server(_) | Leave => {
                let index = if let Server(i) = a { i } else { self.current };
                self.save()?;
                let srv = self
                    .prefs
                    .servers
                    .get(index)
                    .context("未找到服务器")?
                    .clone();
                self.switch(Room::local(srv, self.name()), index);
                self.page(Page::Lobby, w, cx)?;
            }
            Create => {
                ensure!(library::valid_label(&field, 24), "服务器名称限 24 字");
                self.save()?;
                let server = crate::room::Server::new(field);
                self.prefs.servers.push(server.clone());
                self.switch(
                    Room::local(server, self.name()),
                    self.prefs.servers.len() - 1,
                );
                self.page(Page::Lobby, w, cx)?;
                self.save()?;
            }
            Join => {
                ensure!(field.starts_with("gh1."), "请填写房主发来的 gh1 邀请码");
                let name = self.name();
                self.save()?;
                self.note("正在建立加密连接…");
                self.reset_field(w, cx);
                self.job(
                    async move { Ok(Event::Connected(Room::join(&field, name, true).await?)) },
                );
            }
            Invite => {
                if self.page != Page::Player {
                    self.page(Page::Lobby, w, cx)?;
                }
                let r = self.room.clone();
                self.note("正在获取邀请地址…");
                self.job(async move {
                    let code = r.host(true).await?;
                    Ok(Event::Invite(r, code))
                });
            }
            Channel => {
                let Page::AddChannel(voice) = self.page else {
                    return Ok(());
                };
                self.room.send(Command::Channel {
                    voice,
                    name: field.clone(),
                })?;
                self.save()?;
                if !voice {
                    self.channel = field;
                }
                self.page(if voice { Page::Lobby } else { Page::Chat }, w, cx)?;
            }
            Chat(c) => {
                self.page(Page::Chat, w, cx)?;
                self.channel = c;
                self.chat_scroll.scroll_to_bottom();
            }
            Post => {
                let text = self.composer.read(cx).content.trim().to_owned();
                ensure!(
                    library::valid_label(&text, 1000),
                    "请输入 1 到 1000 字的消息"
                );
                self.room.send(Command::Post(self.channel.clone(), text))?;
                self.composer.update(cx, |i, cx| i.reset(w, cx));
                self.chat_scroll.scroll_to_bottom();
            }
            LeaveVoice => self.leave_voice()?,
            Voice(c) => {
                let current = self.room.local_voice(&self.room.state.read());
                if current.is_some() || self.mic.is_some() {
                    self.leave_voice()?;
                }
                if current.as_ref() != Some(&c) {
                    self.mic = Some(crate::voice::Session::join(self.room.clone(), c)?);
                }
            }
            Mute => {
                self.room.audio.muted.fetch_xor(true, Relaxed);
            }
            Deaf => {
                self.room.audio.deaf.fetch_xor(true, Relaxed);
            }
            Theme => {
                self.prefs.light = !self.prefs.light;
                self.save()?;
            }
            Spatial => {
                self.prefs.flat_audio = !self.prefs.flat_audio;
                self.room.audio.flat.store(self.prefs.flat_audio, Relaxed);
                self.save()?;
            }
            Logout => cx.emit(AccountAction::Logout),
            ChooseDir => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.prefs.download_dir = Some(folder);
                    self.save()?;
                }
            }
            ToggleLink => {
                if self.mcp.take().is_none() {
                    self.mcp = Some(mcp::Link::open(47631, self.shared())?);
                }
            }
            CopyKey => {
                let link = self.mcp.as_ref().context("请先开启 MCP")?;
                cx.write_to_clipboard(ClipboardItem::new_string(link.token()));
                self.note("本次访问令牌已复制，请妥善保管");
            }
            Bridge => {
                let room = self.room.clone();
                if room.tunnel.lock().is_some() {
                    tunnel::disable(&room);
                } else {
                    let port = field.parse().context("请输入 UDP 端口")?;
                    self.job(async move {
                        tunnel::enable(room, port).await?;
                        Ok(Event::Notice(format!("UDP 联机已开启 · 127.0.0.1:{port}")))
                    });
                }
            }
        }
        Ok(())
    }
}
