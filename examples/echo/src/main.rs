#![windows_subsystem = "windows"]
// Native window and loopback transport only. All simulation, sound and rendering live in index.html.
use serde_json::{Value, json};
use std::{
    env,
    net::{Ipv4Addr, UdpSocket},
    time::Duration,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{NewWindowResponse, WebViewBuilder};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let probe = env::args().any(|arg| arg == "--probe");
    let events = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = events.create_proxy();
    let window = WindowBuilder::new()
        .with_visible(!probe)
        .with_focused(!probe)
        .with_focusable(!probe)
        .with_title("回声湾 · Echo Bay")
        .with_inner_size(LogicalSize::new(1120., 740.))
        .with_min_inner_size(LogicalSize::new(740., 550.))
        .build(&events)?;
    let bridge = if let (Some(port), Ok(token)) = (
        env::var("GAMES_HUB_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok()),
        env::var("GAMES_HUB_TOKEN"),
    ) {
        let sock = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        sock.connect((Ipv4Addr::LOCALHOST, port))?;
        let rx = sock.try_clone()?;
        rx.set_read_timeout(Some(Duration::from_secs(2)))?;
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            loop {
                match rx.recv(&mut buf) {
                    Ok(n) => {
                        if let Ok(value) = serde_json::from_slice::<Value>(&buf[..n])
                            && proxy.send_event(value.to_string()).is_err()
                        {
                            break;
                        }
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                        ) =>
                    {
                        continue;
                    }
                    Err(_) => break,
                }
            }
        });
        Some((sock, token))
    } else {
        None
    };
    // CI probes use a non-focusable, hidden window and an isolated synthetic peer.
    if probe {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(14));
            std::process::exit(2);
        });
    }
    // WebView2 reports NavigateToString as a data: navigation; permit only the initial document.
    let first = std::cell::Cell::new(true);
    let web = WebViewBuilder::new()
        .with_visible(!probe)
        .with_focused(!probe)
        .with_devtools(false)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_navigation_handler(move |url| {
            (url == "about:blank" || url.starts_with("data:text/html;")) && first.replace(false)
        })
        .with_initialization_script(if bridge.is_some() {
            "window.echoDesktop=true"
        } else {
            "window.echoDesktop=false"
        })
        .with_ipc_handler(move |req| {
            if probe && req.body() == "echo-probe-ok" {
                std::process::exit(0);
            }
            if let Some((sock, token)) = &bridge
                && req.body().len() < 480
                && let Ok(input) = serde_json::from_str::<Value>(req.body())
            {
                let _ = sock.send(json!({"token":token,"input":input}).to_string().as_bytes());
            }
        })
        .with_html(include_str!("../index.html"))
        .build(&window)?;
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *flow = ControlFlow::Exit,
            Event::UserEvent(frame) => {
                let _ = web.evaluate_script(&format!("window.echoFrame?.({frame})"));
                if probe {
                    let _ = web.evaluate_script("if(document.getElementById('mode').textContent.includes('P2P') && document.getElementById('count').textContent==='2 / 8') window.ipc.postMessage('echo-probe-ok');");
                }
            }
            _ => {}
        }
    })
}
