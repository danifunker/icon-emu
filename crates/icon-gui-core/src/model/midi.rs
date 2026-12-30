//! The host's MIDI keyboards: every one connected is listened to, those
//! plugged in later too, and what they play goes to the machine on display.
//!
//! As with the sound device (audio.rs), a thread of its own finds and opens
//! them, so the main thread, which runs the machines, never waits.

use midir::{Ignore, MidiInput, MidiInputConnection};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

/// How often to look for keyboards plugged in or taken away.
const LOOK_EVERY: Duration = Duration::from_millis(1500);
const CLIENT: &str = "ICON Emulator";

pub enum Event {
    /// Whole MIDI messages.
    Played(Vec<u8>),
    Connected(String),
    Disconnected(String),
}

pub struct Keyboards {
    events: Receiver<Event>,
    /// Dropping this ends the thread, and the connections with it.
    _keep: Sender<()>,
}

impl Keyboards {
    /// Start listening. Returns at once; `None` only if no thread could be started.
    pub fn open() -> Option<Self> {
        let (send, events) = mpsc::channel();
        let (keep, gone) = mpsc::channel::<()>();
        std::thread::Builder::new().name("icon-midi".into()).spawn(move || listen(&send, &gone)).ok()?;
        Some(Self { events, _keep: keep })
    }

    /// What has happened since the last call.
    pub fn poll(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.try_iter()
    }
}

fn listen(send: &Sender<Event>, gone: &Receiver<()>) {
    // No MIDI on this computer: nothing to do.
    let Ok(finder) = MidiInput::new(CLIENT) else { return };
    let mut open: HashMap<String, (String, MidiInputConnection<()>)> = HashMap::new();
    loop {
        let ports = finder.ports();
        open.retain(|id, (name, _)| {
            let here = ports.iter().any(|p| p.id() == *id);
            if !here {
                let _ = send.send(Event::Disconnected(std::mem::take(name)));
            }
            here
        });
        for p in &ports {
            let name = finder.port_name(p).unwrap_or_else(|_| "MIDI keyboard".into());
            // Linux's loopback port, which is always there.
            if open.contains_key(&p.id()) || name.contains("Midi Through") {
                continue;
            }
            let Ok(mut input) = MidiInput::new(CLIENT) else { continue };
            input.ignore(Ignore::All);
            let played = send.clone();
            // One that can't be opened (Windows lets one program have it) is
            // tried again next time.
            if let Ok(c) = input.connect(p, "keyboard", move |_, m, _| drop(played.send(Event::Played(m.to_vec()))), ()) {
                let _ = send.send(Event::Connected(name.clone()));
                open.insert(p.id(), (name, c));
            }
        }
        // On a Mac the list of keyboards only changes while this thread's run
        // loop runs.
        #[cfg(target_os = "macos")]
        unsafe {
            use objc2_core_foundation::{kCFRunLoopDefaultMode, CFRunLoop};
            CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, 0.05, false);
        }
        match gone.recv_timeout(LOOK_EVERY) {
            Err(RecvTimeoutError::Timeout) => {}
            _ => return,
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use midir::os::unix::VirtualOutput;
    use std::time::Instant;

    fn wait_for<T>(k: &Keyboards, mut want: impl FnMut(Event) -> Option<T>) -> T {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if let Some(t) = k.poll().find_map(&mut want) {
                return t;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("nothing came");
    }

    /// A virtual keyboard, plugged in after the app started, played and
    /// unplugged. It needs the host's MIDI system: run with `--ignored`.
    #[test]
    #[ignore]
    fn a_keyboard_plugged_in_later_is_heard() {
        let k = Keyboards::open().unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let mut keys = midir::MidiOutput::new("icon-emu test").unwrap().create_virtual("icon-emu test keyboard").unwrap();
        wait_for(&k, |e| matches!(e, Event::Connected(n) if n.contains("icon-emu test")).then_some(()));
        keys.send(&[0x90, 60, 100]).unwrap();
        assert_eq!(wait_for(&k, |e| if let Event::Played(m) = e { Some(m) } else { None }), [0x90, 60, 100]);
        drop(keys);
        wait_for(&k, |e| matches!(e, Event::Disconnected(n) if n.contains("icon-emu test")).then_some(()));
    }
}
