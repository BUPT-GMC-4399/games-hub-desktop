//! Dedicated WebView2 child for the game surface. Navigation and controls
//! belong to GPUI. No arbitrary page can send commands to the desktop.
use crate::{Desktop, Event, Page, hub, voice::Pose};
use anyhow::{Result, ensure};
use gpui::Window;
use serde::Deserialize;
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
use uuid::Uuid;
use wry::{
    Rect, WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Signal {
    Ready,
    Expand,
    Pose(Pose),
}

fn decode(source: &str, expected: &str, body: &str) -> Option<Signal> {
    if source != expected || body.len() > 256 {
        return None;
    }
    let signal = serde_json::from_str(body).ok()?;
    match signal {
        Signal::Pose(p) if !p.valid() => None,
        _ => Some(signal),
    }
}

pub struct Player {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub wide: bool,
    pub ready: bool,
    pub started: Instant,
    pub last_pose: Option<Instant>,
    view: WebView,
    _context: WebContext,
    bounds: Cell<Option<(f32, f32, f32, f32)>>,
}

impl Player {
    pub fn start(app: &Desktop, window: &Window, game: &hub::Game) -> Result<Self> {
        ensure!(
            !game.native()
                && !game.slug.is_empty()
                && game
                    .slug
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')),
            "游戏地址无效"
        );
        ensure!(!app.portal.session()?.is_empty(), "请先登录");
        let url = format!("{}/desktop/play/{}", hub::SITE, game.slug);
        Self::create(app, window, game, url)
    }
    #[cfg(feature = "capture")]
    pub fn probe(app: &Desktop, window: &Window, url: String) -> Result<Self> {
        ensure!(app.capture && url.starts_with("http://127.0.0.1:"));
        Self::create(app, window, &app.catalog.games[0], url)
    }
    fn create(app: &Desktop, window: &Window, game: &hub::Game, url: String) -> Result<Self> {
        let mut context = WebContext::new(Some(app.root.join("WebProfile")));
        let expected = url.clone();
        let allowed = url.clone();
        let tx = app.tx.clone();
        let id = Uuid::new_v4();
        let last_update = Cell::new(None::<Instant>);
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_background_color((16, 17, 23, 255))
            .with_focused(false)
            .with_visible(false)
            .with_devtools(false)
            .with_navigation_handler(move |dest| dest == allowed || dest == "about:blank")
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |req| {
                if let Some(signal) = decode(&req.uri().to_string(), &expected, req.body()) {
                    if matches!(signal, Signal::Pose(_)) {
                        if last_update
                            .get()
                            .is_some_and(|at| at.elapsed() < Duration::from_millis(25))
                        {
                            return;
                        }
                        last_update.set(Some(Instant::now()));
                    }
                    let _ = tx.try_send(Event::Player(id, signal));
                }
            })
            .with_url(url)
            .build_as_child(window)?;
        Ok(Self {
            id,
            slug: game.slug.clone(),
            title: game.title.clone(),
            wide: false,
            ready: false,
            started: Instant::now(),
            last_pose: None,
            view,
            _context: context,
            bounds: Cell::new(None),
        })
    }
    pub fn layout(&self, window: &Window, left: f32, top: f32) -> Result<()> {
        let size = window.viewport_size();
        let width = (f32::from(size.width) - left).max(1.);
        let height = (f32::from(size.height) - top).max(1.);
        let bounds = (left, top, width, height);
        if self.bounds.get() != Some(bounds) {
            self.view.set_bounds(Rect {
                position: LogicalPosition::new(left, top).into(),
                size: LogicalSize::new(width, height).into(),
            })?;
            if self.bounds.get().is_none() {
                self.view.set_visible(true)?;
            }
            self.bounds.set(Some(bounds));
        }
        Ok(())
    }
    pub fn hide(&self) -> Result<()> {
        self.view.set_visible(false)?;
        self.bounds.set(None);
        Ok(())
    }
    pub fn restart(&mut self) -> Result<()> {
        self.view.reload()?;
        self.ready = false;
        self.started = Instant::now();
        Ok(())
    }
    pub fn console(&self) -> Result<()> {
        self.view
            .evaluate_script("window.dispatchEvent(new Event('games-hub:open-console'))")?;
        Ok(())
    }
}

impl Desktop {
    pub fn reset_player_pose(&mut self) {
        if self
            .player
            .as_mut()
            .and_then(|p| p.last_pose.take())
            .is_some()
        {
            self.room.web_pose(Pose::default());
        }
    }
    pub fn player_message(&mut self, id: Uuid, message: Signal) -> bool {
        let Some(p) = self.player.as_mut().filter(|p| p.id == id) else {
            return false;
        };
        match message {
            Signal::Ready => p.ready = true,
            Signal::Expand if self.page == Page::Player => p.wide = !p.wide,
            Signal::Pose(pose)
                if self.page == Page::Player
                    && self.room.local_voice(&self.room.state.read()).is_some() =>
            {
                if self.room.web_pose(pose) {
                    p.last_pose = Some(Instant::now())
                }
                return false;
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_current_player_can_report_its_pose() {
        let url = "https://games.luty.tech/desktop/play/echo";
        let sample = r#"{"type":"pose","x":1,"y":0,"z":3,"yaw":90}"#;
        assert!(matches!(
            decode(url, url, sample),
            Some(Signal::Pose(Pose { yaw: 90., .. }))
        ));
        assert!(decode("https://games.luty.tech/play/echo", url, sample).is_none());
        assert!(decode(url, url, &sample.replace("90", "1e9")).is_none());
        assert!(decode(url, url, r#"{"type":"microphone"}"#).is_none());
    }
}
