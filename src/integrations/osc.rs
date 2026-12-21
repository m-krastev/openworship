//! OSC triggers (cargo feature `osc`): UDP messages from Companion, TouchOSC, a lighting desk or
//! a sound desk do one of the [`Action`]s.
//!
//! Addresses: `/openworship/<action>` with the action's name as in the control API
//! (`/openworship/next-slide`, `/openworship/blank`...); actions that need a number or text take
//! it as the first argument (`/openworship/item 3`, `/openworship/section "C"`) or as the last
//! part of the address (`/openworship/item/3`). Settings can add fixed addresses for devices
//! that can't choose theirs (`/1/push1` → next-slide).
//!
//! Buttons on TouchOSC and the like send 1 when pressed and 0 when let go: a message whose first
//! argument is the number 0 does nothing (for actions without an argument).
//!
//! OSC has no password, so only programs on this computer are listened to, plus the computers
//! listed in Settings by IP address; with none listed the socket is bound to 127.0.0.1 only.
//! The parser handles OSC 1.0 messages and bundles (int, float, string, blob, and the 1.1
//! types without data); it is plain code and always built, so it is tested without the feature.

#![cfg_attr(not(feature = "osc"), allow(dead_code))]

use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use super::{Action, OscConfig, OscMapping, Status};
use crate::state::AppState;

pub const PREFIX: &str = "/openworship/";

#[derive(Debug, Clone, PartialEq)]
pub enum OscArg {
    Int(i64),
    Float(f64),
    Str(String),
    Other,
}

impl OscArg {
    fn as_text(&self) -> Option<String> {
        match self {
            OscArg::Int(i) => Some(i.to_string()),
            OscArg::Float(f) => Some(f.to_string()),
            OscArg::Str(s) => Some(s.clone()),
            OscArg::Other => None,
        }
    }
    fn is_zero(&self) -> bool {
        matches!(self, OscArg::Int(0)) || matches!(self, OscArg::Float(f) if *f == 0.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OscMessage {
    pub address: String,
    pub args: Vec<OscArg>,
}

fn read_str(buf: &[u8], pos: &mut usize) -> Option<String> {
    let rest = buf.get(*pos..)?;
    let end = rest.iter().position(|&b| b == 0)?;
    let s = std::str::from_utf8(&rest[..end]).ok()?.to_string();
    *pos += (end + 4) & !3; // the string, its 0 byte, padded to 4
    Some(s)
}

fn read_n<const N: usize>(buf: &[u8], pos: &mut usize) -> Option<[u8; N]> {
    let b: [u8; N] = buf.get(*pos..*pos + N)?.try_into().ok()?;
    *pos += N;
    Some(b)
}

fn parse_message(buf: &[u8]) -> Option<OscMessage> {
    let mut pos = 0;
    let address = read_str(buf, &mut pos)?;
    if !address.starts_with('/') {
        return None;
    }
    let mut args = Vec::new();
    // Some old senders leave out the type tags: then there are no arguments.
    let tags = if pos < buf.len() { read_str(buf, &mut pos)? } else { String::new() };
    for t in tags.strip_prefix(',').unwrap_or("").chars() {
        let arg = match t {
            'i' => OscArg::Int(i32::from_be_bytes(read_n::<4>(buf, &mut pos)?) as i64),
            'f' => OscArg::Float(f32::from_be_bytes(read_n::<4>(buf, &mut pos)?) as f64),
            'h' => OscArg::Int(i64::from_be_bytes(read_n::<8>(buf, &mut pos)?)),
            'd' => OscArg::Float(f64::from_be_bytes(read_n::<8>(buf, &mut pos)?)),
            's' | 'S' => OscArg::Str(read_str(buf, &mut pos)?),
            'b' => {
                let len = i32::from_be_bytes(read_n::<4>(buf, &mut pos)?).max(0) as usize;
                pos += (len + 3) & !3;
                OscArg::Other
            }
            'c' | 'r' | 'm' => {
                read_n::<4>(buf, &mut pos)?;
                OscArg::Other
            }
            't' => {
                read_n::<8>(buf, &mut pos)?;
                OscArg::Other
            }
            'T' => OscArg::Int(1),
            'F' => OscArg::Int(0),
            'N' | 'I' | '[' | ']' => OscArg::Other,
            _ => break, // unknown type: its size is unknown, stop here
        };
        args.push(arg);
    }
    Some(OscMessage { address, args })
}

/// The messages in a packet (a message, or a bundle of them, nested up to a few levels).
pub fn parse_packet(buf: &[u8]) -> Vec<OscMessage> {
    let mut out = Vec::new();
    collect(buf, &mut out, 0);
    out
}

fn collect(buf: &[u8], out: &mut Vec<OscMessage>, depth: u8) {
    if let Some(rest) = buf.strip_prefix(b"#bundle\0") {
        if depth > 4 || rest.len() < 8 {
            return;
        }
        let mut pos = 8; // time tag: messages are done when they arrive
        while let Some(len) = read_n::<4>(rest, &mut pos).map(|b| i32::from_be_bytes(b).max(0) as usize) {
            let Some(elem) = rest.get(pos..pos + len) else { return };
            collect(elem, out, depth + 1);
            pos += len;
        }
    } else if let Some(m) = parse_message(buf) {
        out.push(m);
    }
}

/// The action a message triggers, if any.
pub fn action_for(msg: &OscMessage, mappings: &[OscMapping]) -> Option<Action> {
    let first = msg.args.first();
    let pressed = !first.is_some_and(OscArg::is_zero);
    if let Some(m) = mappings.iter().find(|m| m.address == msg.address) {
        return pressed.then(|| m.action.clone());
    }
    let path = msg.address.strip_prefix(PREFIX)?.trim_end_matches('/');
    let (name, path_arg) = match path.split_once('/') {
        Some((n, a)) => (n, Some(urlencoding::decode(a).map(|a| a.into_owned()).unwrap_or_else(|_| a.to_string()))),
        None => (path, None),
    };
    let arg = path_arg.or_else(|| first.and_then(OscArg::as_text));
    let action = Action::from_name(name, arg.as_deref())?;
    let takes_arg = matches!(action, Action::Item { .. } | Action::Slide { .. } | Action::Section { .. } | Action::Alert { .. });
    (takes_arg || pressed).then_some(action)
}

/// May this sender control OpenWorship?
pub fn sender_allowed(ip: IpAddr, allow_from: &[String]) -> bool {
    let ip = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6)),
        v4 => v4,
    };
    crate::auth::is_local(ip) || allow_from.iter().any(|a| a.trim().parse::<IpAddr>().is_ok_and(|a| a == ip))
}

#[cfg(feature = "osc")]
pub fn start(state: Arc<AppState>, cfg: OscConfig, status: Arc<Mutex<Status>>) -> Option<tokio::task::JoinHandle<()>> {
    Some(tokio::spawn(async move {
        let bind = if cfg.allow_from.is_empty() { "127.0.0.1" } else { "0.0.0.0" };
        let socket = match tokio::net::UdpSocket::bind((bind, cfg.port)).await {
            Ok(s) => s,
            Err(e) => {
                let e = format!("Cannot listen for OSC on UDP port {}: {e}", cfg.port);
                tracing::warn!("{e}");
                status.lock().unwrap().osc_error = Some(e);
                return;
            }
        };
        tracing::info!("OSC: listening on {bind}:{}", cfg.port);
        status.lock().unwrap().osc_listening = Some(cfg.port);
        let mut buf = vec![0u8; 8192];
        loop {
            let Ok((n, from)) = socket.recv_from(&mut buf).await else { continue };
            if !sender_allowed(from.ip(), &cfg.allow_from) {
                tracing::debug!("OSC: ignored a message from {}", from.ip());
                continue;
            }
            for msg in parse_packet(&buf[..n]) {
                if let Some(action) = action_for(&msg, &cfg.mappings) {
                    super::perform(&state, &action);
                }
            }
        }
    }))
}

#[cfg(not(feature = "osc"))]
pub fn start(_state: Arc<AppState>, _cfg: OscConfig, status: Arc<Mutex<Status>>) -> Option<tokio::task::JoinHandle<()>> {
    status.lock().unwrap().osc_error = Some("This OpenWorship was built without OSC (cargo feature \"osc\")".into());
    None
}

#[cfg(test)]
pub(crate) mod encode {
    //! OSC encoding, for the tests.
    pub fn string(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    pub enum A<'a> {
        I(i32),
        F(f32),
        S(&'a str),
    }
    pub fn message(address: &str, args: &[A]) -> Vec<u8> {
        let mut out = Vec::new();
        string(&mut out, address);
        let tags: String = std::iter::once(',')
            .chain(args.iter().map(|a| match a {
                A::I(_) => 'i',
                A::F(_) => 'f',
                A::S(_) => 's',
            }))
            .collect();
        string(&mut out, &tags);
        for a in args {
            match a {
                A::I(i) => out.extend_from_slice(&i.to_be_bytes()),
                A::F(f) => out.extend_from_slice(&f.to_be_bytes()),
                A::S(s) => string(&mut out, s),
            }
        }
        out
    }
    pub fn bundle(elems: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"#bundle\0".to_vec();
        out.extend_from_slice(&1u64.to_be_bytes());
        for e in elems {
            out.extend_from_slice(&(e.len() as i32).to_be_bytes());
            out.extend_from_slice(e);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::encode::{A, bundle, message};
    use super::*;

    fn one(buf: &[u8]) -> Option<Action> {
        let msgs = parse_packet(buf);
        assert_eq!(msgs.len(), 1, "{msgs:?}");
        action_for(&msgs[0], &[])
    }

    #[test]
    fn parses_messages_and_bundles() {
        let m = parse_packet(&message("/a/b", &[A::I(-3), A::F(1.5), A::S("Йоан")]));
        assert_eq!(m, vec![OscMessage {
            address: "/a/b".into(),
            args: vec![OscArg::Int(-3), OscArg::Float(1.5), OscArg::Str("Йоан".into())]
        }]);
        let b = bundle(&[message("/x", &[]), bundle(&[message("/y", &[A::I(1)])])]);
        let m = parse_packet(&b);
        assert_eq!(m.iter().map(|m| m.address.as_str()).collect::<Vec<_>>(), ["/x", "/y"]);
        // Garbage is ignored, not a panic.
        assert!(parse_packet(b"").is_empty());
        assert!(parse_packet(b"#bundle\0").is_empty());
        assert!(parse_packet(b"no-slash\0\0\0\0").is_empty());
        assert!(parse_packet(&[b'/', b'a', 0, 0, b',', b'i', 0, 0, 1]).iter().all(|m| m.args.is_empty()));
        let mut truncated = bundle(&[message("/x", &[])]);
        truncated.truncate(truncated.len() - 2);
        assert!(parse_packet(&truncated).is_empty());
    }

    #[test]
    fn addresses_to_actions() {
        assert_eq!(one(&message("/openworship/next-slide", &[])), Some(Action::NextSlide));
        assert_eq!(one(&message("/openworship/next", &[A::F(1.0)])), Some(Action::NextSlide));
        assert_eq!(one(&message("/openworship/next", &[A::F(0.0)])), None, "button let go");
        assert_eq!(one(&message("/openworship/item", &[A::I(3)])), Some(Action::Item { n: 3 }));
        assert_eq!(one(&message("/openworship/item", &[A::F(3.0)])), Some(Action::Item { n: 3 }));
        assert_eq!(one(&message("/openworship/item/4", &[A::I(1)])), Some(Action::Item { n: 4 }));
        assert_eq!(one(&message("/openworship/item", &[])), None, "no number");
        assert_eq!(one(&message("/openworship/section", &[A::S("C")])), Some(Action::Section { tag: "C".into() }));
        assert_eq!(one(&message("/openworship/section/V2", &[])), Some(Action::Section { tag: "V2".into() }));
        assert_eq!(
            one(&message("/openworship/alert", &[A::S("Паркинг")])),
            Some(Action::Alert { text: "Паркинг".into() })
        );
        assert_eq!(one(&message("/openworship/explode", &[])), None);
        assert_eq!(one(&message("/other/next", &[])), None);
        let maps = vec![OscMapping { address: "/1/push1".into(), action: Action::ToggleBlank }];
        let m = &parse_packet(&message("/1/push1", &[A::F(1.0)]))[0];
        assert_eq!(action_for(m, &maps), Some(Action::ToggleBlank));
        let m = &parse_packet(&message("/1/push1", &[A::F(0.0)]))[0];
        assert_eq!(action_for(m, &maps), None);
    }

    #[test]
    fn only_this_computer_and_listed_senders() {
        let allow = vec!["192.168.88.20".to_string()];
        assert!(sender_allowed("127.0.0.1".parse().unwrap(), &[]));
        assert!(sender_allowed("::1".parse().unwrap(), &[]));
        assert!(!sender_allowed("192.168.88.20".parse().unwrap(), &[]));
        assert!(sender_allowed("192.168.88.20".parse().unwrap(), &allow));
        assert!(sender_allowed("::ffff:192.168.88.20".parse().unwrap(), &allow));
        assert!(!sender_allowed("192.168.88.21".parse().unwrap(), &allow));
    }
}

#[cfg(all(test, feature = "osc"))]
mod udp_tests {
    use super::encode::{A, message};
    use super::*;
    use crate::model::ServiceItemKind;

    #[tokio::test]
    async fn osc_messages_drive_the_live_screen() {
        let e = crate::integrations::api_tests::env();
        e.state.service_add(crate::integrations::api_tests::item(ServiceItemKind::Song, "a", &["V1", "C1"]));
        e.state.service_add(crate::integrations::api_tests::item(ServiceItemKind::Song, "b", &["V1"]));
        let port = {
            let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
            s.local_addr().unwrap().port()
        };
        let cfg = OscConfig {
            enabled: true,
            port,
            allow_from: Vec::new(),
            mappings: vec![OscMapping { address: "/1/push1".into(), action: Action::ToggleBlank }],
        };
        let status = Arc::new(Mutex::new(Status::default()));
        let task = start(Arc::clone(&e.state), cfg, Arc::clone(&status)).unwrap();
        for _ in 0..50 {
            if status.lock().unwrap().osc_listening.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(status.lock().unwrap().osc_listening, Some(port));
        let sock = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let send = async |buf: Vec<u8>| {
            sock.send_to(&buf, ("127.0.0.1", port)).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        };
        send(message("/openworship/item", &[A::I(2)])).await;
        assert_eq!(e.state.snapshot().layers.slide.item.map(|i| i.id).as_deref(), Some("b"));
        send(message("/openworship/prev-item", &[A::F(1.0)])).await;
        send(message("/openworship/next-slide", &[A::F(1.0)])).await;
        send(message("/openworship/next-slide", &[A::F(0.0)])).await; // released: nothing
        let snap = e.state.snapshot();
        assert_eq!((snap.layers.slide.item.unwrap().id.as_str(), snap.layers.slide.slide_index), ("a", 1));
        send(message("/1/push1", &[A::F(1.0)])).await;
        assert_eq!(e.state.snapshot().layers.mask, crate::model::MaskMode::Black);
        task.abort();
    }
}
