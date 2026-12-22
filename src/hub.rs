//! The site owns the sign-in form, OAuth redirect, player sandbox and admin console.
//! Only the dedicated WebView2 profile persists the Games Hub session.
use anyhow::{Context, Result, bail, ensure};
use gpui::{RenderImage, Window};
use reqwest::{Client, Url, header::COOKIE, multipart};
use serde::{Deserialize, Serialize};
use std::{io::Cursor, path::Path, sync::Arc, time::Duration};
use uuid::Uuid;
use wry::{
    Rect, WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};

pub const SITE: &str = "https://games.luty.tech";
#[derive(Clone, Serialize, Deserialize)]
pub struct Game {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub play_count: u64,
    pub like_count: u64,
    pub cover_url: Option<String>,
    pub file_size_bytes: u64,
}
#[derive(Deserialize)]
struct Page {
    items: Vec<Game>,
    total: usize,
}
#[derive(Deserialize, Clone)]
pub struct User {
    pub display_name: String,
    pub is_admin: bool,
}
#[derive(Deserialize)]
struct Me {
    user: Option<User>,
}

pub fn client() -> Result<Client> {
    Ok(Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(18))
        .build()?)
}
pub async fn catalog(http: &Client) -> Result<Vec<Game>> {
    let mut games = vec![];
    loop {
        let page: Page = http
            .get(format!("{SITE}/api/games?limit=60&offset={}", games.len()))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if page.items.is_empty() {
            break;
        }
        games.extend(page.items);
        if games.len() >= page.total {
            break;
        }
    }
    Ok(games)
}

pub fn decode(bytes: &[u8]) -> Result<Arc<RenderImage>> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    let source = reader.decode()?;
    let mut img = if source.width() > 1280 || source.height() > 800 {
        source.thumbnail(1280, 800)
    } else {
        source
    }
    .into_rgba8();
    for p in img.pixels_mut() {
        p.0.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new(vec![image::Frame::new(img)])))
}
pub async fn cover(http: &Client, url: &str) -> Result<Arc<RenderImage>> {
    ensure!(url.starts_with("/covers/"), "封面地址无效");
    let mut res = http
        .get(format!("{SITE}{url}"))
        .send()
        .await?
        .error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await? {
        ensure!(bytes.len() + chunk.len() <= 8 << 20, "封面超过 8 MiB");
        bytes.extend_from_slice(&chunk);
    }
    tokio::task::spawn_blocking(move || decode(&bytes)).await?
}
pub async fn me(http: &Client, session: String) -> Result<Option<User>> {
    if session.is_empty() {
        return Ok(None);
    }
    let me: Me = http
        .get(format!("{SITE}/api/auth/me"))
        .header(COOKIE, session)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(me.user)
}

pub async fn feedback(
    http: &Client,
    session: String,
    id: Uuid,
    description: String,
    png: &Path,
) -> Result<()> {
    ensure!(!session.is_empty(), "请先登录 Games Hub");
    ensure!(
        !description.trim().is_empty() && description.chars().count() <= 2000,
        "请填写 1 到 2000 字的复现步骤"
    );
    ensure!(
        tokio::fs::metadata(png).await?.len() <= 16 << 20,
        "原图不能超过 16 MiB"
    );
    let raw = tokio::fs::read(png).await?;
    let image = tokio::task::spawn_blocking(move || -> Result<_> {
        let mut reader = image::ImageReader::new(Cursor::new(raw)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(128 << 20);
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        reader.limits(limits);
        let image = reader.decode()?.thumbnail(1200, 830);
        let mut data = Cursor::new(Vec::new());
        image.write_to(&mut data, image::ImageFormat::Png)?;
        Ok(data.into_inner())
    })
    .await??;
    let form = multipart::Form::new()
        .text("kind", "bug")
        .text("description", description)
        .part(
            "screenshot",
            multipart::Part::bytes(image)
                .file_name("game.png")
                .mime_str("image/png")?,
        );
    let res = http
        .post(format!("{SITE}/api/feedback/{id}"))
        .header(COOKIE, session)
        .header("X-Games-Hub-Feedback", "1")
        .multipart(form)
        .send()
        .await?;
    if !res.status().is_success() {
        let code = res.status();
        let message = res.json::<serde_json::Value>().await.unwrap_or_default();
        bail!(
            "提交失败 ({code}) {}",
            message["error"].as_str().unwrap_or("请检查登录状态")
        )
    }
    Ok(())
}

fn allowed(url: &str) -> bool {
    url == "about:blank"
        || Url::parse(url).is_ok_and(|u| {
            u.scheme() == "https"
                && u.port().is_none()
                && matches!(
                    u.host_str(),
                    Some("games.luty.tech" | "github.com" | "www.github.com")
                )
        })
}
pub struct Portal {
    view: WebView,
    _context: WebContext,
}
impl Portal {
    pub fn new(window: &Window, root: &Path) -> Result<Self> {
        let mut context = WebContext::new(Some(root.join("WebProfile")));
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_visible(false)
            .with_focused(false)
            .with_navigation_handler(|url| allowed(&url))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_url("about:blank")
            .build_as_child(window)
            .context("请检查 Microsoft Edge WebView2 Runtime")?;
        Ok(Self {
            view,
            _context: context,
        })
    }
    pub fn bounds(&self, window: &Window, left: f32, top: f32) -> Result<()> {
        let size = window.viewport_size();
        self.view.set_bounds(Rect {
            position: LogicalPosition::new(left, top).into(),
            size: LogicalSize::new(
                (f32::from(size.width) - left).max(1.),
                (f32::from(size.height) - top).max(1.),
            )
            .into(),
        })?;
        Ok(())
    }
    pub fn open(&self, path: &str) -> Result<()> {
        ensure!(path.starts_with('/'), "无效页面");
        self.view.load_url(&format!("{SITE}{path}"))?;
        self.view.set_visible(true)?;
        Ok(())
    }
    pub fn close(&self) -> Result<()> {
        self.view.set_visible(false)?;
        self.view.load_url("about:blank")?;
        Ok(())
    }
    pub fn session(&self) -> Result<String> {
        let cookies = self.view.cookies_for_url(&format!("{SITE}/api/auth/me"))?;
        Ok(cookies
            .iter()
            .find(|c| {
                c.name() == "gh_session" && c.path() == Some("/api") && c.http_only() == Some(true)
            })
            .map(|c| format!("gh_session={}", c.value()))
            .unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_web_navigation() {
        assert!(allowed("https://github.com/login/oauth/authorize"));
        assert!(!allowed("https://github.com@malicious.example/"));
        assert!(!allowed("http://games.luty.tech/"));
        assert!(!allowed("https://games.luty.tech.evil.example/"));
    }
}
