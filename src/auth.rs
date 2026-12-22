//! The desktop and its network services only exist during a verified session.
use crate::{
    Desktop, Page,
    hub::{self, Portal, SignIn, Verified},
    input::TextInput,
    library::Preferences,
    room::Command,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{AppContext, Context, Entity, EventEmitter, RenderImage, Window};
use std::{
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

pub enum AccountAction {
    Recheck,
    Logout,
}
impl EventEmitter<AccountAction> for Desktop {}

pub struct BrowserLogin {
    pub url: Option<String>,
    _cancel: tokio_util::sync::DropGuard,
}

pub struct Gate {
    pub root: PathBuf,
    pub client: reqwest::Client,
    pub logo: Arc<RenderImage>,
    pub capture: bool,
    accounts: hub::Accounts,
    pub portal: Option<Rc<Portal>>,
    pub desktop: Option<Entity<Desktop>>,
    pub username: Entity<TextInput>,
    pub password: Entity<TextInput>,
    pub register: bool,
    pub github: Option<BrowserLogin>,
    pub busy: bool,
    pub retry: bool,
    pub error: Option<String>,
    session: String,
    generation: u64,
    checked: Instant,
}

impl Gate {
    pub fn new(
        root: PathBuf,
        client: reqwest::Client,
        logo: Arc<RenderImage>,
        capture: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            root,
            accounts: hub::Accounts::new(client.clone()),
            client,
            logo,
            capture,
            portal: None,
            desktop: None,
            username: cx.new(|cx| TextInput::new("输入用户名", cx)),
            password: cx.new(TextInput::password),
            register: false,
            github: None,
            busy: false,
            retry: false,
            error: None,
            session: String::new(),
            generation: 0,
            checked: Instant::now(),
        };
        #[cfg(feature = "capture")]
        if capture {
            this.accounts = hub::local_accounts().expect("isolated test auth");
        }
        this.resume(window, cx);
        cx.spawn_in(window, async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(750))
                    .await;
                if weak
                    .update_in(cx, |gate, w, cx| gate.poll(w, cx, false))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        this
    }

    fn portal(&self) -> Result<&Rc<Portal>> {
        self.portal
            .as_ref()
            .context("无法初始化登录组件，请检查 WebView2 Runtime 后重试")
    }

    pub fn resume(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.desktop.is_some() {
            return;
        }
        if self.portal.is_none() {
            self.portal = Portal::new(w, &self.root).ok().map(Rc::new);
        }
        self.error = None;
        self.retry = false;
        match self.portal().and_then(|p| p.session()) {
            Ok(s) if !s.is_empty() => self.check(SignIn::Existing(s), w, cx),
            Ok(_) => (),
            Err(e) => {
                self.retry = true;
                self.error = Some(e.to_string());
            }
        }
        cx.notify();
    }

    pub fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.desktop.is_some() || self.github.is_some() || self.portal.is_none() {
            return;
        }
        let username = self.username.read(cx).content.trim().to_owned();
        let password = self.password.read(cx).content.to_string();
        if username.is_empty() || password.is_empty() {
            self.error = Some("请输入用户名和密码".into());
        } else if self.register && !(6..=128).contains(&password.len()) {
            self.error = Some("密码长度须为 6 至 128 字节".into());
        } else {
            self.password.update(cx, |i, cx| i.reset(w, cx));
            self.check(
                SignIn::Password {
                    username,
                    password,
                    register: self.register,
                },
                w,
                cx,
            );
        }
        cx.notify();
    }

    pub fn github(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.busy || self.desktop.is_some() || self.github.is_some() || self.portal.is_none() {
            return;
        }
        self.password.update(cx, |i, cx| i.reset(w, cx));
        self.generation += 1;
        let generation = self.generation;
        let cancel = tokio_util::sync::CancellationToken::new();
        self.github = Some(BrowserLogin {
            url: None,
            _cancel: cancel.clone().drop_guard(),
        });
        self.error = None;
        self.retry = false;
        cx.notify();
        let accounts = self.accounts.clone();
        let task = tokio::spawn(async move { accounts.github().await });
        cx.spawn_in(w, async move |weak, cx| {
            let pending = task.await.context("无法启动浏览器授权").and_then(|r| r);
            let result = match pending {
                Err(e) => Err(e),
                Ok(pending) => {
                    if cancel.is_cancelled() {
                        return;
                    }
                    if weak
                        .update_in(cx, |g, _, cx| {
                            if let Some(login) = &mut g.github {
                                login.url = Some(pending.url.clone());
                                g.reopen(cx);
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        return;
                    }
                    pending.wait(cancel).await
                }
            };
            let _ = weak.update_in(cx, |g, w, cx| {
                if g.generation != generation {
                    return;
                }
                g.github = None;
                match result {
                    Ok(request) => g.check(request, w, cx),
                    Err(e) => g.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reopen(&self, cx: &Context<Self>) {
        if let Some(url) = self.github.as_ref().and_then(|p| p.url.as_deref())
            && !self.capture
        {
            cx.open_url(url);
        }
    }

    pub fn cancel_github(&mut self, cx: &mut Context<Self>) {
        if self.github.take().is_some() {
            self.generation += 1;
            cx.notify();
        }
    }

    #[cfg(feature = "capture")]
    pub fn capture_accounts(&self) -> hub::Accounts {
        assert!(self.capture);
        self.accounts.clone()
    }

    pub fn poll(&mut self, w: &mut Window, cx: &mut Context<Self>, force: bool) {
        if self.desktop.is_none() {
            return;
        }
        let due = self.checked.elapsed() >= Duration::from_secs(30);
        if !force
            && !due
            && !self
                .desktop
                .as_ref()
                .is_some_and(|d| matches!(d.read(cx).page, Page::Portal | Page::Player))
        {
            return;
        }
        let Ok(portal) = self.portal() else { return };
        match portal.session() {
            Err(_) => self.lock(true, Some("读取登录状态失败，请重试".into()), cx),
            Ok(s) => {
                if s.is_empty() || s != self.session {
                    self.lock(false, None, cx);
                } else if (force || due) && !self.busy {
                    self.check(SignIn::Existing(s), w, cx);
                }
            }
        }
    }

    fn check(&mut self, request: SignIn, w: &Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.error = None;
        self.retry = false;
        self.generation += 1;
        let generation = self.generation;
        let accounts = self.accounts.clone();
        let task = tokio::spawn(async move { accounts.verify(request).await });
        cx.spawn_in(w, async move |weak, cx| {
            let result = task.await.context("登录验证中断").and_then(|r| r);
            let _ = weak.update_in(cx, |gate, w, cx| {
                if generation != gate.generation {
                    return;
                }
                gate.busy = false;
                match result {
                    Ok(Some(proof)) => {
                        if let Err(err) = gate.enter(proof, w, cx) {
                            gate.lock(true, Some(err.to_string()), cx);
                        }
                    }
                    Ok(None) => gate.lock(false, Some("登录已过期，请重新登录".into()), cx),
                    Err(err) => {
                        let retry = gate.desktop.is_some()
                            || gate
                                .portal()
                                .is_ok_and(|p| p.session().is_ok_and(|s| !s.is_empty()));
                        gate.lock(retry, Some(err.to_string()), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn enter(&mut self, proof: Verified, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let portal = self.portal()?.clone();
        if let Some(cookie) = proof.install {
            portal.install(&cookie)?;
        }
        ensure!(
            !proof.session.is_empty() && portal.session()? == proof.session,
            "登录状态已变更，请重新登录"
        );
        self.checked = Instant::now();
        if let Some(app) = &self.desktop {
            ensure!(
                app.read(cx).account.id == proof.user.id,
                "账号已变更，请重新登录"
            );
            app.update(cx, |d, cx| {
                let changed = d.name() != proof.user.name();
                d.account = proof.user;
                if changed {
                    let _ = d.room.send(Command::Nick(d.name()));
                }
                cx.notify();
            });
        } else {
            let prefs =
                Preferences::read(&self.root).context("无法读取本机游戏库，请检查配置文件")?;
            self.username.update(cx, |i, cx| i.reset(w, cx));
            self.password.update(cx, |i, cx| i.reset(w, cx));
            self.error = None;
            self.register = false;
            self.github = None;
            self.retry = false;
            self.session = proof.session;
            portal.close()?;
            portal.unlock(true);
            let app = cx.new(|cx| Desktop::new(self, proof.user, portal, prefs, w, cx));
            cx.subscribe_in(&app, w, |this, source, event, w, cx| {
                if this.desktop.as_ref() != Some(source) {
                    return;
                }
                match event {
                    AccountAction::Recheck => this.poll(w, cx, true),
                    AccountAction::Logout => this.logout(cx),
                }
            })
            .detach();
            self.desktop = Some(app);
        }
        cx.notify();
        Ok(())
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        let session = std::mem::take(&mut self.session);
        self.lock(false, None, cx);
        let accounts = self.accounts.clone();
        tokio::spawn(async move {
            let _ = accounts.logout(&session).await;
        });
    }

    fn lock(&mut self, retry: bool, error: Option<String>, cx: &mut Context<Self>) {
        // A delayed /me response for the previous session cannot reopen the desktop.
        self.generation += 1;
        self.busy = false;
        self.github = None;
        self.retry = retry;
        self.error = error;
        self.session.clear();
        if let Some(d) = self.desktop.take() {
            d.update(cx, |d, _| d.shutdown());
        }
        if let Some(portal) = &self.portal {
            portal.unlock(false);
            let _ = portal.close();
            if !retry && portal.forget().is_err() {
                self.error = Some("清除登录信息失败，请重启客户端后重试".into());
            }
        }
        cx.notify();
    }
}
