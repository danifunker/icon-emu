//! A small MIDI synthesizer, so the ICONs' music programs are heard with
//! nothing set up on the host (docs/PLAN-icon2.md, Goal C). It belongs to no
//! machine: a board gives [`MidiSynth::send`] each byte its MIDI port sends,
//! with the CPU cycle, and calls [`MidiSynth::mix`] from its `take_audio`.
//!
//! It has a keyboard too, as most synthesizers do: what is played on the
//! host's MIDI keyboard goes to [`MidiSynth::keyboard`], which sounds it and
//! gives the board each whole message for its MIDI input.
//!
//! It aims at the right notes at the right time, not at any real
//! synthesizer's sounds. Programs 0-127 are grouped by eights in the General
//! MIDI order; channel 10 is drums.

use std::collections::VecDeque;
use std::f32::consts::TAU;

const VOICES: usize = 24;
const DRUMS: usize = 9;
const TABLE: usize = 1024;
/// One voice at full velocity and volume. The speaker's square wave is 0.25.
const VOICE_GAIN: f32 = 0.35;
/// Bytes kept while nobody takes the sound; the older ones then only set
/// the channels up.
const MAX_PENDING: usize = 1 << 15;
const LOG_MAX: usize = 1 << 14;
/// A voice this quiet has ended.
const SILENT: f32 = 0.0005;

/// How a group of eight programs sounds: the strengths of the first six
/// harmonics, then attack (seconds), decay (seconds to fall by 1/e towards
/// the sustain level), sustain level and release (seconds, by 1/e).
struct Sound {
    harmonics: [f32; 6],
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
}

const fn sound(harmonics: [f32; 6], attack: f32, decay: f32, sustain: f32, release: f32) -> Sound {
    Sound { harmonics, attack, decay, sustain, release }
}

const SOUNDS: [Sound; 16] = [
    sound([1.0, 0.5, 0.3, 0.15, 0.08, 0.05], 0.003, 0.9, 0.0, 0.10),  // pianos
    sound([1.0, 0.0, 0.3, 0.0, 0.0, 0.2], 0.002, 0.6, 0.0, 0.25),     // bells, mallets
    sound([1.0, 0.8, 0.0, 0.5, 0.0, 0.3], 0.010, 1.0, 1.0, 0.04),     // organs
    sound([1.0, 0.6, 0.4, 0.3, 0.2, 0.1], 0.003, 0.6, 0.0, 0.08),     // guitars
    sound([1.0, 0.6, 0.2, 0.1, 0.0, 0.0], 0.005, 0.8, 0.1, 0.06),     // basses
    sound([1.0, 0.5, 0.4, 0.3, 0.2, 0.15], 0.060, 1.0, 0.9, 0.15),    // strings
    sound([1.0, 0.4, 0.3, 0.2, 0.1, 0.1], 0.080, 1.0, 0.9, 0.20),     // ensembles
    sound([1.0, 0.8, 0.7, 0.5, 0.4, 0.3], 0.030, 0.4, 0.8, 0.06),     // brass
    sound([1.0, 0.1, 0.7, 0.1, 0.4, 0.1], 0.025, 0.5, 0.9, 0.05),     // reeds
    sound([1.0, 0.15, 0.05, 0.0, 0.0, 0.0], 0.030, 0.5, 0.9, 0.06),   // pipes
    sound([1.0, 0.5, 0.33, 0.25, 0.2, 0.17], 0.005, 0.5, 0.8, 0.05),  // leads
    sound([1.0, 0.3, 0.2, 0.1, 0.05, 0.0], 0.150, 1.0, 0.9, 0.40),    // pads
    sound([1.0, 0.0, 0.5, 0.0, 0.3, 0.0], 0.050, 1.5, 0.4, 0.40),     // effects
    sound([1.0, 0.7, 0.2, 0.4, 0.1, 0.1], 0.003, 0.5, 0.0, 0.10),     // plucked, folk
    sound([1.0, 0.0, 0.0, 0.4, 0.0, 0.2], 0.002, 0.25, 0.0, 0.10),    // percussive
    sound([1.0, 0.3, 0.0, 0.0, 0.0, 0.0], 0.020, 0.5, 0.5, 0.10),     // sound effects
];

/// A channel message, whole: a status byte and one or two data bytes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Message {
    bytes: [u8; 3],
    len: usize,
}

impl Message {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

/// Finds the channel messages in a MIDI stream, running status and all.
/// System messages are skipped.
#[derive(Clone, Default, Debug)]
pub struct Parser {
    /// The message being received: its status, its data bytes so far.
    status: u8,
    data: [u8; 2],
    have: usize,
}

impl Parser {
    /// Take one byte; a message, if it ends one.
    pub fn push(&mut self, b: u8) -> Option<Message> {
        match b {
            // Real-time bytes may come inside a message.
            0xF8..=0xFF => None,
            0x80..=0xF7 => {
                // F0-F7 (system exclusive and common) end running status;
                // their data bytes find no status and are dropped.
                (self.status, self.have) = (if b < 0xF0 { b } else { 0 }, 0);
                None
            }
            _ if self.status == 0 => None,
            _ => {
                self.data[self.have] = b;
                self.have += 1;
                let need = if matches!(self.status & 0xF0, 0xC0 | 0xD0) { 1 } else { 2 };
                (self.have == need).then(|| {
                    self.have = 0;
                    Message { bytes: [self.status, self.data[0], self.data[1]], len: need + 1 }
                })
            }
        }
    }
}

/// What the synthesizer is to do, when its time comes.
#[derive(Clone, Copy)]
enum Event {
    /// A byte from the machine's MIDI port.
    Byte(u8),
    /// A message from the synthesizer's own keyboard.
    Key(Message),
}

#[derive(Clone, Copy)]
struct Channel {
    program: u8,
    volume: f32,
    expression: f32,
    sustain: bool,
    /// Pitch bend as a frequency ratio (the wheel's range is 2 semitones).
    bend: f32,
}

const CHANNEL: Channel = Channel { program: 0, volume: 0.8, expression: 1.0, sustain: false, bend: 1.0 };

#[derive(Clone, Copy, PartialEq)]
enum Wave {
    /// A program group's table.
    Table(usize),
    /// Noise.
    Noise,
    /// A drum skin: a sine that drops in pitch.
    Thump,
}

#[derive(Clone)]
struct Voice {
    channel: usize,
    note: u8,
    wave: Wave,
    hz: f32,
    phase: f32,
    velocity: f32,
    /// The envelope's level, and whether the attack is over.
    level: f32,
    peaked: bool,
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
    /// The key is up (the pedal may still hold it).
    up: bool,
    released: bool,
    /// Order of starting, to take the oldest voice when they run out.
    age: u64,
}

/// See the module's description.
pub struct MidiSynth {
    /// What was sent or played on the keyboard and not yet heard, with its
    /// CPU cycle.
    pending: Vec<(u64, Event)>,
    tables: Vec<[f32; TABLE + 1]>,
    channels: [Channel; 16],
    voices: Vec<Voice>,
    started: u64,
    noise: u32,
    input: Parser,
    keys: Parser,
    /// The last bytes sent, with their CPU cycle, for tests and tools.
    pub log: VecDeque<(u64, u8)>,
}

impl Default for MidiSynth {
    fn default() -> Self {
        Self { pending: Vec::new(), tables: Vec::new(), channels: [CHANNEL; 16], voices: Vec::new(), started: 0, noise: 1, input: Parser::default(), keys: Parser::default(), log: VecDeque::new() }
    }
}

impl MidiSynth {
    /// A byte leaves the machine's MIDI port at CPU cycle `cycle`.
    pub fn send(&mut self, cycle: u64, byte: u8) {
        if self.log.len() == LOG_MAX {
            self.log.pop_front();
        }
        self.log.push_back((cycle, byte));
        self.add(cycle, Event::Byte(byte));
    }

    /// A byte from the host's MIDI keyboard at CPU cycle `cycle`: its notes
    /// sound, and each whole message is returned for the machine to receive.
    pub fn keyboard(&mut self, cycle: u64, byte: u8) -> Option<Message> {
        let m = self.keys.push(byte)?;
        self.add(cycle, Event::Key(m));
        Some(m)
    }

    fn add(&mut self, cycle: u64, e: Event) {
        if self.pending.len() >= MAX_PENDING {
            for (_, e) in self.pending.drain(..MAX_PENDING / 2).collect::<Vec<_>>() {
                self.receive(e);
            }
            self.voices.clear();
        }
        self.pending.push((cycle, e));
    }

    /// Forget the sound up to now: what was sent still sets the channels up.
    pub fn restart(&mut self) {
        for (_, b) in std::mem::take(&mut self.pending) {
            self.receive(b);
        }
        self.voices.clear();
    }

    /// Add the synthesizer's sound to `out`, whose first sample is at CPU
    /// cycle `start` and whose samples are `per_sample` cycles apart; `rate`
    /// is their rate in Hz.
    pub fn mix(&mut self, out: &mut [f32], start: f64, per_sample: f64, rate: u32) {
        if self.voices.is_empty() && self.pending.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending);
        let mut next = pending.iter().peekable();
        let dt = 1.0 / rate as f32;
        for (i, o) in out.iter_mut().enumerate() {
            let now = start + (i + 1) as f64 * per_sample;
            while let Some(&(_, b)) = next.next_if(|&&(c, _)| (c as f64) < now) {
                self.receive(b);
            }
            if !self.voices.is_empty() {
                // Rounded off, so that a full chord doesn't clip.
                *o += (self.sample(dt) * VOICE_GAIN).tanh();
            }
        }
        self.pending = next.copied().collect();
    }

    fn sample(&mut self, dt: f32) -> f32 {
        let mut sum = 0.0;
        for v in &mut self.voices {
            let c = &self.channels[v.channel];
            let x = match v.wave {
                Wave::Table(t) => {
                    let at = v.phase * TABLE as f32;
                    let (i, f) = (at as usize, at.fract());
                    let t = &self.tables[t];
                    t[i] + (t[i + 1] - t[i]) * f
                }
                Wave::Noise => {
                    self.noise ^= self.noise << 13;
                    self.noise ^= self.noise >> 17;
                    self.noise ^= self.noise << 5;
                    self.noise as i32 as f32 / i32::MAX as f32
                }
                Wave::Thump => {
                    v.hz -= v.hz * dt * 6.0;
                    (v.phase * TAU).sin() * 1.5
                }
            };
            v.phase = (v.phase + v.hz * c.bend * dt).fract();
            sum += x * v.level * v.velocity * c.volume * c.expression;
            if v.released {
                v.level -= v.level * (dt / v.release).min(1.0);
            } else if !v.peaked {
                v.level += dt / v.attack;
                if v.level >= 1.0 {
                    (v.level, v.peaked) = (1.0, true);
                }
            } else {
                v.level -= (v.level - v.sustain) * (dt / v.decay).min(1.0);
            }
        }
        self.voices.retain(|v| v.level > SILENT || !(v.released || v.peaked));
        sum
    }

    fn receive(&mut self, e: Event) {
        let m = match e {
            Event::Byte(0xFF) => {
                // System reset.
                self.voices.clear();
                (self.channels, self.input) = ([CHANNEL; 16], Parser::default());
                None
            }
            Event::Byte(b) => self.input.push(b),
            Event::Key(m) => Some(m),
        };
        if let Some(m) = m {
            self.message(m.bytes[0], [m.bytes[1], m.bytes[2]]);
        }
    }

    fn message(&mut self, status: u8, [a, b]: [u8; 2]) {
        let ch = (status & 0x0F) as usize;
        match status & 0xF0 {
            0x90 if b > 0 => self.note_on(ch, a, b),
            0x80 | 0x90 => self.note_off(ch, a),
            0xB0 => match a {
                7 => self.channels[ch].volume = (b as f32 / 127.0).powi(2),
                11 => self.channels[ch].expression = (b as f32 / 127.0).powi(2),
                64 => {
                    self.channels[ch].sustain = b >= 64;
                    if b < 64 {
                        self.voices.iter_mut().filter(|v| v.channel == ch && v.up).for_each(|v| v.released = true);
                    }
                }
                120 => self.voices.retain(|v| v.channel != ch),
                121 => {
                    let c = &mut self.channels[ch];
                    (c.expression, c.sustain, c.bend) = (1.0, false, 1.0);
                }
                // All notes off; the mode messages imply it.
                123..=127 => self.voices.iter_mut().filter(|v| v.channel == ch).for_each(|v| (v.up, v.released) = (true, true)),
                _ => {}
            },
            0xC0 => self.channels[ch].program = a,
            0xE0 => {
                let wheel = (a as i32 | (b as i32) << 7) - 0x2000;
                self.channels[ch].bend = (wheel as f32 / 8192.0 * 2.0 / 12.0).exp2();
            }
            _ => {}
        }
    }

    fn note_on(&mut self, channel: usize, note: u8, velocity: u8) {
        if self.tables.is_empty() {
            self.tables = SOUNDS.iter().map(|s| table(&s.harmonics)).collect();
        }
        // The same note again starts afresh.
        self.voices.iter_mut().filter(|v| v.channel == channel && v.note == note).for_each(|v| (v.up, v.released) = (true, true));
        if self.voices.len() >= VOICES {
            // The oldest released voice, or else the oldest.
            if let Some(i) = (0..self.voices.len()).min_by_key(|&i| (!self.voices[i].released, self.voices[i].age)) {
                self.voices.swap_remove(i);
            }
        }
        let group = (self.channels[channel].program / 8) as usize;
        let s = &SOUNDS[group];
        let (wave, hz, attack, decay, sustain, release) = if channel == DRUMS {
            match note {
                // Bass drums and toms.
                35 | 36 => (Wave::Thump, 90.0, 0.001, 0.12, 0.0, 0.12),
                41 | 43 | 45 | 47 | 48 | 50 => (Wave::Thump, 100.0 + (note - 41) as f32 * 14.0, 0.001, 0.2, 0.0, 0.2),
                // Cymbals and the open hi-hat ring; the rest are short.
                46 | 49 | 51 | 52 | 53 | 55 | 57 | 59 => (Wave::Noise, 0.0, 0.001, 0.35, 0.0, 0.35),
                38 | 40 => (Wave::Noise, 0.0, 0.001, 0.09, 0.0, 0.09),
                _ => (Wave::Noise, 0.0, 0.001, 0.03, 0.0, 0.03),
            }
        } else {
            (Wave::Table(group), note_hz(note), s.attack, s.decay, s.sustain, s.release)
        };
        self.started += 1;
        self.voices.push(Voice { channel, note, wave, hz, phase: 0.0, velocity: (velocity as f32 / 127.0).powi(2), level: 0.0, peaked: false, attack, decay, sustain, release, up: false, released: false, age: self.started });
    }

    fn note_off(&mut self, channel: usize, note: u8) {
        if channel == DRUMS {
            return; // a drum rings for as long as it does
        }
        let held = self.channels[channel].sustain;
        for v in self.voices.iter_mut().filter(|v| v.channel == channel && v.note == note) {
            v.up = true;
            v.released |= !held;
        }
    }
}

fn note_hz(note: u8) -> f32 {
    440.0 * ((note as f32 - 69.0) / 12.0).exp2()
}

/// One cycle of a wave, its peak 1, with its first sample again at the end.
fn table(harmonics: &[f32; 6]) -> [f32; TABLE + 1] {
    let mut t: [f32; TABLE + 1] = std::array::from_fn(|i| {
        let x = i as f32 / TABLE as f32 * TAU;
        harmonics.iter().enumerate().map(|(h, a)| a * (x * (h + 1) as f32).sin()).sum()
    });
    let peak = t.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    t.iter_mut().for_each(|x| *x /= peak);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    /// Cycles a sample, in these tests.
    const PER: f64 = 100.0;

    fn play(s: &mut MidiSynth, from: usize, samples: usize) -> Vec<f32> {
        let mut out = vec![0.0; samples];
        s.mix(&mut out, from as f64 * PER, PER, RATE);
        out
    }
    fn send(s: &mut MidiSynth, at: usize, bytes: &[u8]) {
        bytes.iter().for_each(|&b| s.send((at as f64 * PER) as u64, b));
    }
    /// The pitch by autocorrelation: the first strong peak.
    fn pitch(a: &[f32]) -> f32 {
        let n = a.len() / 2;
        let r = |lag: usize| a[..n].iter().zip(&a[lag..]).map(|(x, y)| x * y).sum::<f32>();
        let zero = r(0);
        let first = (20..n).find(|&l| r(l) > 0.8 * zero && r(l) >= r(l - 1) && r(l) >= r(l + 1)).expect("a pitch");
        RATE as f32 / first as f32
    }
    fn loud(a: &[f32]) -> f32 {
        a.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    #[test]
    fn plays_a_scale_at_the_right_pitches_and_times() {
        for program in [0u8, 19, 73] {
            let mut s = MidiSynth::default();
            send(&mut s, 0, &[0xC0, program]);
            for (i, n) in [60u8, 62, 64, 65, 67, 69, 71, 72].into_iter().enumerate() {
                send(&mut s, i * 24_000, &[0x90, n, 100]);
                send(&mut s, i * 24_000 + 12_000, &[0x90, n, 0]);
            }
            for (i, n) in [60u8, 62, 64, 65, 67, 69, 71, 72].into_iter().enumerate() {
                let a = play(&mut s, i * 24_000, 24_000);
                let (got, want) = (pitch(&a[4_000..8_000]), note_hz(n));
                assert!((got / want - 1.0).abs() < 0.01, "program {program} note {n}: {got} Hz, not {want}");
                assert!(loud(&a[2_000..12_000]) > 0.02);
                assert!(loud(&a[23_000..]) < loud(&a[2_000..12_000]) * 0.15, "it ended");
            }
        }
    }

    #[test]
    fn the_stream_may_use_running_status_and_hold_other_messages() {
        let mut s = MidiSynth::default();
        // System exclusive, a clock byte inside a note, running status.
        send(&mut s, 0, &[0xF0, 0x41, 0x90, 0xF0, 0x10, 0x3C, 0xF7, 0x91, 60, 0xF8, 100, 64, 100]);
        play(&mut s, 0, 100);
        // (90 inside the system exclusive message is a status byte and ends it.)
        assert_eq!(s.voices.iter().map(|v| (v.channel, v.note)).collect::<Vec<_>>(), [(1, 60), (1, 64)]);
        send(&mut s, 100, &[0x91, 60]);
        send(&mut s, 101, &[0xB1, 123, 0]);
        let after = play(&mut s, 100, 48_000);
        assert!(s.voices.is_empty(), "all notes off ends them, after a cut-off message too");
        assert_eq!(loud(&after[47_000..]), 0.0);
    }

    #[test]
    fn the_pedal_holds_notes_and_the_oldest_voice_is_taken() {
        let mut s = MidiSynth::default();
        send(&mut s, 0, &[0xC0, 19, 0xB0, 64, 127, 0x90, 60, 100, 60, 0]);
        play(&mut s, 0, 24_000);
        assert_eq!(s.voices.len(), 1, "held");
        send(&mut s, 24_000, &[0xB0, 64, 0]);
        play(&mut s, 24_000, 48_000);
        assert!(s.voices.is_empty());
        for n in 0..30u8 {
            send(&mut s, 72_000, &[0x90, 40 + n, 100]);
        }
        let a = play(&mut s, 72_000, 4_800);
        assert_eq!(s.voices.len(), VOICES);
        assert!(s.voices.iter().all(|v| v.note >= 46));
        assert!(loud(&a) <= 1.0);
    }

    #[test]
    fn its_own_keyboard_sounds_and_does_not_disturb_the_stream() {
        let mut s = MidiSynth::default();
        // A key message lands in the middle of one the machine is sending.
        send(&mut s, 0, &[0x90, 60]);
        assert_eq!(s.keyboard(0, 0x91), None);
        assert_eq!(s.keyboard(0, 64), None);
        assert_eq!(s.keyboard(0, 0xFE), None, "active sensing");
        assert_eq!(s.keyboard(0, 90).unwrap().bytes(), [0x91, 64, 90]);
        send(&mut s, 0, &[100]);
        assert!(loud(&play(&mut s, 0, 4_800)) > 0.02);
        assert_eq!(s.voices.iter().map(|v| (v.channel, v.note)).collect::<Vec<_>>(), [(1, 64), (0, 60)]);
        assert_eq!(s.log.len(), 3, "only what the machine sent");
    }

    #[test]
    fn a_long_silence_and_a_restart_leave_no_old_sound() {
        let mut s = MidiSynth::default();
        for _ in 0..MAX_PENDING {
            s.send(0, 0x90);
            s.send(0, 60);
            s.send(0, 100);
        }
        assert!(s.pending.len() <= MAX_PENDING);
        send(&mut s, 0, &[0xC3, 40]);
        s.restart();
        assert_eq!(loud(&play(&mut s, 0, 1_000)), 0.0);
        assert_eq!(s.channels[3].program, 40, "what was sent still counts");
    }
}
