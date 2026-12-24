//! The server's state over its WebSocket (`/ws?role=display`, so the server counts this
//! window as an open projector and sends it no team notes), reconnecting whenever it drops.

use crate::scene::Scene;
use std::time::Duration;

pub enum NetEvent {
    Scene(Box<Scene>),
    Connected,
    Disconnected,
}

/// `{"type":"ping"}` and the like: messages that aren't the state (which has no `type`).
fn is_heartbeat(text: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Kind {
        r#type: Option<String>,
    }
    text.len() < 200 && serde_json::from_str::<Kind>(text).is_ok_and(|k| k.r#type.is_some())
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
                        // The server's keepalive for browsers: read as a state it would be an empty
                        // one, and the screen would go black every 20 seconds.
                        Ok(tungstenite::Message::Text(text)) if is_heartbeat(text.as_str()) => {}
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

#[cfg(test)]
mod tests {
    use super::is_heartbeat;

    #[test]
    fn the_keepalive_is_not_a_state() {
        assert!(is_heartbeat(r#"{"type":"ping"}"#));
        assert!(!is_heartbeat(r#"{"layers":{"mask":"black"}}"#));
        assert!(!is_heartbeat("{}"));
        assert!(!is_heartbeat("not json"));
    }
}
