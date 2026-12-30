//! Roland MPU-401 MIDI processing unit, as the ICON's music programs use it
//! (docs/PLAN-icon2.md, Goal C): its "intelligent" mode, in which the unit
//! keeps the time. It asks the host for each track's next event (F0h-F7h)
//! and sends it when it is due. Also UART mode, where every byte is MIDI.
//!
//! It belongs to no machine: the board routes the data and command ports
//! here, calls [`Mpu401::tick`] with its clock, raises an interrupt while
//! [`Mpu401::irq`] is set, and passes on the MIDI bytes left in
//! [`Mpu401::sent`]. What comes in on MIDI goes to [`Mpu401::receive`]. The
//! metronome and tape sync are accepted but do nothing, and MIDI thru too,
//! as the synthesizer sounds its own keys.

use super::midi_synth::Message;
use std::collections::VecDeque;

/// Status: no byte is waiting for the host; the other bits read 1 but for
/// bit 6 (0 = ready for a byte, which it always is).
const NOTHING_WAITING: u8 = 0x80;
const STATUS_ONES: u8 = 0x3F;

/// Received messages are dropped while this many bytes wait for the host.
const MAX_WAITING: usize = 1024;

const ACK: u8 = 0xFE;
/// To the host: the conductor's turn, every track has ended, a clock.
const ASK_CONDUCTOR: u8 = 0xF9;
const ALL_END: u8 = 0xFC;
const CLOCK: u8 = 0xFD;
/// In a track: wait 240 ticks (as a timing byte); no operation, end of
/// measure, end of the track (as an event).
const OVERFLOW: u8 = 0xF8;
const NO_OP: u8 = 0xF8;
const MEASURE_END: u8 = 0xF9;
const DATA_END: u8 = 0xFC;

/// The conductor's place after the eight tracks: its events are commands.
const CONDUCTOR: usize = 8;

/// What the next data byte is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Expect {
    /// The answer to a track request, or nothing in particular.
    Track,
    /// The parameter of a command E0h-EFh.
    Parameter(u8),
    /// A MIDI message to send at once (commands D0h-D7h).
    Message,
    /// A system message to send at once (DFh).
    System,
}

#[derive(Clone, Default, Debug)]
struct Track {
    /// Ticks until its event is due.
    wait: u32,
    /// The timing byte has come; its event is coming or has come.
    timed: bool,
    event: Vec<u8>,
    ready: bool,
    running: u8,
}

/// See the module's description.
#[derive(Clone, Debug)]
pub struct Mpu401 {
    to_host: VecDeque<u8>,
    last: u8,
    /// MIDI bytes sent since the board last took them.
    pub sent: Vec<u8>,
    uart: bool,
    expect: Expect,
    message: Vec<u8>,
    message_running: u8,
    playing: bool,
    tracks: [Track; 9],
    /// Bit per track: it plays (command ECh, and 8Fh for the conductor).
    active: u16,
    conductor: bool,
    /// The track whose data the host was asked for, and those to ask next.
    asked: Option<usize>,
    to_ask: VecDeque<usize>,
    tempo: u32,
    /// Relative tempo: 40h is 1.
    relative: u32,
    timebase: u32,
    recording: bool,
    /// Pass on what is received when not recording, with no timing byte
    /// (command 8Bh).
    data_in_stop: bool,
    /// Record with no timing bytes (command 32h).
    no_timing: bool,
    /// Pass on pitch bend, pressure and the continuous controllers (87h).
    bender: bool,
    /// Ticks since the last thing recorded.
    record_wait: u32,
    clock_to_host: bool,
    /// Ticks between clocks to the host, times 4 (command E7h).
    clock_every: u32,
    clock_count: u32,
    /// Cycles since the last tick, times the ticks a minute.
    phase: u64,
    last_cycle: u64,
    /// The notes it has on, by channel, to end them when it stops.
    on: [u128; 16],
}

impl Default for Mpu401 {
    fn default() -> Self {
        Self {
            to_host: VecDeque::new(),
            last: ACK,
            sent: Vec::new(),
            uart: false,
            expect: Expect::Track,
            message: Vec::new(),
            message_running: 0,
            playing: false,
            tracks: Default::default(),
            active: 0,
            conductor: false,
            asked: None,
            to_ask: VecDeque::new(),
            tempo: 100,
            relative: 0x40,
            timebase: 120,
            recording: false,
            data_in_stop: false,
            no_timing: false,
            bender: false,
            record_wait: 0,
            clock_to_host: false,
            clock_every: 60,
            clock_count: 0,
            phase: 0,
            last_cycle: 0,
            on: [0; 16],
        }
    }
}

/// The length of a MIDI message, from its status byte.
fn length(status: u8) -> usize {
    match status {
        0xC0..=0xDF | 0xF1 | 0xF3 => 2,
        0x80..=0xEF | 0xF2 => 3,
        _ => 1,
    }
}

impl Mpu401 {
    pub fn read_status(&self) -> u8 {
        STATUS_ONES | if self.to_host.is_empty() { NOTHING_WAITING } else { 0 }
    }

    pub fn read_data(&mut self) -> u8 {
        if let Some(b) = self.to_host.pop_front() {
            self.last = b;
        }
        self.last
    }

    /// A byte waits for the host.
    pub fn irq(&self) -> bool {
        !self.to_host.is_empty()
    }

    /// A message comes in on MIDI.
    pub fn receive(&mut self, m: Message) {
        let b = m.bytes();
        if self.uart {
            self.to_host.extend(b);
            return;
        }
        let continuous = matches!(b[0] & 0xF0, 0xA0 | 0xD0 | 0xE0) || b[0] & 0xF0 == 0xB0 && b[1] < 64;
        if continuous && !self.bender || !(self.recording || self.data_in_stop) || self.to_host.len() > MAX_WAITING {
            return;
        }
        if self.recording {
            self.record_time();
        }
        self.to_host.extend(b);
    }

    fn record_time(&mut self) {
        let t = std::mem::take(&mut self.record_wait);
        if !self.no_timing {
            self.to_host.push_back(t as u8);
        }
    }

    pub fn write_command(&mut self, c: u8) {
        if self.uart {
            // Only a reset leaves UART mode, and it is not acknowledged.
            if c == 0xFF {
                self.reset();
            }
            return;
        }
        if c == 0xFF {
            self.reset();
        }
        self.expect = match c {
            0xD0..=0xD7 => Expect::Message,
            0xDF => Expect::System,
            0xE0..=0xEF => Expect::Parameter(c),
            _ => Expect::Track,
        };
        self.message.clear();
        self.to_host.push_back(ACK);
        self.command(c, None);
    }

    pub fn write_data(&mut self, b: u8) {
        if self.uart {
            self.sent.push(b);
            return;
        }
        match self.expect {
            Expect::Parameter(c) => {
                self.expect = Expect::Track;
                self.command(c, Some(b));
            }
            Expect::Message => {
                if self.message.is_empty() && b < 0x80 {
                    self.message.push(self.message_running);
                }
                self.message.push(b);
                if self.message.len() >= length(self.message[0]) {
                    let m = std::mem::take(&mut self.message);
                    self.message_running = m[0];
                    self.expect = Expect::Track;
                    self.send(&m);
                }
            }
            Expect::System => {
                self.message.push(b);
                let first = self.message[0];
                if if first == 0xF0 { b == 0xF7 } else { self.message.len() >= length(first) } {
                    let m = std::mem::take(&mut self.message);
                    self.expect = Expect::Track;
                    self.send(&m);
                }
            }
            Expect::Track => self.track_data(b),
        }
    }

    /// Advance to CPU cycle `now`, of `hz` a second.
    pub fn tick(&mut self, now: u64, hz: u32) {
        let passed = now - self.last_cycle;
        self.last_cycle = now;
        if !self.playing && !self.clock_to_host && !self.recording {
            return;
        }
        // Ticks a minute: quarter notes a minute times ticks in one.
        let rate = (self.tempo * self.timebase * self.relative / 0x40) as u64;
        self.phase += passed * rate;
        while self.phase >= hz as u64 * 60 {
            self.phase -= hz as u64 * 60;
            self.one_tick();
        }
    }

    fn one_tick(&mut self) {
        if self.clock_to_host {
            self.clock_count += 4;
            if self.clock_count >= self.clock_every {
                self.clock_count -= self.clock_every;
                self.to_host.push_back(CLOCK);
            }
        }
        if self.recording {
            self.record_wait += 1;
            if self.record_wait == 240 {
                self.record_wait = 0;
                if !self.no_timing {
                    self.to_host.push_back(OVERFLOW);
                }
            }
        }
        if self.playing {
            for t in (0..9).filter(|t| self.active & 1 << t != 0).collect::<Vec<_>>() {
                self.tracks[t].wait = self.tracks[t].wait.saturating_sub(1);
                self.run_track(t);
            }
        }
    }

    /// Play track `t`'s event if it has come and is due, and ask for the next.
    fn run_track(&mut self, t: usize) {
        if !self.playing || !self.tracks[t].ready || self.tracks[t].wait > 0 {
            return;
        }
        let e = std::mem::take(&mut self.tracks[t].event);
        self.tracks[t].ready = false;
        match e.as_slice() {
            [] | [NO_OP] | [MEASURE_END] => {}
            [DATA_END] => {
                self.active &= !(1 << t);
                if self.active & 0xFF == 0 {
                    self.stop();
                    self.to_host.push_back(ALL_END);
                }
                return;
            }
            [c, p @ ..] if t == CONDUCTOR => self.command(*c, p.first().copied()),
            m => self.send(m),
        }
        self.ask(t);
    }

    /// Ask the host for a track's next event; one at a time.
    fn ask(&mut self, t: usize) {
        self.to_ask.push_back(t);
        self.ask_next();
    }

    fn ask_next(&mut self) {
        if self.asked.is_none() {
            self.asked = self.to_ask.pop_front();
            if let Some(t) = self.asked {
                self.to_host.push_back(if t == CONDUCTOR { ASK_CONDUCTOR } else { 0xF0 + t as u8 });
            }
        }
    }

    /// A byte of the answer: a timing byte, then an event.
    fn track_data(&mut self, b: u8) {
        let Some(t) = self.asked else { return };
        let track = &mut self.tracks[t];
        let done = if !track.timed {
            track.timed = true;
            track.event.clear();
            match b {
                OVERFLOW => {
                    track.wait = 240;
                    true
                }
                0xF9..=0xFF => {
                    // An event with no time of its own.
                    track.wait = 0;
                    track.event.push(b);
                    true
                }
                _ => {
                    track.wait = b as u32;
                    false
                }
            }
        } else {
            if track.event.is_empty() && b < 0x80 {
                track.event.push(track.running);
            }
            track.event.push(b);
            let first = track.event[0];
            if t != CONDUCTOR && (0x80..0xF0).contains(&first) {
                track.running = first;
            }
            track.event.len() >= if t != CONDUCTOR { length(first) } else if (0xE0..0xF0).contains(&first) { 2 } else { 1 }
        };
        if done {
            (track.ready, track.timed) = (true, false);
            self.asked = None;
            self.run_track(t);
            self.ask_next();
        }
    }

    fn command(&mut self, c: u8, parameter: Option<u8>) {
        match (c, parameter) {
            (0x00..=0x2F, _) => {
                // Bits 0-1 send a MIDI stop, start or continue; 2-3 do the
                // same to playing, and 4-5 to recording.
                match c & 3 {
                    1 => self.sent.push(0xFC),
                    2 => self.sent.push(0xFA),
                    3 => self.sent.push(0xFB),
                    _ => {}
                }
                match c & 0x0C {
                    0x04 => self.stop(),
                    0x08 | 0x0C => self.play(),
                    _ => {}
                }
                match c & 0x30 {
                    0x10 if std::mem::take(&mut self.recording) => {
                        self.record_time();
                        self.to_host.push_back(DATA_END);
                    }
                    0x20 => (self.recording, self.record_wait) = (true, 0),
                    _ => {}
                }
            }
            (0x32, _) => self.no_timing = true,
            (0x3F, _) => self.uart = true,
            (0x86, _) => self.bender = false,
            (0x87, _) => self.bender = true,
            (0x8A, _) => self.data_in_stop = false,
            (0x8B, _) => self.data_in_stop = true,
            (0x8E, _) => self.conductor = false,
            (0x8F, _) => self.conductor = true,
            (0x94, _) => self.clock_to_host = false,
            (0x95, _) => (self.clock_to_host, self.clock_count) = (true, 0),
            // Play counters, record counter, version, revision, tempo.
            (0xA0..=0xA7, _) => self.to_host.push_back(self.tracks[(c & 7) as usize].wait as u8),
            (0xAB, _) => self.to_host.push_back(0),
            (0xAC, _) => self.to_host.push_back(0x15),
            (0xAD, _) => self.to_host.push_back(0x01),
            (0xAF, _) => self.to_host.push_back(self.tempo as u8),
            (0xB1, _) => self.relative = 0x40,
            // Clear the play counters: the tracks start again.
            (0xB8, _) => self.clear_tracks(),
            // Clear the play map: end the notes that are on.
            (0xB9, _) => self.notes_off(),
            (0xC2..=0xC8, _) => self.timebase = 24 * (c & 0x0F) as u32,
            (0xE0, Some(p)) => self.tempo = p.max(1) as u32,
            (0xE1, Some(p)) => self.relative = p.max(1) as u32,
            (0xE7, Some(p)) => self.clock_every = p.max(1) as u32,
            (0xEC, Some(p)) => self.active = p as u16,
            _ => {}
        }
    }

    fn play(&mut self) {
        if self.playing {
            return;
        }
        (self.playing, self.phase) = (true, 0);
        self.active = self.active & 0xFF | (self.conductor as u16) << CONDUCTOR;
        for t in [CONDUCTOR, 0, 1, 2, 3, 4, 5, 6, 7] {
            if self.active & 1 << t != 0 && !self.tracks[t].ready {
                self.ask(t);
            }
        }
    }

    fn stop(&mut self) {
        self.playing = false;
        (self.asked, self.to_ask) = (None, VecDeque::new());
        self.tracks.iter_mut().for_each(|t| t.timed = false);
        self.notes_off();
    }

    fn clear_tracks(&mut self) {
        self.tracks = Default::default();
        (self.asked, self.to_ask) = (None, VecDeque::new());
    }

    fn reset(&mut self) {
        self.notes_off();
        let sent = std::mem::take(&mut self.sent);
        *self = Self { sent, last_cycle: self.last_cycle, ..Default::default() };
    }

    fn notes_off(&mut self) {
        for ch in 0..16 {
            let on = std::mem::take(&mut self.on[ch]);
            for n in (0..128).filter(|n| on >> n & 1 != 0) {
                self.sent.extend([0x90 | ch as u8, n, 0]);
            }
        }
    }

    /// Send a whole message, keeping track of the notes it leaves on.
    fn send(&mut self, m: &[u8]) {
        if let &[s @ 0x80..=0x9F, n, v] = m {
            let (on, bit) = (&mut self.on[(s & 15) as usize], 1u128 << (n & 0x7F));
            if s >= 0x90 && v > 0 {
                *on |= bit;
            } else {
                *on &= !bit;
            }
        }
        self.sent.extend(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ: u32 = 6_000;

    fn read_all(m: &mut Mpu401) -> Vec<u8> {
        std::iter::from_fn(|| m.irq().then(|| m.read_data())).collect()
    }
    fn data(m: &mut Mpu401, d: &[u8]) {
        d.iter().for_each(|&b| m.write_data(b));
    }
    fn commands(m: &mut Mpu401, c: &[u8]) {
        for &c in c {
            m.write_command(c);
            assert_eq!(read_all(m).first(), Some(&ACK));
        }
    }

    #[test]
    fn a_reset_is_acknowledged_and_uart_mode_passes_bytes_on() {
        let mut m = Mpu401::default();
        assert_eq!(m.read_status() & 0xC0, 0x80, "ready, nothing waiting");
        m.write_command(0xFF);
        assert_eq!((m.read_status() & 0xC0, m.irq()), (0, true));
        assert_eq!((m.read_data(), m.read_status() & 0x80), (ACK, 0x80));
        commands(&mut m, &[0x3F]);
        data(&mut m, &[0x90, 60, 100]);
        assert_eq!(std::mem::take(&mut m.sent), [0x90, 60, 100]);
        m.write_command(0xFF);
        assert!(!m.irq() && !m.uart, "a reset in UART mode gets no answer");
    }

    #[test]
    fn it_asks_for_each_tracks_events_and_sends_them_in_time() {
        let mut m = Mpu401::default();
        commands(&mut m, &[0xE0]);
        m.write_data(100);
        commands(&mut m, &[0xEC]);
        m.write_data(0b101);
        m.write_command(0x0A);
        assert_eq!(read_all(&mut m), [ACK, 0xF0], "one request at a time");
        assert_eq!(std::mem::take(&mut m.sent), [0xFA]);
        // Track 0: a note after 10 ticks; at 100 x 120 a minute, a tick is 30 cycles.
        data(&mut m, &[10, 0x90, 60, 100]);
        assert_eq!(read_all(&mut m), [0xF2]);
        // Track 2: a note at once, so it asks again; then its end.
        data(&mut m, &[0, 0x91, 64, 100]);
        assert_eq!(std::mem::take(&mut m.sent), [0x91, 64, 100]);
        assert_eq!(read_all(&mut m), [0xF2]);
        data(&mut m, &[0, DATA_END]);
        m.tick(299, HZ);
        assert!(m.sent.is_empty() && !m.irq());
        m.tick(300, HZ);
        assert_eq!(std::mem::take(&mut m.sent), [0x90, 60, 100]);
        assert_eq!(read_all(&mut m), [0xF0]);
        // Running status, then the end of the last track: it stops, says so
        // and ends the note left on.
        data(&mut m, &[5, 60, 0]);
        m.tick(450, HZ);
        assert_eq!(std::mem::take(&mut m.sent), [0x90, 60, 0]);
        assert_eq!(read_all(&mut m), [0xF0]);
        data(&mut m, &[0, DATA_END]);
        assert_eq!(read_all(&mut m), [ALL_END]);
        assert_eq!(std::mem::take(&mut m.sent), [0x91, 64, 0]);
        assert!(!m.playing);
    }

    fn key(m: &mut Mpu401, bytes: &[u8]) {
        let mut p = super::super::midi_synth::Parser::default();
        bytes.iter().filter_map(|&b| p.push(b)).for_each(|k| m.receive(k));
    }

    #[test]
    fn what_is_played_in_reaches_the_host() {
        let mut m = Mpu401::default();
        key(&mut m, &[0x90, 60, 100]);
        assert!(!m.irq(), "not until it is asked for");
        // As `MPU_401.slib` sets it up: data in stop mode.
        commands(&mut m, &[0x8B]);
        key(&mut m, &[0x90, 60, 100, 60, 0, 0xE0, 0, 0x50]);
        assert_eq!(read_all(&mut m), [0x90, 60, 100, 0x90, 60, 0], "and no pitch bend");
        commands(&mut m, &[0x87]);
        key(&mut m, &[0xE0, 0, 0x50]);
        assert_eq!(read_all(&mut m), [0xE0, 0, 0x50]);
        // Recording, with timing bytes: 200 ticks a second, 30 cycles each.
        commands(&mut m, &[0x20]);
        m.tick(300, HZ);
        key(&mut m, &[0x90, 60, 100]);
        m.tick(300 + 250 * 30, HZ);
        key(&mut m, &[0x80, 60, 0]);
        m.write_command(0x10);
        assert_eq!(read_all(&mut m), [10, 0x90, 60, 100, OVERFLOW, 10, 0x80, 60, 0, ACK, 0, DATA_END]);
    }

    /// `MPU_401.slib` answers each request with one tick of nothing: its timer.
    #[test]
    fn an_empty_track_is_a_steady_timer_beside_messages_sent_at_once() {
        let mut m = Mpu401::default();
        commands(&mut m, &[0xEC]);
        m.write_data(0b10);
        commands(&mut m, &[0xB8]);
        m.write_command(0x08);
        let mut requests = 0;
        for c in 1..=6_000u64 {
            m.tick(c, HZ);
            for b in read_all(&mut m) {
                if b == 0xF1 {
                    requests += 1;
                    data(&mut m, &[1, NO_OP]);
                }
            }
        }
        assert_eq!(requests, 201, "the first, then 100 beats a minute of 120 ticks for a second");
        commands(&mut m, &[0xD0]);
        data(&mut m, &[0x90, 60, 100]);
        assert_eq!(std::mem::take(&mut m.sent), [0x90, 60, 100]);
        commands(&mut m, &[0xB9]);
        assert_eq!(std::mem::take(&mut m.sent), [0x90, 60, 0]);
        commands(&mut m, &[0xDF]);
        data(&mut m, &[0xF0, 0x41, 0x10, 0xF7]);
        assert_eq!(std::mem::take(&mut m.sent), [0xF0, 0x41, 0x10, 0xF7]);
    }
}
