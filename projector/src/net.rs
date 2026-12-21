//! The server's state over its WebSocket (`/ws?role=display`, so the server counts this
//! window as an open projector and sends it no team notes), reconnecting whenever it drops.

use crate::scene::Scene;
use std::time::Duration;

pub enum NetEvent {
    Scene(Box<Scene>),
    Connected,
    Disconnected,
}

/// Read snapshots forever, calling `on` with each one that changes what is shown. Never returns.
pub fn run(port: u16, mut on: impl FnMut(NetEvent)) {
    let url = format!("ws://127.0.0.1:{port}/ws?role=display");
    let mut last: Option<Scene> = None;
    let mut delay = Duration::from_millis(400);
    loop {
        match tungstenite::connect(url.as_str()) {
            Ok((mut socket, _)) => {
                delay = Duration::from_millis(400);
                on(NetEvent::Connected);
                loop {
                    match socket.read() {
                        Ok(tungstenite::Message::Text(text)) => match Scene::from_json(text.as_str()) {
                            Ok(scene) => {
                                if last.as_ref() != Some(&scene) {
                                    last = Some(scene.clone());
                                    on(NetEvent::Scene(Box::new(scene)));
                                }
                            }
                            Err(e) => eprintln!("openworship-projector: unreadable state: {e}"),
                        },
                        Ok(tungstenite::Message::Close(_)) | Err(_) => break,
                        Ok(_) => {}
                    }
                }
                on(NetEvent::Disconnected);
            }
            Err(_) => {
                // The server isn't up yet (or was restarted): keep the last picture and retry,
                // quickly at first, then every two seconds.
                delay = (delay * 2).min(Duration::from_secs(2));
            }
        }
        std::thread::sleep(delay);
    }
}
