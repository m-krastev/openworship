//! OBS WebSocket v5 (built into OBS 28 and later): switch OBS's program scene when a different
//! kind of thing goes live: a song, a Bible passage, a custom slide, a video, pictures, a
//! presentation, or a blank screen. This adds to the OBS text files and browser source
//! (src/obs_text.rs, /obs), which put the words into OBS; this decides which scene is on air.
//!
//! The scene changes only when the kind changes, so a scene the operator picked by hand in OBS
//! stays until the next song / passage / blank. The connection is opened when the first switch
//! is needed and kept while OBS keeps it; when OBS isn't running, nothing retries in the
//! background: the next switch tries again.
//!
//! Protocol (obs-websocket docs/generated/protocol.md): the server says Hello (op 0, with
//! `authentication.challenge` and `.salt` when a password is set), the client Identifies (op 1,
//! `authentication` = base64(sha256(base64(sha256(password + salt)) + challenge))), the server
//! answers Identified (op 2); then Requests (op 6) get RequestResponses (op 7). A wrong password
//! closes the socket with code 4009.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio_tungstenite::tungstenite::Message;

use super::{ObsConfig, ObsScenes, Status};
use crate::model::{AppSnapshot, MaskMode, ServiceItemKind};
use crate::state::AppState;

const TIMEOUT: Duration = Duration::from_secs(4);

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// The `authentication` string of an Identify message.
pub fn auth_string(password: &str, salt: &str, challenge: &str) -> String {
    let secret = B64.encode(Sha256::digest(format!("{password}{salt}")));
    B64.encode(Sha256::digest(format!("{secret}{challenge}")))
}

pub struct ObsClient {
    ws: Ws,
    next_id: u64,
    /// OBS's version, from Hello.
    pub obs_version: String,
}

fn url(host: &str, port: u16) -> String {
    let host = host.trim();
    if host.contains(':') && !host.starts_with('[') { format!("ws://[{host}]:{port}") } else { format!("ws://{host}:{port}") }
}

async fn next_json(ws: &mut Ws) -> Result<Value, String> {
    loop {
        let msg = tokio::time::timeout(TIMEOUT, ws.next())
            .await
            .map_err(|_| "OBS did not answer".to_string())?
            .ok_or("OBS closed the connection")?
            .map_err(|e| e.to_string())?;
        match msg {
            Message::Text(t) => return serde_json::from_str(t.as_str()).map_err(|e| e.to_string()),
            Message::Binary(b) => return serde_json::from_slice(&b).map_err(|e| e.to_string()),
            Message::Close(frame) => {
                return Err(match frame {
                    Some(f) if u16::from(f.code) == 4009 => "OBS refused the password".into(),
                    Some(f) => format!("OBS closed the connection ({} {})", u16::from(f.code), f.reason),
                    None => "OBS closed the connection".into(),
                });
            }
            _ => {}
        }
    }
}

impl ObsClient {
    pub async fn connect(host: &str, port: u16, password: &str) -> Result<Self, String> {
        let (mut ws, _) = tokio::time::timeout(TIMEOUT, tokio_tungstenite::connect_async(url(host, port)))
            .await
            .map_err(|_| format!("No answer from OBS at {host}:{port}"))?
            .map_err(|e| format!("Cannot reach OBS at {host}:{port}: {e}"))?;
        let hello = next_json(&mut ws).await?;
        if hello["op"] != 0 {
            return Err("This is not an OBS WebSocket (version 5) server".into());
        }
        let d = &hello["d"];
        let mut identify = json!({ "rpcVersion": 1, "eventSubscriptions": 0 });
        if let Some(auth) = d.get("authentication").filter(|a| a.is_object()) {
            if password.is_empty() {
                return Err("OBS asks for a password (Tools → WebSocket Server Settings)".into());
            }
            let challenge = auth["challenge"].as_str().unwrap_or("");
            let salt = auth["salt"].as_str().unwrap_or("");
            identify["authentication"] = auth_string(password, salt, challenge).into();
        }
        ws.send(Message::text(json!({ "op": 1, "d": identify }).to_string())).await.map_err(|e| e.to_string())?;
        let identified = next_json(&mut ws).await?;
        if identified["op"] != 2 {
            return Err("OBS did not accept the connection".into());
        }
        Ok(Self { ws, next_id: 0, obs_version: d["obsWebSocketVersion"].as_str().unwrap_or("").to_string() })
    }

    /// Sends a request and waits for its answer: `Ok(Ok(data))`, `Ok(Err(why))` when OBS
    /// answered and refused (no such scene), `Err` when the connection failed.
    async fn send_request(&mut self, request_type: &str, data: Value) -> Result<Result<Value, String>, String> {
        self.next_id += 1;
        let id = format!("ow-{}", self.next_id);
        let mut d = json!({ "requestType": request_type, "requestId": id });
        if !data.is_null() {
            d["requestData"] = data;
        }
        self.ws.send(Message::text(json!({ "op": 6, "d": d }).to_string())).await.map_err(|e| e.to_string())?;
        loop {
            let msg = next_json(&mut self.ws).await?;
            if msg["op"] != 7 || msg["d"]["requestId"] != id.as_str() {
                continue; // an event or another answer
            }
            let status = &msg["d"]["requestStatus"];
            if status["result"] == true {
                return Ok(Ok(msg["d"].get("responseData").cloned().unwrap_or(Value::Null)));
            }
            return Ok(Err(status["comment"].as_str().map(str::to_string).unwrap_or_else(|| format!("OBS error {}", status["code"]))));
        }
    }

    /// A request's answer, or why there is none.
    pub async fn request(&mut self, request_type: &str, data: Value) -> Result<Value, String> {
        self.send_request(request_type, data).await?
    }

    pub async fn set_scene(&mut self, scene: &str) -> Result<Result<(), String>, String> {
        Ok(self.send_request("SetCurrentProgramScene", json!({ "sceneName": scene })).await?.map(|_| ()))
    }

    /// The scene names, in OBS's order (top of the list first), and the current program scene.
    pub async fn scenes(&mut self) -> Result<(Vec<String>, String), String> {
        let r = self.request("GetSceneList", Value::Null).await?;
        // OBS lists scenes bottom-first (sceneIndex 0 = the bottom of the Scenes dock).
        let mut names: Vec<String> = r["scenes"]
            .as_array()
            .map(|a| a.iter().filter_map(|s| s["sceneName"].as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        names.reverse();
        Ok((names, r["currentProgramScene"].as_str().unwrap_or("").to_string()))
    }

    /// Waits for the next message from OBS (events we didn't ask for, or the socket closing).
    /// `false`: the connection is gone.
    async fn alive(&mut self) -> bool {
        matches!(self.ws.next().await, Some(Ok(m)) if !m.is_close())
    }
}

/// What kind of thing is live, as far as scenes go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveKind {
    Song,
    Bible,
    Custom,
    Video,
    Image,
    Presentation,
    Web,
    Blank,
}

pub fn live_kind(snap: &AppSnapshot) -> LiveKind {
    if matches!(snap.layers.mask, MaskMode::Black | MaskMode::Theme | MaskMode::Desktop) {
        return LiveKind::Blank;
    }
    match snap.layers.slide.item.as_ref().map(|i| i.kind) {
        None => LiveKind::Blank,
        Some(ServiceItemKind::Song) => LiveKind::Song,
        Some(ServiceItemKind::Bible) => LiveKind::Bible,
        Some(ServiceItemKind::Custom) => LiveKind::Custom,
        Some(ServiceItemKind::Media) => LiveKind::Video,
        Some(ServiceItemKind::Image) => LiveKind::Image,
        Some(ServiceItemKind::Presentation) => LiveKind::Presentation,
        Some(ServiceItemKind::Web) => LiveKind::Web,
    }
}

pub fn scene_for<'a>(scenes: &'a ObsScenes, kind: LiveKind) -> Option<&'a str> {
    let s = match kind {
        LiveKind::Song => &scenes.song,
        LiveKind::Bible => &scenes.bible,
        LiveKind::Custom => &scenes.custom,
        LiveKind::Video => &scenes.video,
        LiveKind::Image => &scenes.image,
        LiveKind::Presentation => &scenes.presentation,
        LiveKind::Web => &scenes.web,
        LiveKind::Blank => &scenes.blank,
    };
    Some(s.trim()).filter(|s| !s.is_empty())
}

enum Event {
    Snapshot(AppSnapshot),
    ObsGone,
    Quit,
}

/// Runs while scene switching is on (aborted when it is switched off).
pub async fn run_scene_switcher(state: Arc<AppState>, cfg: ObsConfig, status: Arc<Mutex<Status>>) {
    let mut rx = state.subscribe();
    // What is live when switching is turned on (or OpenWorship starts) doesn't switch: only
    // changes do.
    let mut last_kind = live_kind(&state.snapshot());
    let mut client: Option<ObsClient> = None;
    loop {
        let event = {
            let obs = async {
                match client.as_mut() {
                    Some(c) => {
                        while c.alive().await {}
                        Event::ObsGone
                    }
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                r = rx.recv() => match r {
                    Ok(s) => Event::Snapshot(s),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => Event::Snapshot(state.snapshot()),
                    Err(_) => Event::Quit,
                },
                e = obs => e,
            }
        };
        let snap = match event {
            Event::Quit => break,
            Event::ObsGone => {
                client = None;
                status.lock().unwrap().obs_connected = false;
                continue;
            }
            Event::Snapshot(s) => s,
        };
        let kind = live_kind(&snap);
        if kind == last_kind {
            continue;
        }
        last_kind = kind;
        let Some(scene) = scene_for(&cfg.scenes, kind) else { continue };
        let result = switch(&mut client, &cfg, scene).await;
        let mut st = status.lock().unwrap();
        st.obs_connected = client.is_some();
        match result {
            Ok(()) => {
                st.obs_scene = Some(scene.to_string());
                st.obs_error = None;
            }
            Err(e) => {
                tracing::warn!("OBS: {e}");
                st.obs_error = Some(e);
            }
        }
    }
}

/// Switches, connecting first if needed; a connection that has gone stale is opened again once.
async fn switch(client: &mut Option<ObsClient>, cfg: &ObsConfig, scene: &str) -> Result<(), String> {
    let mut tries = 0;
    loop {
        tries += 1;
        if client.is_none() {
            *client = Some(ObsClient::connect(&cfg.host, cfg.port, &cfg.password).await?);
        }
        match client.as_mut().unwrap().set_scene(scene).await {
            // OBS answered (done, or refused: no such scene): the connection is fine.
            Ok(answer) => return answer,
            Err(e) => {
                *client = None;
                if tries == 2 {
                    return Err(e);
                }
            }
        }
    }
}

/// For "Test" in Settings: connect, and list the scenes.
pub async fn test_connection(cfg: &ObsConfig) -> Result<Value, String> {
    let mut c = ObsClient::connect(&cfg.host, cfg.port, &cfg.password).await?;
    let (scenes, current) = c.scenes().await?;
    let _ = c.ws.close(None).await;
    Ok(json!({ "ok": true, "obs_websocket_version": c.obs_version, "scenes": scenes, "current_scene": current }))
}

#[cfg(test)]
pub(crate) mod mock {
    //! A tiny OBS WebSocket v5 server for the tests: Hello (with a password challenge),
    //! Identify check, GetSceneList, SetCurrentProgramScene.
    use super::*;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;

    pub struct MockObs {
        pub port: u16,
        /// The scenes OpenWorship switched to, in order.
        pub switched: mpsc::UnboundedReceiver<String>,
    }

    pub async fn start(password: &'static str, scenes: &'static [&'static str]) -> MockObs {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, switched) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let tx = tx.clone();
                tokio::spawn(async move {
                    let Ok(mut ws) = tokio_tungstenite::accept_async(tcp).await else { return };
                    let (challenge, salt) = ("Y2hhbGxlbmdl", "c2FsdA==");
                    let mut hello = json!({ "op": 0, "d": { "obsWebSocketVersion": "5.5.0", "rpcVersion": 1 } });
                    if !password.is_empty() {
                        hello["d"]["authentication"] = json!({ "challenge": challenge, "salt": salt });
                    }
                    ws.send(Message::text(hello.to_string())).await.unwrap();
                    let mut identified = false;
                    while let Some(Ok(msg)) = ws.next().await {
                        let Message::Text(t) = msg else { continue };
                        let v: Value = serde_json::from_str(t.as_str()).unwrap();
                        let d = &v["d"];
                        match v["op"].as_u64() {
                            Some(1) => {
                                let want = auth_string(password, salt, challenge);
                                if !password.is_empty() && d["authentication"] != want.as_str() {
                                    let close = tokio_tungstenite::tungstenite::protocol::CloseFrame {
                                        code: 4009.into(),
                                        reason: "Authentication failed.".into(),
                                    };
                                    let _ = ws.send(Message::Close(Some(close))).await;
                                    return;
                                }
                                identified = true;
                                ws.send(Message::text(json!({ "op": 2, "d": { "negotiatedRpcVersion": 1 } }).to_string()))
                                    .await
                                    .unwrap();
                            }
                            Some(6) if identified => {
                                let id = d["requestId"].clone();
                                let rt = d["requestType"].as_str().unwrap_or("");
                                let (ok, data, comment) = match rt {
                                    "GetSceneList" => {
                                        // Bottom-first, as OBS sends them.
                                        let list: Vec<Value> = scenes
                                            .iter()
                                            .rev()
                                            .enumerate()
                                            .map(|(i, n)| json!({ "sceneName": n, "sceneIndex": i }))
                                            .collect();
                                        (true, json!({ "scenes": list, "currentProgramScene": scenes[0] }), "")
                                    }
                                    "SetCurrentProgramScene" => {
                                        let name = d["requestData"]["sceneName"].as_str().unwrap_or("").to_string();
                                        if scenes.contains(&name.as_str()) {
                                            tx.send(name).unwrap();
                                            (true, Value::Null, "")
                                        } else {
                                            (false, Value::Null, "No source was found by the name of `sceneName`.")
                                        }
                                    }
                                    _ => (false, Value::Null, "Unknown request"),
                                };
                                let mut resp = json!({ "op": 7, "d": { "requestType": rt, "requestId": id,
                                    "requestStatus": { "result": ok, "code": if ok { 100 } else { 600 } } } });
                                if !comment.is_empty() {
                                    resp["d"]["requestStatus"]["comment"] = comment.into();
                                }
                                if !data.is_null() {
                                    resp["d"]["responseData"] = data;
                                }
                                ws.send(Message::text(resp.to_string())).await.unwrap();
                            }
                            _ => {}
                        }
                    }
                });
            }
        });
        MockObs { port, switched }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ServiceItem, Slide};

    #[test]
    fn auth_string_matches_the_obs_websocket_docs() {
        // The worked example in obs-websocket's protocol.md ("Creating an authentication string"):
        // password "supersecretpassword", salt "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=",
        // challenge "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=".
        assert_eq!(
            auth_string(
                "supersecretpassword",
                "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=",
                "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="
            ),
            "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4="
        );
    }

    #[tokio::test]
    async fn connects_with_a_password_and_lists_scenes() {
        let m = mock::start("pw", &["Worship", "Sermon", "Blank"]).await;
        let mut cfg = ObsConfig { host: "127.0.0.1".into(), port: m.port, password: "pw".into(), ..Default::default() };
        let v = test_connection(&cfg).await.unwrap();
        assert_eq!(v["scenes"], json!(["Worship", "Sermon", "Blank"]));
        assert_eq!(v["obs_websocket_version"], "5.5.0");
        cfg.password = "wrong".into();
        assert_eq!(test_connection(&cfg).await.unwrap_err(), "OBS refused the password");
        cfg.password = String::new();
        assert!(test_connection(&cfg).await.unwrap_err().contains("password"));
    }

    #[tokio::test]
    async fn no_obs_running_is_a_plain_error() {
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let cfg = ObsConfig { port, ..Default::default() };
        assert!(test_connection(&cfg).await.unwrap_err().contains("Cannot reach OBS"));
    }

    fn item(kind: ServiceItemKind, id: &str) -> ServiceItem {
        let slide = Slide {
            id: "s".into(),
            tag: "V1".into(),
            openlp_key: None,
            section_type: crate::model::SectionType::Verse,
            text: "x".into(),
            raw_text: "x".into(),
            footer: None,
            verse_ref: None,
            bible_meta: None,
            second_text: None,
            image: None,
        };
        ServiceItem {
            id: id.into(),
            kind,
            title: id.into(),
            subtitle: None,
            slides: vec![slide.clone(), slide],
            notes: String::new(),
            theme_name: None,
            source_id: None,
            authors: None,
            copyright: None,
            ccli_number: None,
            media_path: None,
            macro_id: None,
            background_audio: Vec::new(),
            auto_play: Default::default(),
            play: Default::default(),
            web: None,
            own_words: false,
        }
    }

    async fn next(m: &mut mock::MockObs) -> Option<String> {
        tokio::time::timeout(Duration::from_millis(1500), m.switched.recv()).await.ok().flatten()
    }

    #[tokio::test]
    async fn switches_scenes_when_the_kind_of_live_item_changes() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts"] {
            std::fs::create_dir_all(data.join(sub)).unwrap();
        }
        let db = Arc::new(crate::db::Database::open(data).unwrap());
        let state = AppState::new(db, crate::mpv::MpvController::new(), 0);
        let mut m = mock::start("pw", &["Songs", "Scripture", "Wide"]).await;
        let cfg = ObsConfig {
            enabled: true,
            host: "127.0.0.1".into(),
            port: m.port,
            password: "pw".into(),
            scenes: ObsScenes { song: "Songs".into(), bible: "Scripture".into(), blank: "Wide".into(), ..Default::default() },
        };
        let status = Arc::new(Mutex::new(Status::default()));
        let task = tokio::spawn(run_scene_switcher(Arc::clone(&state), cfg, Arc::clone(&status)));
        tokio::task::yield_now().await;

        state.go_live(item(ServiceItemKind::Song, "a"), 0, None);
        assert_eq!(next(&mut m).await.as_deref(), Some("Songs"));
        // The next slide, and another song: no switch.
        state.live_next();
        state.go_live(item(ServiceItemKind::Song, "b"), 0, None);
        state.go_live(item(ServiceItemKind::Bible, "c"), 0, None);
        assert_eq!(next(&mut m).await.as_deref(), Some("Scripture"), "the song changes sent nothing");
        state.set_mask(MaskMode::Black);
        assert_eq!(next(&mut m).await.as_deref(), Some("Wide"));
        state.set_mask(MaskMode::Normal);
        assert_eq!(next(&mut m).await.as_deref(), Some("Scripture"));
        // A kind without a scene leaves OBS alone.
        state.go_live(item(ServiceItemKind::Custom, "d"), 0, None);
        assert_eq!(next(&mut m).await, None);
        {
            let st = status.lock().unwrap();
            assert!(st.obs_connected);
            assert_eq!(st.obs_scene.as_deref(), Some("Scripture"));
            assert_eq!(st.obs_error, None);
        }
        task.abort();
    }

    #[tokio::test]
    async fn a_missing_scene_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts"] {
            std::fs::create_dir_all(data.join(sub)).unwrap();
        }
        let db = Arc::new(crate::db::Database::open(data).unwrap());
        let state = AppState::new(db, crate::mpv::MpvController::new(), 0);
        let m = mock::start("", &["Songs"]).await;
        let cfg = ObsConfig {
            enabled: true,
            port: m.port,
            scenes: ObsScenes { song: "Gone".into(), ..Default::default() },
            ..Default::default()
        };
        let status = Arc::new(Mutex::new(Status::default()));
        let task = tokio::spawn(run_scene_switcher(Arc::clone(&state), cfg, Arc::clone(&status)));
        tokio::task::yield_now().await;
        state.go_live(item(ServiceItemKind::Song, "a"), 0, None);
        for _ in 0..50 {
            if status.lock().unwrap().obs_error.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let st = status.lock().unwrap().clone();
        assert!(st.obs_error.unwrap_or_default().contains("No source"));
        assert!(st.obs_connected, "OBS answered: the connection stays");
        task.abort();
    }
}
