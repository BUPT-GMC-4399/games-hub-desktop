//! Stateless MCP over Streamable HTTP. No shell, file paths, account or launch tools.
use crate::{room::Room, voice::Pose};
use anyhow::Result;
use parking_lot::RwLock;
use poem::{
    EndpointExt, IntoResponse, Request, Response, Route, Server, handler,
    http::StatusCode,
    listener::TcpAcceptor,
    middleware::SizeLimit,
    post,
    web::{Data, Json},
};
use serde_json::{Value, json};
use std::{
    net::{Ipv4Addr, TcpListener},
    sync::{Arc, Weak},
};
use tokio::task::JoinHandle;
use uuid::Uuid;

#[derive(Clone)]
pub struct Shared {
    pub room: Arc<Room>,
    pub library: Value,
}
#[derive(Clone)]
struct Access {
    token: String,
    data: Weak<RwLock<Shared>>,
}
impl Access {
    // Keep-alive requests on old connections must also lose access on shutdown.
    fn authorize(&self, r: &Request) -> Option<Arc<RwLock<Shared>>> {
        if r.header("origin").is_some()
            || r.header("authorization")
                .and_then(|v| v.strip_prefix("Bearer "))
                != Some(self.token.as_str())
        {
            return None;
        }
        self.data.upgrade()
    }
}
pub struct Link {
    pub port: u16,
    data: Arc<RwLock<Shared>>,
    token: String,
    task: JoinHandle<std::io::Result<()>>,
}
impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
        *self.data.read().room.audio.pose.write() = Pose::default();
    }
}
impl Link {
    pub fn open(port: u16, data: Shared) -> Result<Self> {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let acceptor = TcpAcceptor::from_std(socket)?;
        let data = Arc::new(RwLock::new(data));
        let token = Uuid::new_v4().simple().to_string();
        let access = Access {
            token: token.clone(),
            data: Arc::downgrade(&data),
        };
        let app = Route::new()
            .at("/mcp", post(rpc))
            .at("/position", post(position))
            .data(access)
            .with(SizeLimit::new(32768));
        let task = tokio::spawn(Server::new_with_acceptor(acceptor).run(app));
        Ok(Self {
            port,
            data,
            token,
            task,
        })
    }
    pub fn token(&self) -> String {
        self.token.clone()
    }
    pub fn update(&self, data: Shared) {
        *self.data.write() = data;
    }
}

#[handler]
async fn position(r: &Request, Data(a): Data<&Access>, Json(pose): Json<Pose>) -> StatusCode {
    let Some(data) = a.authorize(r) else {
        return StatusCode::FORBIDDEN;
    };
    if !pose.valid() {
        return StatusCode::BAD_REQUEST;
    }
    *data.read().room.audio.pose.write() = pose;
    StatusCode::NO_CONTENT
}

fn tool(name: &str, data: &Shared) -> Option<Value> {
    let s = data.room.state.read();
    match name {
        "list_library" => Some(data.library.clone()),
        "room_status" => Some(
            json!({"server":s.server.name,"text":s.server.text,"voice":s.server.voice,"members":s.members.len(),"udp":s.game_open}),
        ),
        "list_builds" => Some(Value::Array(
            s.members
                .values()
                .flat_map(|m| m.builds.iter())
                .map(|b| json!(b))
                .collect(),
        )),
        _ => None,
    }
}
#[handler]
async fn rpc(r: &Request, Data(a): Data<&Access>, Json(req): Json<Value>) -> Response {
    let Some(data) = a.authorize(r) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let id = &req["id"];
    let error = |code: i32, msg: &str| {
        Json(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":msg}})).into_response()
    };
    if req["jsonrpc"] != "2.0" || !req["method"].is_string() {
        return error(-32600, "Invalid Request");
    }
    if req.get("id").is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    let result = match req["method"].as_str() {
        Some("initialize") => {
            json!({"protocolVersion":"2025-06-18","serverInfo":{"name":"games-hub-desktop","version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}})
        }
        Some("ping") => json!({}),
        Some("tools/list") => {
            let tools=[("list_library","List local and web games"),("room_status","Get channels and member count"),("list_builds","List P2P builds currently shared")].map(|(name,description)|json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true}}));
            json!({"tools":tools})
        }
        Some("tools/call") => {
            let Some(value) = req["params"]["name"]
                .as_str()
                .and_then(|n| tool(n, &data.read()))
            else {
                return error(-32602, "Unknown tool");
            };
            json!({"content":[{"type":"text","text":value.to_string()}]})
        }
        _ => return error(-32601, "Method not found"),
    };
    Json(json!({"jsonrpc":"2.0","id":id,"result":result})).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn http_access_and_tools() -> Result<()> {
        let room = Room::local(crate::room::Server::new("test".into()), "p".into());
        let link = Link::open(
            0,
            Shared {
                room: room.clone(),
                library: json!(["sample"]),
            },
        )?;
        let url = format!("http://127.0.0.1:{}", link.port);
        let client = reqwest::Client::builder().no_proxy().build()?;
        let call = |method: &str| {
            client.post(format!("{url}/mcp")).json(
                &json!({"id":1,"jsonrpc":"2.0","method":method,"params":{"name":"list_library"}}),
            )
        };
        assert_eq!(call("initialize").send().await?.status(), 403);
        assert_eq!(
            call("initialize")
                .bearer_auth(link.token())
                .header("origin", "http://bad.example")
                .send()
                .await?
                .status(),
            403
        );
        for method in ["initialize", "tools/list", "tools/call"] {
            let data: Value = call(method)
                .bearer_auth(link.token())
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            assert!(data["result"].is_object());
            if method == "tools/call" {
                assert!(data.to_string().contains("sample"));
            }
        }
        let result = client
            .post(format!("{url}/position"))
            .bearer_auth(link.token())
            .json(&json!({"x":1,"y":2,"z":3}))
            .send()
            .await?;
        assert_eq!(result.status(), 204);
        assert_eq!(room.audio.pose.read().z, 3.);
        let old_request = call("tools/list").bearer_auth(link.token());
        drop(link);
        assert_eq!(room.audio.pose.read().z, 0.);
        if let Ok(response) = old_request.send().await {
            assert_eq!(response.status(), 403);
        }
        Ok(())
    }
}
