//! MIDI triggers (cargo feature `midi`, on by default): a Note On, a Control Change or a Program Change from a
//! MIDI pad, keyboard or foot controller does one of the [`Action`]s, as mapped in Settings.
//!
//! The input is opened when MIDI is switched on, through the system's MIDI API (WinMM on
//! Windows, CoreMIDI on macOS, ALSA on Linux, via the `midir` crate); its callback runs on
//! midir's own thread only while the port is open. Nothing polls: a device plugged in later is
//! picked up by switching MIDI off and on again (or saving the settings).
//!
//! The message matching ([`action_for`]) is plain code and always built, so it is tested
//! without the feature.

#![cfg_attr(not(feature = "midi"), allow(dead_code))]

use std::sync::{Arc, Mutex};

use super::{Action, MidiConfig, MidiKind, MidiMapping, Status};
use crate::state::AppState;

/// The action a raw MIDI message triggers, if any. Note On with velocity 0 is a Note Off, and a
/// Control Change below 64 is a released button: neither does anything.
pub fn action_for<'a>(msg: &[u8], mappings: &'a [MidiMapping]) -> Option<&'a Action> {
    let status = *msg.first()?;
    let channel = (status & 0x0f) + 1;
    let (kind, number) = match status & 0xf0 {
        0x90 if msg.get(2).copied().unwrap_or(0) > 0 => (MidiKind::Note, *msg.get(1)?),
        0xb0 if msg.get(2).copied().unwrap_or(0) >= 64 => (MidiKind::Cc, *msg.get(1)?),
        0xc0 => (MidiKind::Program, *msg.get(1)?),
        _ => return None,
    };
    mappings
        .iter()
        .find(|m| m.kind == kind && m.number == number && m.channel.is_none_or(|c| c == channel))
        .map(|m| &m.action)
}

/// An open MIDI input; dropping it closes the port.
pub struct Connection {
    #[cfg(feature = "midi")]
    _conn: midir::MidiInputConnection<()>,
}

/// The MIDI inputs this computer has.
#[cfg(feature = "midi")]
pub fn input_ports() -> Result<Vec<String>, String> {
    let input = midir::MidiInput::new("OpenWorship").map_err(|e| e.to_string())?;
    Ok(input.ports().iter().filter_map(|p| input.port_name(p).ok()).collect())
}

#[cfg(not(feature = "midi"))]
pub fn input_ports() -> Result<Vec<String>, String> {
    Err("This OpenWorship was built without MIDI (cargo feature \"midi\")".into())
}

#[cfg(feature = "midi")]
pub fn start(state: Arc<AppState>, cfg: MidiConfig, status: Arc<Mutex<Status>>) -> Option<Connection> {
    let fail = |e: String| {
        tracing::warn!("MIDI: {e}");
        status.lock().unwrap().midi_error = Some(e);
        None
    };
    let mut input = match midir::MidiInput::new("OpenWorship") {
        Ok(i) => i,
        Err(e) => return fail(e.to_string()),
    };
    input.ignore(midir::Ignore::All);
    let want = cfg.port.trim().to_lowercase();
    let port = input
        .ports()
        .into_iter()
        .find(|p| want.is_empty() || input.port_name(p).is_ok_and(|n| n.to_lowercase().contains(&want)));
    let Some(port) = port else {
        return fail(if want.is_empty() { "No MIDI input found".into() } else { format!("No MIDI input named like \"{}\"", cfg.port) });
    };
    let name = input.port_name(&port).unwrap_or_default();
    // The callback runs on midir's thread: hand the action to the async runtime.
    let rt = tokio::runtime::Handle::current();
    let mappings = cfg.mappings;
    let conn = input.connect(
        &port,
        "openworship-in",
        move |_, msg, _| {
            if let Some(action) = action_for(msg, &mappings).cloned() {
                let state = Arc::clone(&state);
                rt.spawn(async move {
                    super::perform(&state, &action);
                });
            }
        },
        (),
    );
    match conn {
        Ok(c) => {
            tracing::info!("MIDI: listening to {name}");
            status.lock().unwrap().midi_port = Some(name);
            Some(Connection { _conn: c })
        }
        Err(e) => fail(e.to_string()),
    }
}

#[cfg(not(feature = "midi"))]
pub fn start(_state: Arc<AppState>, _cfg: MidiConfig, status: Arc<Mutex<Status>>) -> Option<Connection> {
    status.lock().unwrap().midi_error = input_ports().err();
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(kind: MidiKind, channel: Option<u8>, number: u8, action: Action) -> MidiMapping {
        MidiMapping { kind, channel, number, action }
    }

    #[test]
    fn notes_controls_and_programs() {
        let m = vec![
            map(MidiKind::Note, None, 60, Action::NextSlide),
            map(MidiKind::Note, Some(2), 61, Action::PrevSlide),
            map(MidiKind::Cc, None, 20, Action::ToggleBlank),
            map(MidiKind::Program, Some(1), 4, Action::Item { n: 5 }),
        ];
        assert_eq!(action_for(&[0x90, 60, 100], &m), Some(&Action::NextSlide), "note on, channel 1");
        assert_eq!(action_for(&[0x9f, 60, 1], &m), Some(&Action::NextSlide), "any channel");
        assert_eq!(action_for(&[0x90, 60, 0], &m), None, "velocity 0 is a note off");
        assert_eq!(action_for(&[0x80, 60, 64], &m), None, "note off");
        assert_eq!(action_for(&[0x90, 61, 100], &m), None, "wrong channel");
        assert_eq!(action_for(&[0x91, 61, 100], &m), Some(&Action::PrevSlide), "channel 2");
        assert_eq!(action_for(&[0xb5, 20, 127], &m), Some(&Action::ToggleBlank));
        assert_eq!(action_for(&[0xb5, 20, 0], &m), None, "button released");
        assert_eq!(action_for(&[0xc0, 4], &m), Some(&Action::Item { n: 5 }));
        assert_eq!(action_for(&[0xc1, 4], &m), None);
        assert_eq!(action_for(&[], &m), None);
        assert_eq!(action_for(&[0x90], &m), None);
        assert_eq!(action_for(&[0xf8], &m), None, "clock");
    }
}

/// A real round trip through the system's MIDI (CoreMIDI): a virtual MIDI source made here
/// plays the part of a pad controller.
#[cfg(all(test, feature = "midi", target_os = "macos"))]
mod coremidi_tests {
    use super::*;
    use crate::model::ServiceItemKind;
    use midir::os::unix::VirtualOutput;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_note_from_a_midi_device_goes_to_the_next_item() {
        let e = crate::integrations::api_tests::env();
        e.state.service_add(crate::integrations::api_tests::item(ServiceItemKind::Song, "a", &["V1"]));
        e.state.service_add(crate::integrations::api_tests::item(ServiceItemKind::Song, "b", &["V1"]));
        let out = midir::MidiOutput::new("ow-test").unwrap();
        let mut pad = out.create_virtual("OW Test Pad").unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(input_ports().unwrap().iter().any(|p| p.contains("OW Test Pad")), "{:?}", input_ports());
        let cfg = MidiConfig {
            enabled: true,
            port: "ow test pad".into(),
            mappings: vec![
                MidiMapping { kind: MidiKind::Note, channel: None, number: 36, action: Action::NextItem },
                MidiMapping { kind: MidiKind::Cc, channel: Some(1), number: 64, action: Action::ToggleBlank },
            ],
        };
        let status = Arc::new(Mutex::new(Status::default()));
        let conn = start(Arc::clone(&e.state), cfg, Arc::clone(&status));
        assert!(conn.is_some(), "{:?}", status.lock().unwrap().midi_error);
        assert!(status.lock().unwrap().midi_port.as_deref().unwrap_or("").contains("OW Test Pad"));
        let wait = || tokio::time::sleep(std::time::Duration::from_millis(150));
        pad.send(&[0x90, 36, 100]).unwrap();
        wait().await;
        assert_eq!(e.state.snapshot().layers.slide.item.map(|i| i.id).as_deref(), Some("a"));
        pad.send(&[0x80, 36, 0]).unwrap();
        pad.send(&[0x90, 36, 90]).unwrap();
        wait().await;
        assert_eq!(e.state.snapshot().layers.slide.item.map(|i| i.id).as_deref(), Some("b"));
        pad.send(&[0xb0, 64, 127]).unwrap();
        wait().await;
        assert_eq!(e.state.snapshot().layers.mask, crate::model::MaskMode::Black);
        drop(conn);
    }
}
