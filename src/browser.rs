//! OAuth returns to the operating system browser, which delivers only a
//! single-use code to a short-lived listener on the loopback interface.
use crate::hub::SignIn;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use parking_lot::Mutex;
use poem::{
    EndpointExt, Request, Response, Route, Server, get, handler,
    http::StatusCode,
    listener::TcpAcceptor,
    web::{Data, Query},
};
use reqwest::{Client, Url};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    net::{Ipv4Addr, TcpListener},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::oneshot, time::timeout};
use tokio_util::sync::{CancellationToken, DropGuard};
use uuid::Uuid;

#[derive(Deserialize)]
struct Config {
    github_enabled: bool,
    #[serde(default)]
    desktop_github_enabled: bool,
}

pub struct Pending {
    pub url: String,
    verifier: String,
    result: oneshot::Receiver<Result<String>>,
    _shutdown: DropGuard,
}

impl Pending {
    pub async fn prepare(http: &Client, site: &str) -> Result<Self> {
        let cfg: Config = http
            .get(format!("{site}/api/auth/config"))
            .send()
            .await
            .context("无法连接 Games Hub，请检查网络")?
            .error_for_status()
            .context("无法检查站点登录配置")?
            .json()
            .await
            .context("无法读取站点登录配置")?;
        ensure!(cfg.github_enabled, "本站未启用 GitHub 登录，请使用账号密码");
        ensure!(
            cfg.desktop_github_enabled,
            "站点尚未启用浏览器授权，请暂用账号密码登录"
        );
        Self::listen(site)
    }

    fn listen(site: &str) -> Result<Self> {
        let socket =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).context("无法创建本机登录回调，请重试")?;
        socket.set_nonblocking(true)?;
        let addr = socket.local_addr()?;
        let state = Uuid::new_v4().simple().to_string();
        let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = Url::parse(&format!("{site}/api/auth/desktop/github/start"))?;
        url.query_pairs_mut()
            .append_pair("port", &addr.port().to_string())
            .append_pair("state", &state)
            .append_pair("code_challenge", &challenge);
        let (tx, result) = oneshot::channel();
        let data = Arc::new(Callback {
            host: addr.to_string(),
            state,
            tx: Mutex::new(Some(tx)),
        });
        let app = Route::new().at("/oauth/github", get(receive)).data(data);
        let stop = CancellationToken::new();
        let server = Server::new_with_acceptor(TcpAcceptor::from_std(socket)?);
        tokio::spawn(server.run_with_graceful_shutdown(
            app,
            stop.clone().cancelled_owned(),
            Some(Duration::from_secs(1)),
        ));
        Ok(Self {
            url: url.into(),
            verifier,
            result,
            _shutdown: stop.drop_guard(),
        })
    }

    pub async fn wait(self, cancel: CancellationToken) -> Result<SignIn> {
        let code = tokio::select! {
            _=cancel.cancelled()=>bail!("已取消授权"),
            outcome=timeout(Duration::from_secs(600),self.result)=>
                outcome.context("授权超时，请重新使用 GitHub 登录")?.context("本机授权回调已关闭，请重试")??,
        };
        Ok(SignIn::GitHub {
            code,
            verifier: self.verifier,
        })
    }
}

struct Callback {
    host: String,
    state: String,
    tx: Mutex<Option<oneshot::Sender<Result<String>>>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    state: String,
    code: Option<String>,
    error: Option<String>,
}

fn message(status: StatusCode, text: &'static str) -> Response {
    Response::builder()
        .status(status)
        .header("Cache-Control", "no-store")
        .header("Referrer-Policy", "no-referrer")
        .header(
            "Content-Security-Policy",
            "default-src 'none'; frame-ancestors 'none'",
        )
        .content_type("text/plain; charset=utf-8")
        .body(text)
}

#[handler]
async fn receive(
    req: &Request,
    Data(callback): Data<&Arc<Callback>>,
    Query(reply): Query<Reply>,
) -> Response {
    let invalid = || {
        message(
            StatusCode::BAD_REQUEST,
            "该请求与当前授权不匹配，请回到 Games Hub 重新发起登录。",
        )
    };
    if req.header("host") != Some(callback.host.as_str()) || reply.state != callback.state {
        return invalid();
    }
    let result = match (reply.code, reply.error.as_deref()) {
        (Some(code), None) if code.len() == 64 && code.bytes().all(|c| c.is_ascii_hexdigit()) => {
            Ok(code)
        }
        (None, Some(error)) => Err(anyhow::anyhow!(match error {
            "access_denied" => "已取消 GitHub 授权",
            "registration_disabled" => "本站未开放 GitHub 自动注册，请先登录原账号并绑定 GitHub",
            "unavailable" => "本站未启用 GitHub 登录",
            _ => "GitHub 授权失败，请重试或使用账号登录",
        })),
        _ => return invalid(),
    };
    let text = if result.is_ok() {
        "GitHub 已授权。请返回 Games Hub 桌面端继续，可以关闭此页面。"
    } else {
        "GitHub 授权未完成。请返回 Games Hub 桌面端查看原因。"
    };
    let Some(tx) = callback.tx.lock().take() else {
        return invalid();
    };
    if tx.send(result).is_err() {
        return invalid();
    }
    message(StatusCode::OK, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn callback_url(url: &str) -> (String, String) {
        let url = Url::parse(url).unwrap();
        let args = url
            .query_pairs()
            .into_owned()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(url.path(), "/api/auth/desktop/github/start");
        assert_eq!(args.len(), 3);
        (
            format!(
                "http://127.0.0.1:{}/oauth/github?state={}",
                args["port"], args["state"]
            ),
            args["code_challenge"].clone(),
        )
    }

    #[tokio::test]
    async fn browser_return_checks_host_state_pkce_and_replay() -> Result<()> {
        let flow = Pending::listen(crate::hub::SITE)?;
        let (url, challenge) = callback_url(&flow.url);
        let http = Client::builder().no_proxy().build()?;
        let code = "a".repeat(64);
        let success = format!("{url}&code={code}");
        assert_eq!(
            http.get(&success)
                .header("Host", "invalid.example")
                .send()
                .await?
                .status(),
            400
        );
        assert_eq!(
            http.get(format!("{url}bad&code={code}"))
                .send()
                .await?
                .status(),
            400
        );
        assert_eq!(
            http.get(format!("{url}&code=short")).send().await?.status(),
            400
        );
        assert_eq!(
            http.get(format!("{success}&error=access_denied"))
                .send()
                .await?
                .status(),
            400
        );
        let response = http.get(&success).send().await?;
        assert_eq!(response.status(), 200);
        assert!(!response.text().await?.contains(&code));
        assert_eq!(http.get(&success).send().await?.status(), 400);
        let SignIn::GitHub {
            verifier,
            code: returned,
        } = flow.wait(CancellationToken::new()).await?
        else {
            unreachable!()
        };
        assert_eq!(returned, code);
        assert_eq!(
            URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
            challenge
        );
        Ok(())
    }

    #[tokio::test]
    async fn cancelled_and_denied_attempts_do_not_sign_in() -> Result<()> {
        let pending = Pending::listen(crate::hub::SITE)?;
        let token = CancellationToken::new();
        token.cancel();
        assert!(pending.wait(token).await.is_err());
        let pending = Pending::listen(crate::hub::SITE)?;
        let (url, _) = callback_url(&pending.url);
        let http = Client::builder().no_proxy().build()?;
        http.get(format!("{url}&error=access_denied"))
            .send()
            .await?
            .error_for_status()?;
        assert!(pending.wait(CancellationToken::new()).await.is_err());
        Ok(())
    }
}
