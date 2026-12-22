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
async fn native_stage_seats_eight_routes_poses_and_isolates_builds() -> anyhow::Result<()> {
    use crate::spatial::Link;
    use serde_json::{Value, json};
    let (host, ticket) = start().await;
    let hash = "b".repeat(64);
    let mut clients = vec![];
    for i in 0..9u32 {
        let room = if i == 0 {
            host.clone()
        } else {
            Room::join(&ticket, format!("P{i}"), false).await?
        };
        let socket = UdpSocket::bind("127.0.0.1:0").await?;
        let link = Link::open(room.clone(), hash.clone()).await?;
        socket.connect(("127.0.0.1", link.port)).await?;
        clients.push((room, socket, link));
    }
    let packet = |token: uuid::Uuid, seq: u32, x: u32| {
        json!({
            "token":token,"input":{"pose":{"x":x,"y":0,"z":1,"yaw":90},"pulse":42,"seq":seq}
        })
        .to_string()
    };
    let mut buf = [0; 4096];
    clients[0]
        .1
        .send(packet(uuid::Uuid::nil(), 0, 3).as_bytes())
        .await?;
    assert!(
        timeout(Duration::from_millis(60), clients[0].1.recv(&mut buf))
            .await
            .is_err()
    );
    for (room, _, _) in clients.iter().take(8) {
        room.send(Command::Voice(Some("空间语音".into())))?;
    }
    let mut responses = vec![Value::Null; 9];
    for seq in 1..=14 {
        let n = if seq <= 4 { 8 } else { 9 };
        for (i, (room, socket, link)) in clients.iter().take(n).enumerate() {
            socket
                .send(packet(link.token, seq, room.id + 1).as_bytes())
                .await?;
            let size = timeout(Duration::from_secs(2), socket.recv(&mut buf)).await??;
            responses[i] = serde_json::from_slice(&buf[..size])?;
        }
        sleep(Duration::from_millis(65)).await;
    }
    for (i, (room, _, _)) in clients.iter().take(8).enumerate() {
        let msg = &responses[i];
        assert_eq!(msg["id"], room.id);
        assert_eq!(msg["voice"], true);
        let people = msg["players"].as_array().unwrap();
        assert_eq!(people.len(), 8);
        assert!(people.iter().all(|p| p[5] == 42));
        let pose = *room.audio.pose.read();
        assert_eq!(pose.x, (room.id + 1) as f32);
        assert_eq!(pose.yaw, 90.);
    }
    assert_eq!(responses[8]["players"], json!([]));
    assert_eq!(clients[8].0.audio.pose.read().x, 0.);
    // Inject a nonzero mono frame from player 1. Each listener's game controls
    // their orientation, so turning around must swap the dominant ear.
    let speaker = &clients[1].0;
    let pos = *speaker.audio.pose.read();
    let mut pcm = [0u8; crate::voice::FRAME];
    for (chunk, value) in pcm[..12]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip([pos.x, pos.y, pos.z])
    {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    pcm[12..]
        .as_chunks_mut::<2>()
        .0
        .fill(16384i16.to_le_bytes());
    for yaw in [0, 180] {
        for (room, socket, link) in clients.iter().take(8) {
            room.audio.clear();
            let message = json!({"token":link.token,"input":{"pose":{"x":room.id + 1,"y":0,"z":1,"yaw":yaw}}});
            socket.send(message.to_string().as_bytes()).await?;
            timeout(Duration::from_secs(2), socket.recv(&mut buf)).await??;
        }
        speaker.route_voice(speaker.id, &pcm);
        for (room, _, _) in clients
            .iter()
            .take(8)
            .filter(|(r, _, _)| r.id != speaker.id)
        {
            until(|| room.audio.has_audio(speaker.id)).await;
            let [left, right] = room.audio.first_stereo_sample(speaker.id).unwrap();
            assert!(left.max(right) > 0.1);
            assert_eq!(left > right, (room.id > speaker.id) ^ (yaw == 180));
        }
        assert!(!clients[8].0.audio.has_audio(speaker.id));
        sleep(Duration::from_millis(65)).await;
    }
    let (ninth, _, old) = clients.pop().unwrap();
    drop(old);
    let other = Link::open(ninth.clone(), "c".repeat(64)).await?;
    let socket = UdpSocket::bind("127.0.0.1:0").await?;
    socket.connect(("127.0.0.1", other.port)).await?;
    let mut received = false;
    for seq in 1..=10 {
        sleep(Duration::from_millis(70)).await;
        socket.send(packet(other.token, seq, 23).as_bytes()).await?;
        let size = timeout(Duration::from_secs(1), socket.recv(&mut buf)).await??;
        let frame: Value = serde_json::from_slice(&buf[..size])?;
        if let Some(players) = frame["players"].as_array() {
            assert_eq!(players.len(), 1);
            received = true;
            break;
        }
    }
    assert!(received);
    drop(other);
    until(|| ninth.audio.pose.read().x == 0.).await;
    ninth.close();
    for (room, _, _) in clients {
        room.close();
    }
    Ok(())
}

#[tokio::test]
#[ignore = "build Echo Bay with tools/package.ps1 first, requires Windows WebView2"]
async fn echo_two_hidden_windows_share_a_real_room() -> anyhow::Result<()> {
    use crate::spatial::Link;
    let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release/echo-bay.exe");
    let build = library::Build::inspect(&exe, "Echo Bay".into(), "1".into())?;
    let (host, ticket) = start().await;
    let other = Room::join(&ticket, "pilot".into(), false).await?;
    let mut links = Vec::new();
    let mut probes = Vec::new();
    let channel = host.state.read().server.voice[0].clone();
    for player in [&host, &other] {
        player.send(Command::Voice(Some(channel.clone())))?;
        let link = Link::open(player.clone(), build.hash.clone()).await?;
        probes.push(
            tokio::process::Command::new(&exe)
                .arg("--probe")
                .creation_flags(0x08000000)
                .env("GAMES_HUB_PORT", link.port.to_string())
                .env("GAMES_HUB_TOKEN", link.token.to_string())
                .kill_on_drop(true)
                .spawn()?,
        );
        links.push(link);
    }
    for mut probe in probes {
        assert!(
            timeout(Duration::from_secs(20), probe.wait())
                .await??
                .success()
        );
    }
    for player in [&host, &other] {
        assert!(player.audio.pose.read().z.abs() > 1.);
    }
    drop(links);
    until(|| host.audio.pose.read().z == 0. && other.audio.pose.read().z == 0.).await;
    other.close();
    host.close();
    Ok(())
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
    // The last choice must win even if a host snapshot is in flight.
    b.send(Command::Voice(None)).unwrap();
    b.send(Command::Voice(Some(first))).unwrap();
    b.send(Command::Voice(None)).unwrap();
    assert!(b.local_voice(&b.state.read()).is_none());
    b.audio.clear();
    a.route_voice(a.id, &frame);
    until(|| {
        host.state.read().members[&b.id].voice.is_none()
            && b.state.read().members[&b.id].voice.is_none()
    })
    .await;
    assert!(!b.audio.has_audio(a.id));
    host.send(Command::Voice(None)).unwrap();
    until(|| a.state.read().members[&host.id].voice.is_none()).await;
    assert_eq!(host.state.read().members.len(), 3);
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

#[tokio::test]
async fn launch_verified_windowless_fixture_and_reject_changes() -> anyhow::Result<()> {
    use crate::library::{Build, Installed};
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("fixture.rs");
    let path = dir.path().join("fixture.exe");
    std::fs::write(
        &src,
        r#"#![windows_subsystem="windows"]
fn main(){assert!(std::env::var("GAMES_HUB_PORT").unwrap().parse::<u16>().is_ok());
assert_eq!(std::env::var("GAMES_HUB_TOKEN").unwrap().len(),36);
std::fs::write("ran.txt","ok").expect("test directory writable");}"#,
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
    let link = crate::spatial::Link::open(
        Room::local(Server::new("test".into()), "host".into()),
        game.build.hash.clone(),
    )
    .await?;
    assert!(game.launch(&stop, &link).is_err());
    assert!(!dir.path().join("ran.txt").exists());
    assert!(game.launch(&Default::default(), &link)?.wait()?.success());
    assert_eq!(std::fs::read_to_string(dir.path().join("ran.txt"))?, "ok");
    let mut bytes = std::fs::read(&game.path)?;
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&game.path, bytes)?;
    assert!(game.verified_file(&game.path).is_err());
    Ok(())
}
