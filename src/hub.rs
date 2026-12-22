//! Games Hub owns the accounts, OAuth redirect, player sandbox and admin console.
//! Only the dedicated WebView2 profile persists the Games Hub session.
use anyhow::{Context, Result, bail, ensure};
use gpui::{RenderImage, Window};
use reqwest::{Client, Url, header::COOKIE, multipart};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, io::Cursor, path::Path, rc::Rc, sync::Arc, time::Duration};
use uuid::Uuid;
use wry::cookie::Cookie;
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
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub entry_file: String,
    #[serde(default)]
    pub author_username: String,
    #[serde(default)]
    pub windows_entry_file: Option<String>,
    #[serde(default)]
    pub windows_size_bytes: Option<u64>,
}
const SITE_EXE_LIMIT: u64 = 80 * 1024 * 1024;

impl Game {
    pub fn native(&self) -> bool {
        self.kind == "windows_exe"
    }

    pub fn exe_bytes(&self) -> u64 {
        if self.native() {
            self.file_size_bytes
        } else {
            self.windows_size_bytes.unwrap_or_default()
        }
    }
    pub fn exe_hash(&self) -> Option<&str> {
        let entry = if self.native() {
            &self.entry_file
        } else {
            self.windows_entry_file.as_deref()?
        };
        entry
            .strip_suffix(".exe")
            .filter(|h| h.len() == 64 && h.bytes().all(|v| v.is_ascii_hexdigit()))
    }

    pub async fn download(
        &self,
        site: &str,
        client: &Client,
        session: String,
        dir: &Path,
        progress: impl FnMut(u64),
    ) -> Result<crate::library::Installed> {
        use futures_util::TryStreamExt;
        let hash = self.exe_hash().context("站点缺少有效的 EXE 指纹")?;
        ensure!(
            self.exe_bytes() <= SITE_EXE_LIMIT,
            "站点文件超过 80 MiB 上限"
        );
        ensure!(!session.is_empty(), "请重新登录后下载");
        let build = crate::library::Build {
            title: self.title.clone(),
            hash: hash.into(),
            bytes: self.exe_bytes(),
            version: hash[..8].into(),
        };
        build.validate()?;
        let response = client
            .get(format!("{site}/api/native/{}/{hash}", self.id))
            .header(COOKIE, session)
            .timeout(Duration::from_secs(600))
            .send()
            .await?;
        ensure!(
            response.status() == reqwest::StatusCode::OK,
            "下载失败（{}），请登录或刷新目录",
            response.status()
        );
        ensure!(
            response.content_length().is_none_or(|n| n == build.bytes),
            "站点文件长度已改变，请刷新目录"
        );
        let input = tokio_util::io::StreamReader::new(
            response.bytes_stream().map_err(std::io::Error::other),
        );
        crate::library::receive(
            input,
            dir,
            build,
            format!("Games Hub · @{}", self.author_username),
            progress,
        )
        .await
    }
}

pub async fn upload_draft(
    site: &str,
    client: Client,
    session: String,
    game: crate::library::Installed,
) -> Result<Game> {
    ensure!(!session.is_empty(), "登录已过期");
    let build = game.build.clone();
    ensure!(
        build.bytes <= SITE_EXE_LIMIT,
        "站点独立 EXE 上限为 80 MiB，较大文件可通过房间分享"
    );
    let file = tokio::task::spawn_blocking(move || game.verified_file(&game.path)).await??;
    let part = multipart::Part::stream_with_length(tokio::fs::File::from_std(file), build.bytes)
        .file_name("game.exe")
        .mime_str("application/octet-stream")?;
    let form = multipart::Form::new()
        .text("title", build.title)
        .text("status", "draft")
        .text("summary", format!("Windows · v{}", build.version))
        .part("game_file", part);
    let res = client
        .post(format!("{site}/api/games"))
        .header(COOKIE, session)
        .multipart(form)
        .timeout(Duration::from_secs(600))
        .send()
        .await?;
    ensure!(
        res.status() == reqwest::StatusCode::OK,
        "站点未接受 EXE（{}），请确认服务器已升级并检查文件",
        res.status()
    );
    let saved: Game = res.json().await?;
    ensure!(
        saved.exe_hash() == Some(&build.hash),
        "站点返回的指纹不匹配，请在看板检查草稿"
    );
    Ok(saved)
}

#[derive(Deserialize)]
struct Page {
    items: Vec<Game>,
    total: usize,
}
#[derive(Deserialize, Clone)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
}
impl User {
    pub fn name(&self) -> String {
        if crate::library::valid_label(&self.display_name, 32) {
            self.display_name.clone()
        } else {
            self.username.clone()
        }
    }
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
pub enum SignIn {
    Existing(String),
    GitHub {
        code: String,
        verifier: String,
    },
    Password {
        username: String,
        password: String,
        register: bool,
    },
}

pub struct Verified {
    pub user: User,
    pub session: String,
    pub install: Option<Cookie<'static>>,
}

fn session_cookie(c: &Cookie<'_>) -> bool {
    c.name() == "gh_session"
        && c.path() == Some("/api")
        && c.http_only() == Some(true)
        && !c.value().is_empty()
}

fn parse_session(headers: &reqwest::header::HeaderMap) -> Result<Cookie<'static>> {
    let mut c = headers
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|h| Cookie::parse(h.to_str().ok()?.to_owned()).ok())
        .find(session_cookie)
        .context("未收到登录会话，请重新登录")?;
    c.set_domain("games.luty.tech");
    c.set_secure(true);
    Ok(c)
}

#[derive(Clone)]
pub struct Accounts {
    http: Client,
    site: String,
}
impl Accounts {
    #[cfg(feature = "capture")]
    pub fn test_player(&self) -> String {
        format!("{}/desktop/play/probe", self.site)
    }
    pub fn new(http: Client) -> Self {
        Self {
            http,
            site: SITE.into(),
        }
    }

    pub async fn github(&self) -> Result<crate::browser::Pending> {
        crate::browser::Pending::prepare(&self.http, &self.site).await
    }
    pub async fn verify(&self, request: SignIn) -> Result<Option<Verified>> {
        authenticate(&self.http, &self.site, request).await
    }

    pub async fn logout(&self, session: &str) -> Result<()> {
        if !session.is_empty() {
            self.http
                .post(format!("{}/api/auth/logout", self.site))
                .header(COOKIE, session)
                .send()
                .await?
                .error_for_status()?;
        }
        Ok(())
    }
}

async fn authenticate(http: &Client, site: &str, request: SignIn) -> Result<Option<Verified>> {
    let (session, install) = match request {
        SignIn::Existing(s) if s.is_empty() => return Ok(None),
        SignIn::Existing(s) => (s, None),
        SignIn::GitHub { code, verifier } => {
            let response = http
                .post(format!("{site}/api/auth/desktop/exchange"))
                .json(&serde_json::json!({"code":code,"code_verifier":verifier}))
                .send()
                .await
                .context("无法连接 Games Hub，请重新授权")?;
            ensure!(
                response.status().is_success(),
                "授权码无效或已过期，请重新使用 GitHub 登录"
            );
            let cookie = parse_session(response.headers())?;
            (format!("gh_session={}", cookie.value()), Some(cookie))
        }
        SignIn::Password {
            username,
            password,
            register,
        } => {
            let endpoint = if register { "register" } else { "login" };
            let response = http
                .post(format!("{site}/api/auth/{endpoint}"))
                .json(&serde_json::json!({"username":username,"password":password}))
                .send()
                .await
                .context("无法连接 Games Hub，请检查网络后重试")?;
            match response.status().as_u16() {
                200..=299 => (),
                400 if register => bail!("请检查用户名格式和密码长度"),
                401 => bail!("用户名或密码不正确"),
                409 => bail!("该用户名已被使用，请直接登录或更换用户名"),
                429 => bail!("请求过于频繁，请稍后重试"),
                _ => bail!("Games Hub 暂时无法登录，请稍后重试"),
            }
            let c = parse_session(response.headers())?;
            (format!("gh_session={}", c.value()), Some(c))
        }
    };
    // A stored cookie or a successful form submission alone never unlocks the app.
    let response = http
        .get(format!("{site}/api/auth/me"))
        .header(COOKIE, &session)
        .send()
        .await
        .context("无法验证登录状态，请检查网络后重试")?;
    if matches!(response.status().as_u16(), 401 | 403) {
        return Ok(None);
    }
    let me: Me = response
        .error_for_status()
        .context("登录验证服务暂不可用")?
        .json()
        .await
        .context("无法读取 Games Hub 账号信息")?;
    Ok(me.user.map(|user| Verified {
        user,
        session,
        install,
    }))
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
    unlocked: Rc<Cell<bool>>,
    view: WebView,
    _context: WebContext,
}
impl Portal {
    pub fn new(window: &Window, root: &Path) -> Result<Self> {
        let mut context = WebContext::new(Some(root.join("WebProfile")));
        let unlocked = Rc::new(Cell::new(false));
        let access = unlocked.clone();
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_devtools(false)
            .with_visible(false)
            .with_focused(false)
            .with_navigation_handler(move |url| {
                url == "about:blank" || (access.get() && allowed(&url))
            })
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_url("about:blank")
            .build_as_child(window)
            .context("请检查 Microsoft Edge WebView2 Runtime")?;
        Ok(Self {
            unlocked,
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
    pub fn unlock(&self, allow: bool) {
        self.unlocked.set(allow);
    }
    pub fn install(&self, value: &Cookie<'_>) -> Result<()> {
        self.view.set_cookie(value)?;
        Ok(())
    }
    pub fn forget(&self) -> Result<()> {
        for cookie in self.view.cookies_for_url(&format!("{SITE}/api/auth/me"))? {
            if cookie.name() == "gh_session" {
                self.view.delete_cookie(&cookie)?;
            }
        }
        ensure!(self.session()?.is_empty(), "无法清除本机登录信息，请重试");
        Ok(())
    }
    pub fn open(&self, path: &str) -> Result<()> {
        ensure!(self.unlocked.get(), "请先登录");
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
            .find(|c| session_cookie(c))
            .map(|c| format!("gh_session={}", c.value()))
            .unwrap_or_default())
    }
}

// Only compiled into tests and the hidden, temporary screenshot profile.
#[cfg(any(test, feature = "capture"))]
pub fn local_accounts() -> Result<Accounts> {
    use poem::{EndpointExt, web::Data};
    use poem::{
        Request, Response, Route, Server, get, handler, http::StatusCode, listener::TcpAcceptor,
        post, web::Json,
    };
    use serde_json::{Value, json};
    use std::sync::atomic::{AtomicBool, Ordering};
    type Active = Arc<AtomicBool>;
    type Challenge = Arc<parking_lot::Mutex<Option<String>>>;
    #[handler]
    fn config() -> Json<Value> {
        Json(json!({"github_enabled":true,"desktop_github_enabled":true}))
    }
    #[handler]
    fn browser_start(
        poem::web::Query(query): poem::web::Query<std::collections::HashMap<String, String>>,
        challenge: Data<&Challenge>,
    ) -> Response {
        let port = query["port"].parse::<u16>().unwrap();
        let mut callback = Url::parse(&format!("http://127.0.0.1:{port}/oauth/github")).unwrap();
        callback
            .query_pairs_mut()
            .append_pair("state", &query["state"])
            .append_pair("code", &"a".repeat(64));
        *challenge.lock() = Some(query["code_challenge"].clone());
        Response::builder()
            .status(StatusCode::FOUND)
            .header("Location", callback.as_str())
            .finish()
    }
    #[handler]
    fn exchange(
        Json(body): Json<Value>,
        challenge: Data<&Challenge>,
        active: Data<&Active>,
    ) -> Response {
        use base64::Engine;
        use sha2::{Digest, Sha256};
        let verifier = body["code_verifier"].as_str().unwrap_or_default();
        let expected = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(Sha256::digest(verifier.as_bytes()));
        if body["code"] != "a".repeat(64) || challenge.lock().take() != Some(expected) {
            return Response::builder()
                .status(StatusCode::UNAUTHORIZED)
                .finish();
        }
        signed_in(&active)
    }
    #[handler]
    fn sign_in(Json(body): Json<Value>, active: Data<&Active>) -> Response {
        if body["username"] != "test_user" || body["password"] != "local_fixture" {
            return Response::builder()
                .status(StatusCode::UNAUTHORIZED)
                .finish();
        }
        signed_in(&active)
    }
    fn signed_in(active: &Active) -> Response {
        active.store(true, Ordering::Release);
        Response::builder()
            .header(
                "Set-Cookie",
                "gh_session=fixture; HttpOnly; SameSite=Lax; Secure; Path=/api; Max-Age=3600",
            )
            .finish()
    }
    #[handler]
    fn who_am_i(request: &Request, active: Data<&Active>) -> Json<Value> {
        let user = if request.header("cookie") == Some("gh_session=fixture")
            && active.load(Ordering::Acquire)
        {
            json!({"id":"00000000-0000-4000-8000-000000000001","username":"test_user","display_name":"社区玩家","is_admin":false})
        } else {
            Value::Null
        };
        Json(json!({"user":user}))
    }
    #[handler]
    fn sign_out(request: &Request, active: Data<&Active>) -> StatusCode {
        if request.header("cookie") == Some("gh_session=fixture") {
            active.store(false, Ordering::Release);
        }
        StatusCode::NO_CONTENT
    }
    #[handler]
    fn player_probe() -> poem::web::Html<&'static str> {
        poem::web::Html(
            r#"<script>
        const send = type => window.ipc.postMessage(JSON.stringify({type}));
        window.addEventListener('games-hub:open-console', () => send('expand'));
        window.ipc.postMessage(JSON.stringify({type:"pose",x:2,y:0,z:3,yaw:90}));
        send('ready');
        </script>"#,
        )
    }
    let routes = Route::new()
        .at("/desktop/play/probe", get(player_probe))
        .at("/api/auth/config", get(config))
        .at("/api/auth/desktop/github/start", get(browser_start))
        .at("/api/auth/desktop/exchange", post(exchange))
        .at("/api/auth/login", post(sign_in))
        .at("/api/auth/register", post(sign_in))
        .at("/api/auth/me", get(who_am_i))
        .at("/api/auth/logout", post(sign_out))
        .data(Challenge::default())
        .data(Arc::new(AtomicBool::new(false)));
    let socket = std::net::TcpListener::bind("127.0.0.1:0")?;
    socket.set_nonblocking(true)?;
    let site = format!("http://{}", socket.local_addr()?);
    tokio::spawn(Server::new_with_acceptor(TcpAcceptor::from_std(socket)?).run(routes));
    let http = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(4))
        .build()?;
    Ok(Accounts { http, site })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn web_game_can_offer_a_separate_windows_build() -> Result<()> {
        use poem::{EndpointExt, Route, Server, get, listener::TcpAcceptor, web::Data};

        #[poem::handler]
        fn file(request: &poem::Request, Data(bytes): Data<&Vec<u8>>) -> Vec<u8> {
            assert_eq!(request.header("cookie"), Some("gh_session=fixture"));
            bytes.clone()
        }
        let temp = tempfile::tempdir()?;
        let sample = crate::library::sample(temp.path());
        let hash = sample.build.hash;
        let bytes = std::fs::read(sample.path)?;
        let mut game: Game = serde_json::from_value(serde_json::json!({
            "id":Uuid::nil(),"slug":"dual","title":"Game","summary":"","tags":[],"play_count":0,"like_count":0,
            "entry_file":"index.html","file_size_bytes":4500,"windows_entry_file":format!("{hash}.exe"),"windows_size_bytes":bytes.len()
        }))?;
        assert!(!game.native());
        assert_eq!(game.exe_bytes(), sample.build.bytes);
        assert_eq!(game.exe_hash(), Some(hash.as_str()));
        let path = format!("/api/native/{}/{hash}", game.id);
        let route = Route::new().at(path, get(file)).data(bytes);
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let site = format!("http://{}", listener.local_addr()?);
        let server =
            tokio::spawn(Server::new_with_acceptor(TcpAcceptor::from_std(listener)?).run(route));
        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()?;
        let dir = temp.path().join("installed");
        assert!(
            game.download(&site, &http, String::new(), &dir, |_| {})
                .await
                .is_err()
        );
        let installed = game
            .download(&site, &http, "gh_session=fixture".into(), &dir, |_| {})
            .await?;
        server.abort();
        installed.verified_file(&installed.path)?;
        assert_eq!(installed.build.hash, hash);
        game.windows_entry_file = Some("../bad.exe".into());
        assert_eq!(game.exe_hash(), None);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a disposable Games Hub server on ECHO_TEST_PORT and release Echo Bay"]
    async fn native_round_trip() -> Result<()> {
        use crate::library::{Build, Installed};
        let port = std::env::var("ECHO_TEST_PORT")?.parse::<u16>()?;
        let site = format!("http://127.0.0.1:{port}");
        let http = client()?;
        let account = authenticate(
            &http,
            &site,
            SignIn::Password {
                username: format!("echo{}", &Uuid::new_v4().simple().to_string()[..10]),
                password: Uuid::new_v4().to_string(),
                register: true,
            },
        )
        .await?
        .context("registration failed")?;
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release/echo-bay.exe");
        let build = Build::inspect(&path, "回声湾".into(), "1.0".into())?;
        let local = Installed {
            build: build.clone(),
            path,
            source: "test".into(),
        };
        let session = account.session;
        let game = upload_draft(&site, http.clone(), session.clone(), local).await?;
        let out = tempfile::tempdir()?;
        assert!(
            game.download(&site, &http, session.clone(), out.path(), |_| {})
                .await
                .is_err()
        );
        http.patch(format!("{site}/api/games/{}", game.slug))
            .header(COOKIE, &session)
            .multipart(multipart::Form::new().text("status", "published"))
            .send()
            .await?
            .error_for_status()?;
        let saved = game
            .download(&site, &http, session, out.path(), |_| {})
            .await?;
        assert_eq!(saved.build.hash, build.hash);
        assert_eq!(saved.build.bytes, build.bytes);
        saved.verified_file(&saved.path)?;
        Ok(())
    }

    #[tokio::test]
    async fn external_browser_callback_creates_and_verifies_an_independent_session() -> Result<()> {
        let accounts = local_accounts()?;
        let flow = accounts.github().await?;
        // A separate HTTP client simulates the system browser with no shared cookie jar.
        let browser = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(4))
            .build()?;
        let result = browser.get(&flow.url).send().await?.error_for_status()?;
        assert_eq!(result.url().path(), "/oauth/github");
        assert!(!result.headers().contains_key(reqwest::header::SET_COOKIE));
        let request = flow.wait(Default::default()).await?;
        let user = accounts.verify(request).await?.expect("verified user");
        assert_eq!(user.user.username, "test_user");
        assert!(user.install.as_ref().is_some_and(session_cookie));
        Ok(())
    }

    #[tokio::test]
    async fn password_and_registration_need_a_verified_session() -> Result<()> {
        let api = local_accounts()?;
        for register in [true, false] {
            let request = |password: &str| SignIn::Password {
                register,
                username: "test_user".into(),
                password: password.into(),
            };
            assert!(api.verify(request("bad_password")).await.is_err());
            let proof = api
                .verify(request("local_fixture"))
                .await?
                .expect("authenticated");
            assert_eq!(proof.user.name(), "社区玩家");
            let c = proof.install.expect("browser cookie");
            assert!(session_cookie(&c));
            assert_eq!(c.domain(), Some("games.luty.tech"));
            assert_eq!(c.secure(), Some(true));
            let resumed = api
                .verify(SignIn::Existing(proof.session.clone()))
                .await?
                .expect("resume");
            assert_eq!(resumed.user.id, proof.user.id);
            assert!(resumed.install.is_none());
            api.logout(&proof.session).await?;
            assert!(api.verify(SignIn::Existing(proof.session)).await?.is_none());
        }
        Ok(())
    }

    #[tokio::test]
    async fn missing_and_expired_sessions_stay_locked() -> Result<()> {
        let api = local_accounts()?;
        for s in ["", "gh_session=expired"] {
            assert!(api.verify(SignIn::Existing(s.into())).await?.is_none());
        }
        let mut headers = reqwest::header::HeaderMap::new();
        for h in [
            "gh_session=test; Path=/api",
            "gh_session=test; HttpOnly; Path=/",
            "other=test; HttpOnly; Path=/api",
        ] {
            headers.insert(reqwest::header::SET_COOKIE, h.parse()?);
            assert!(parse_session(&headers).is_err());
        }
        Ok(())
    }

    #[tokio::test]
    async fn unavailable_server_cannot_restore_a_saved_session() -> Result<()> {
        let socket = std::net::TcpListener::bind("127.0.0.1:0")?;
        let site = format!("http://{}", socket.local_addr()?);
        drop(socket);
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()?;
        assert!(
            authenticate(
                &client,
                &site,
                SignIn::Existing("gh_session=fixture".into())
            )
            .await
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn restrict_web_navigation() {
        assert!(allowed("https://github.com/login/oauth/authorize"));
        assert!(!allowed("https://github.com@malicious.example/"));
        assert!(!allowed("http://games.luty.tech/"));
        assert!(!allowed("https://games.luty.tech.evil.example/"));
    }
}
