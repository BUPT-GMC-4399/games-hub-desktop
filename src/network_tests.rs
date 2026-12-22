use super::{library, room::*, tunnel};
use std::sync::Arc;
use tokio::{
    net::UdpSocket,
    time::{Duration, sleep, timeout},
};

async fn until(f: impl Fn() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !f() {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("network state did not converge");
}
async fn start() -> (Arc<Room>, String) {
    let server = Room::local(Server::new("测试".into()), "host".into());
    let ticket = server.host(false).await.unwrap();
    (server, ticket)
}

#[tokio::test]
async fn member_chat_and_download_through_host() {
    let (host, ticket) = start().await;
    let a = Room::join(&ticket, "A".into(), false).await.unwrap();
    let b = Room::join(&ticket, "B".into(), false).await.unwrap();
    a.send(Command::Post("综合讨论".into(), "收到".into()))
        .unwrap();
    until(|| b.state.read().server.history.len() == 1).await;
    assert_eq!(b.state.read().server.history[0].author, "A");
    let dir = tempfile::tempdir().unwrap();
    let f = library::sample(dir.path());
    let hash = f.build.hash.clone();
    a.publish(f).unwrap();
    until(|| b.state.read().members[&a.id].builds.len() == 1).await;
    let received = b
        .download(a.id, &hash, &dir.path().join("client"), |_| {})
        .await
        .unwrap();
    assert_eq!(received.build.hash, hash);
    a.unpublish(&hash).unwrap();
    until(|| b.state.read().members[&a.id].builds.is_empty()).await;
    assert!(b.download(a.id, &hash, dir.path(), |_| {}).await.is_err());
    b.close();
    a.close();
    host.close();
}

#[tokio::test]
async fn forwards_udp_request_and_reply() {
    let (host, ticket) = start().await;
    let game = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let player = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    tunnel::enable(host.clone(), game.local_addr().unwrap().port())
        .await
        .unwrap();
    let guest = Room::join(&ticket, "client".into(), false).await.unwrap();
    let port = UdpSocket::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    tunnel::enable(guest.clone(), port).await.unwrap();
    timeout(Duration::from_secs(5), async {
        player.send_to(b"hello", ("127.0.0.1", port)).await.unwrap();
        let mut buf = [0; 64];
        let (n, addr) = game.recv_from(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], b"hello");
        game.send_to(b"ack", addr).await.unwrap();
        let n = player.recv(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], b"ack");
    })
    .await
    .unwrap();
    tunnel::disable(&host);
    until(|| guest.tunnel.lock().is_none()).await;
    timeout(Duration::from_secs(3), async {
        while UdpSocket::bind(("127.0.0.1", port)).await.is_err() {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("guest UDP port stayed bound after host stopped");
    host.close();
    guest.close();
}

#[tokio::test]
async fn voice_is_scoped_to_the_selected_channel_and_ends_with_host() {
    let (host, ticket) = start().await;
    let a = Room::join(&ticket, "sender".into(), false).await.unwrap();
    let b = Room::join(&ticket, "listener".into(), false).await.unwrap();
    let first = host.state.read().server.voice[0].clone();
    let second = host.state.read().server.voice[1].clone();
    host.send(Command::Voice(Some(first.clone()))).unwrap();
    a.send(Command::Voice(Some(first.clone()))).unwrap();
    b.send(Command::Voice(Some(second))).unwrap();
    until(|| {
        a.state
            .read()
            .members
            .values()
            .filter(|p| p.voice.is_some())
            .count()
            == 3
    })
    .await;
    let frame = [0u8; crate::voice::FRAME];
    a.route_voice(a.id, &frame);
    until(|| host.audio.has_audio(a.id)).await;
    assert!(!b.audio.has_audio(a.id));
    b.send(Command::Voice(Some(first.clone()))).unwrap();
    until(|| b.state.read().members[&b.id].voice.as_ref() == Some(&first)).await;
    a.route_voice(a.id, &frame);
    until(|| b.audio.has_audio(a.id)).await;
    host.close();
    until(|| a.stop.is_cancelled() && b.stop.is_cancelled()).await;
    assert!(!host.hosting());
}

#[tokio::test]
async fn wrong_invite_is_rejected() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let (host, ticket) = start().await;
    let mut parts: serde_json::Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(&ticket[4..]).unwrap()).unwrap();
    parts[2] = serde_json::json!(uuid::Uuid::new_v4());
    let forged = format!("gh1.{}", URL_SAFE_NO_PAD.encode(parts.to_string()));
    assert!(Room::join(&forged, "test".into(), false).await.is_err());
    assert_eq!(host.state.read().members.len(), 1);
    host.close();
}

#[test]
fn launch_verified_windowless_fixture_and_reject_changes() -> anyhow::Result<()> {
    use crate::library::{Build, Installed};
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("fixture.rs");
    let path = dir.path().join("fixture.exe");
    std::fs::write(
        &src,
        r#"#![windows_subsystem="windows"]
fn main(){std::fs::write("ran.txt","ok").expect("test directory writable");}"#,
    )?;
    use std::os::windows::process::CommandExt;
    let compiler = std::process::Command::new("rustc")
        .creation_flags(0x08000000)
        .arg(src)
        .arg("-o")
        .arg(&path)
        .output()?;
    assert!(
        compiler.status.success(),
        "{}",
        String::from_utf8_lossy(&compiler.stderr)
    );
    let game = Installed {
        build: Build::inspect(&path, "fixture".into(), "1.0".into())?,
        path,
        source: "test".into(),
    };
    let stop = tokio_util::sync::CancellationToken::new();
    stop.cancel();
    assert!(game.launch(&stop).is_err());
    assert!(!dir.path().join("ran.txt").exists());
    assert!(game.launch(&Default::default())?.wait()?.success());
    assert_eq!(std::fs::read_to_string(dir.path().join("ran.txt"))?, "ok");
    let mut bytes = std::fs::read(&game.path)?;
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&game.path, bytes)?;
    assert!(game.verified_file(&game.path).is_err());
    Ok(())
}
