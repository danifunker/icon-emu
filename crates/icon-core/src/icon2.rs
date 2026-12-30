//! The ICON2 workstation: an 80186 board with its own memory and I/O map.
//! See docs/icon2_hardware.md and docs/PLAN-icon2.md (goal B).
//!
//! What is modelled so far: RAM below F7800, the boot ROM at F8000-FFFFF,
//! the COM9026 ARCNET controller (B3: packet RAM at F7800-F7FFF, one byte
//! per address; F7EC node ID, F7EE status / mask, F7EF command, F7F8
//! control; INTR on the 80186's INT2), and an I/O space at F000-F7FF whose
//! other ports, until their devices exist, keep the last value written and
//! log every access. The 80186's peripheral control block is the CPU's
//! own; the ROM relocates it to F600.

use crate::devices::z8530;
use crate::cpu::I80186;
use crate::cpu::CpuBus;
use crate::devices::arcnet::Com9026;
use std::collections::HashMap;

/// The ROM's size and place: 32 KB at F8000 (the reset vector is at FFFF0).
pub const ROM_SIZE: usize = 0x8000;
pub const ROM_BASE: u32 = 0xF8000;
/// RAM runs up to the ARCNET RAM: the 5.00 kernel moves itself to end at
/// F7800 and runs from there (so the board has RAM above F0000 too).
pub const RAM_TOP: u32 = ARCNET_RAM;
/// The COM9026's 2 KB packet RAM, one byte per address.
pub const ARCNET_RAM: u32 = 0xF7800;

pub struct Board {
    pub ram: Vec<u8>,
    pub rom: Vec<u8>,
    pub arcnet: Com9026,
    /// Ports without a device yet: the last value written (FFh until then).
    pub ports: HashMap<u16, u8>,
    /// The first accesses to such ports: (port, value, write), for tests and tracing.
    pub port_log: Vec<(u16, u8, bool)>,
    pub cycles: u64,
    /// F7EC: the node ID the COM9026 latches while F7F8 holds it in reset.
    pub node_reg: u8,
    /// The keyboard: bytes on their way to the board (key numbers, F0h
    /// before a release, FAh acknowledgements) and the one waiting in F7F2.
    pub kbd_queue: std::collections::VecDeque<u8>,
    pub kbd_byte: Option<u8>,
    kbd_next_at: u64,
    /// Trackball movement not yet in `kbd_queue` (`trackball_raw`).
    motion: (i32, i32),
    /// When the trackball counts as still, to say so once (`service_keyboard`).
    settle_at: Option<u64>,
    /// Host movement too small for a count yet (`host_motion`).
    motion_rest: (i32, i32),
    /// ICON keys held down (`icon_key`) and the ICON2 keys they became.
    keys_down: Vec<(u8, u8)>,
    /// The kernel is sending a byte to the keyboard (F7F0 = 07h was written).
    kbd_sending: bool,
    /// The last byte F7F2 received: it stays readable after the kernel took it.
    kbd_last: u8,
    /// The last command byte sent to the keyboard, and whether it is in XT
    /// mode (after `F0 01`): it then sends PC XT scan codes, as `/sys/xtm`
    /// asks for while QDOS runs (docs/icon2_hardware.md §16).
    kbd_cmd: u8,
    pub kbd_xt: bool,
    /// Trackball packet bytes still to pass through untranslated (XT mode).
    kbd_raw_left: u8,
    /// Debugging: the last bytes sent to the keyboard.
    pub kbd_sent: std::collections::VecDeque<u8>,
    /// The 4-bit real-time clock (an MSM5832, as on the ICON) on PPI #1:
    /// F032 = (data << 4) | register, F034 bit 4 = read (the value comes
    /// back in F034's low nibble), bit 5 = write strobe. `misl.icon2` drives
    /// it on every board but the Disk-card one (which has the serial RTC).
    pub rtc: crate::devices::rtc::Msm5832,
    rtc_reg: u8,
    rtc_data: u8,
    pub variant: Variant,
    /// The I/O card's SCSI controller (B13); its ports answer only on that card.
    pub scsi: crate::devices::wd33c93::Wd33c93,
    /// The I/O card's serial controller, and the MIDI synthesizer that hangs
    /// on its modem port (Helicon's MIDI connector).
    pub scc: crate::devices::z8530::Z8530,
    pub midi: crate::devices::midi_synth::MidiSynth,
    /// The Disk card's PC floppy controller (3F2-3F7).
    pub fdc: crate::devices::fdc765::Fdc765,
    /// Debugging: CS:IP of the instruction being run, and each AT disk
    /// command with it.
    pub last_pc: (u16, u16),
    /// The I/O-trap unit: F720 (what traps), and the accesses trapped since
    /// F722 was last written, as (port, status, data).
    pub trap_ctl: u16,
    pub traps: Vec<(u16, u16, u16)>,
    /// Raise the NMI after the instruction that trapped.
    pub trap_nmi: bool,
    /// A trapped write raises it after the next instruction.
    trap_nmi_next: bool,
    /// The frame interrupt (INT1, F7FC bit 2), 60 times a second: set when
    /// a frame starts, cleared when F7FC is read or written. The kernel's
    /// int 5Dh is an IRET; QDOS's /sys/xtm redraws the DOS screen in it.
    pub frame_flag: bool,
    frame_next_at: u64,
    /// F700 bit 3 (`pc_pixel_order`).
    pc_pixels: bool,
    /// Sound (docs/icon2_hardware.md §16): the sample clock's next tick and
    /// its request to DMA channel 0, the DAC (F7E8) and speaker (F7E0 bit
    /// 4) levels, and their changes (cycle, level) not yet rendered.
    /// When the sample clock next ticks, in 1/65536ths of a cycle.
    snd_next_at: u64,
    pub snd_drq: bool,
    /// The PC speaker, once a DOS program has used it.
    pc_speaker: Option<PcSpeaker>,
    /// The sample to play at the next tick of the sample clock.
    snd_latch: Option<u16>,
    dac: f32,
    snd_events: Vec<(u64, f32)>,
    audio_cursor: u64,
    audio_level_at_cursor: f32,
    audio_dc: f32,
    audio_prev: f32,
    /// F722 bit 7: the CGA's memory (B8000-BFFFF) was written since the bit
    /// was last cleared. `/sys/xtm` redraws the DOS screen only when it is set.
    pub cga_dirty: bool,
    /// Debugging: the last trapped accesses (port, read, data, CS:IP).
    pub trap_log: std::collections::VecDeque<(u16, bool, u16, (u16, u16))>,
    pub disk_cmd_pcs: Vec<((u16, u16), u8)>,
    /// The Disk card's AT hard disk (1F0-1F7, 3F6), if one is attached.
    pub atdisk: Option<crate::devices::atdisk::AtDisk>,
    /// The Disk card's serial real-time clock (F040, data back on F042 bit 6).
    pub serial_rtc: crate::devices::serial_rtc::SerialRtc,
}

/// The I/O card's SCSI controller: address / auxiliary status, data, and
/// the DMA data port (80186 DMA channel 1).
pub const SCSI_ADDR: u16 = 0xF000;
pub const SCSI_DATA: u16 = 0xF002;
pub const DMA_PORT: u16 = 0xF080;
/// The I/O card's Z8530: control and data of channel B (the modem port, on
/// which the music programs drive MIDI) and of channel A.
pub const SCC_B_CTL: u16 = 0xF050;
pub const SCC_B_DATA: u16 = 0xF052;
pub const SCC_A_CTL: u16 = 0xF054;
pub const SCC_A_DATA: u16 = 0xF056;
/// The clock of the baud-rate generator, by inference: with it the MIDI
/// driver's settings (`SCC_MIDI.slib`) give MIDI's 31,250 baud.
const SCC_CLOCK: u32 = 6_000_000;
const MIDI_BAUD: u32 = 31_250;
/// Interrupt request (active low on the I/O card) and mask latches.
pub const INT_REQ: u16 = 0xF042;
pub const INT_MASK: u16 = 0xF044;
/// The Disk card's serial clock control (chip select, data, shift clock).
pub const DISK_RTC: u16 = 0xF040;

/// The Disk card's serial clock reads and sets the board's clock.
struct SerialClock<'a> {
    rtc: &'a mut crate::devices::rtc::Msm5832,
    secs: i64,
}

// The serial clock's registers are BCD: the 5.00 kernel shows 20 h stored
// as 14h as 2 pm, and takes year 94 stored as 5Eh for invalid (1980).
fn bcd(v: u32) -> u8 {
    ((v / 10) << 4 | v % 10) as u8
}
fn unbcd(v: u8) -> u32 {
    (v >> 4) as u32 * 10 + (v & 0x0F) as u32
}

impl crate::devices::serial_rtc::Clock for SerialClock<'_> {
    fn get(&mut self) -> [u8; 7] {
        let (y, mo, d, h, mi, s, wd) = self.rtc.fields(self.secs);
        [bcd(s), bcd(mi), bcd(h), bcd(wd + 1), bcd(d), bcd(mo), bcd(y.rem_euclid(100) as u32)]
    }
    fn set(&mut self, r: [u8; 7]) {
        let yy = unbcd(r[6]) as i64;
        let y = if yy >= 70 { 1900 + yy } else { 2000 + yy };
        let h = if r[2] & 0x80 != 0 { unbcd(r[2] & 0x1F) % 12 + if r[2] & 0x20 != 0 { 12 } else { 0 } } else { unbcd(r[2] & 0x3F) };
        self.rtc.set_fields((y, unbcd(r[5]), unbcd(r[4]), h, unbcd(r[1]), unbcd(r[0])), self.secs);
    }
}

/// Which expansion card the ICON2 has; the kernel's probe (docs/icon2_hardware.md
/// §7) tells them apart by F046 and the PC printer port 378h, and the
/// result (sysblock +9Eh bits 0-2) picks its RTC, serial port, interrupt
/// routing and, with the I/O card, the SCSI controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Variant {
    /// Probe result 1: the I/O card (Z8530 serial, WD33C93 SCSI). What a
    /// workstation in a network has unless its NVRAM says otherwise.
    Io,
    /// Probe result 2: the Video card. A bare `Board`'s.
    #[default]
    Video,
    /// Probe result 3: the Disk card (PC FDC, AT disk, serial RTC).
    Disk,
}

/// The board-probe register and the PC printer port the probe writes.
pub const PROBE: u16 = 0xF046;
pub const PC_LPT: u16 = 0x378;

/// The real-time clock's ports.
pub const RTC_ADDR: u16 = 0xF032;
pub const RTC_CTRL: u16 = 0xF034;

/// Keyboard ports (docs/icon2_hardware.md §11).
pub const KBD_STATUS: u16 = 0xF7F0;
pub const KBD_DATA: u16 = 0xF7F2;
/// Sound: F7E0 control (bit 0 the sample clock, bit 4 the speaker), F7E4
/// the clock's period, F7E8 the DAC (a word, by DMA
/// channel 0). docs/icon2_hardware.md §16.
pub const SOUND_CTL: u16 = 0xF7E0;
pub const SOUND_PRESCALE: u16 = 0xF7E2;
pub const SOUND_PERIOD: u16 = 0xF7E4;
pub const SOUND_DAC: u16 = 0xF7E8;
/// A frame: 1/60 s.
const FRAME_CYCLES: u64 = crate::machine::CPU_HZ as u64 / 60;
/// INT1's source register (docs/icon2_hardware.md §5).
pub const INT1_SOURCE: u16 = 0xF7FC;
/// The keyboard sends a byte at most every ~2 ms.
const KBD_GAP: u64 = 15_000;
/// The trackball is still this long after its last packet (80 ms).
const SETTLE: u64 = crate::machine::CPU_HZ as u64 * 8 / 100;
/// `Board::port_log` stops here, or it would grow for as long as the machine runs.
const PORT_LOG_MAX: usize = 1 << 20;
/// ICON2 key numbers (docs/icon2_hardware.md §11).
pub mod keys {
    pub const SHIFT: u8 = 0x2A;
    pub const ENTER: u8 = 0x29;
    pub const BACKSPACE: u8 = 0x0E;
    pub const TAB: u8 = 0x0F;
    pub const SPACE: u8 = 0x38;
    pub const ESC: u8 = 0x44;
    /// The trackball's buttons, which are keys.
    pub const ACTION_LEFT: u8 = 0x49;
    pub const ACTION_RIGHT: u8 = 0x56;
    pub const HELP: u8 = 0x43;
    pub const BREAK: u8 = 0xF0;
}

/// The ICON2 key for an ICON key number (what the front ends send), by
/// pairing the two keyboards' layouts character by character; modifiers
/// and editing keys directly. `None` for keys the ICON2 has no match for.
pub fn from_icon_key(code: u8) -> Option<u8> {
    use crate::devices::keyboard as k;
    match code {
        k::SHIFT => return Some(keys::SHIFT),
        k::CTRL => return Some(0x1D),
        0x2D => return Some(keys::ENTER),
        0x0F => return Some(keys::BACKSPACE),
        0x11 => return Some(keys::TAB),
        0x01 => return Some(keys::ESC),
        0x40 => return Some(keys::SPACE),
        // Paired by the code each gives in release 5.00 (icon1_ws_boot's and
        // icon2_ws_boot's key maps): FBh and FDh are the ACTION keys, F1h and
        // F3h the two unlabelled keys beside them.
        0x45 => return Some(keys::ACTION_LEFT),
        0x52 => return Some(keys::ACTION_RIGHT),
        0x46 => return Some(0x54),
        0x51 => return Some(0x55),
        0x47..=0x50 => return Some(0x4A + (code - 0x47)), // F1-F10
        0x3D | 0x44 => return Some(keys::HELP),
        0x3E => return Some(0x36), // PAUSE
        0x42 => return Some(0x3A), // RUBOUT
        0x41 => return Some(0x37), // ALT
        0x3B => return Some(0x35), // right SHIFT
        0x3F => return Some(0x39), // CAPS LOCK
        0x2F => return Some(0x57), // CURSOR LOCK: Num Lock
        // The keypad types digits on an ICON; the ICON2's moves the cursor
        // until Num Lock is on, so the digits go to the top row.
        0x57..=0x59 => return Some(0x08 + (code - 0x57)), // 7 8 9
        0x5B..=0x5D => return Some(0x05 + (code - 0x5B)), // 4 5 6
        0x5F..=0x61 => return Some(0x02 + (code - 0x5F)), // 1 2 3
        0x63 => return Some(0x0B),                        // 0
        0x65 => return Some(0x33),                        // .
        0x5E => return Some(0x32),                        // ,
        0x5A => return Some(0x0C),                        // -
        0x62 | 0x66 => return Some(0x66),                 // its ENTER
        _ => {}
    }
    (0x21u8..0x7F).find_map(|c| match (k::ascii_to_key(c), key_for(c as char)) {
        (Some((ic, s1)), Some((i2, s2))) if ic == code && s1 == s2 => Some(i2),
        _ => None,
    })
}

/// The key number (and whether Shift is needed) for a typed character.
pub fn key_for(c: char) -> Option<(u8, bool)> {
    const ROWS: [(u8, &str, &str); 5] = [
        (0x02, "1234567890-=", "!@#$%^&*()_+"),
        (0x10, "qwertyuiop[]", "QWERTYUIOP{}"),
        (0x1E, "asdfghjkl;'", "ASDFGHJKL:\""),
        (0x2B, "zxcvbnm,./", "ZXCVBNM<>?"),
        (0x01, "`", "~"),
    ];
    for (first, plain, shifted) in ROWS {
        if let Some(i) = plain.chars().position(|x| x == c) {
            return Some((first + i as u8, false));
        }
        if let Some(i) = shifted.chars().position(|x| x == c) {
            return Some((first + i as u8, true));
        }
    }
    match c {
        '\\' => Some((0x1C, false)),
        '|' => Some((0x1C, true)),
        '\r' | '\n' => Some((keys::ENTER, false)),
        ' ' => Some((keys::SPACE, false)),
        '\t' => Some((keys::TAB, false)),
        '\u{8}' => Some((keys::BACKSPACE, false)),
        '\u{1b}' => Some((keys::ESC, false)),
        _ => None,
    }
}

/// The PC XT scan code for an ICON2 key number, as the keyboard sends it in
/// XT mode (docs/icon2_hardware.md §16): the keys the two layouts share,
/// and the trackball's buttons.
pub fn xt_scan_code(key: u8) -> Option<u8> {
    Some(match key {
        0x01 => 0x29,               // `
        0x02..=0x0D => key,         // 1 to =
        0x0E | 0x0F => key,         // Backspace, Tab
        0x10..=0x1B => key,         // q to ]
        0x1C => 0x2B,               // backslash
        0x1D => 0x1D,               // Ctrl
        0x1E..=0x28 => key,         // a to '
        0x29 => 0x1C,               // Enter
        0x2A => 0x2A,               // left Shift
        0x2B..=0x34 => key + 1,     // z to /
        0x35 => 0x36,               // right Shift
        0x37 => 0x38,               // Alt
        0x38 => 0x39,               // space
        0x39 => 0x3A,               // Caps Lock
        0x44 => 0x01,               // Esc
        0x45 => 0x48,               // up
        0x46 => 0x4B,               // left
        0x47 => 0x50,               // down
        0x48 => 0x4D,               // right
        0x4A..=0x53 => key - 0x0F,  // F1 to F10
        0x57 => 0x45,               // Num Lock
        // The trackball's buttons: xtm's mouse driver takes 58h as the left
        // button (int 33h bit 0) and 57h as the right; without it they are
        // Enter (xtm 0x0941, 0x09BC).
        0x56 => 0x58,
        0x49 => 0x57,
        _ => return None,
    })
}

/// ARCNET ports (docs/icon2_hardware.md §3).
pub const NET_NODE: u16 = 0xF7EC;
pub const NET_STATUS: u16 = 0xF7EE;
pub const NET_COMMAND: u16 = 0xF7EF;
pub const NET_CONTROL: u16 = 0xF7F8;

impl Board {
    pub fn new(rom: Vec<u8>) -> Self {
        assert_eq!(rom.len(), ROM_SIZE, "an ICON2 ROM is 32 KB");
        Self { ram: vec![0; RAM_TOP as usize], rom, arcnet: Com9026::default(), ports: HashMap::new(), port_log: Vec::new(), cycles: 0, node_reg: 0, kbd_queue: Default::default(), kbd_byte: None, kbd_next_at: 0, motion: (0, 0), settle_at: None, motion_rest: (0, 0), keys_down: Vec::new(), kbd_sending: false, kbd_last: 0, kbd_cmd: 0, kbd_xt: false, kbd_raw_left: 0, kbd_sent: Default::default(), rtc: crate::devices::rtc::Msm5832::new(0), rtc_reg: 0, rtc_data: 0, variant: Variant::default(), scsi: Default::default(), scc: Default::default(), midi: Default::default(), fdc: Default::default(), serial_rtc: Default::default(), atdisk: None, last_pc: (0, 0), disk_cmd_pcs: Vec::new(), trap_ctl: 0, traps: Vec::new(), trap_nmi: false, trap_nmi_next: false, frame_flag: false, frame_next_at: 0, pc_pixels: false, snd_next_at: 0, snd_drq: false, pc_speaker: None, snd_latch: None, dac: 0.0, snd_events: Vec::new(), audio_cursor: 0, audio_level_at_cursor: 0.0, audio_dc: 0.0, audio_prev: 0.0, cga_dirty: true, trap_log: Default::default() }
    }
}

/// The ICON2's I/O-trap unit, as release 5.00's `/sys/icon_emul` (ICON
/// programs) and `/sys/xtm` (QDOS's PC) drive it (docs/icon2_hardware.md
/// §15, §16). F720 says what traps: bit 1 turns trapping on (both clear it
/// while they change interrupt vectors), bits 14-15 (C002h, icon_emul) the
/// ICON's F9xx devices and its 80186 control block at FFxx, bit 8 (0102h,
/// xtm) the PC's ports 0000-03FFh and memory writes to some interrupt
/// vectors (`mem_trapped`). F702 bit 1 lets a trapped access raise the NMI
/// (vector 2) after the instruction, F704 bit 1 says one is waiting, and
/// each one is a record at F724 + 6k: port or address, status (bit 7 valid,
/// bit 6 an IN, bit 5 a memory write, bit 4 a byte) and data (a byte at an
/// odd port on the high byte lane). For an IN the CPU reads FFh and the
/// handler puts the answer in the saved AX; a memory write is made. F722
/// reads bit 7 = the CGA's memory was written (see `cga_dirty`); a write
/// clears the trapped accesses if bit 1 is set (icon_emul writes FFFFh, xtm
/// 012Ah) and the CGA bit if bit 7 is. Which ports and addresses trap is
/// inferred from what the two handle [I].
pub const TRAP_CTL: u16 = 0xF720;
pub const TRAP_CLEAR: u16 = 0xF722;
pub const TRAP_NMI_ENABLE: u16 = 0xF702;
pub const TRAP_STATUS: u16 = 0xF704;
pub const TRAP_RECORDS: u16 = 0xF724;
const TRAP_MAX: usize = 8;
const TRAP_STATUS_HI: u16 = TRAP_STATUS + 1;
const TRAP_CTL_HI: u16 = TRAP_CTL + 1;
const TRAP_CLEAR_HI: u16 = TRAP_CLEAR + 1;

impl Board {
    fn trapped(&self, port: u16) -> bool {
        let c = self.trap_ctl;
        if c & 2 == 0 {
            return false;
        }
        if c & 0xC000 != 0 && ((0xF900..=0xF9FF).contains(&port) || port >= 0xFF00) {
            return true;
        }
        // The PC's ports, except those the Disk card answers itself.
        c & 0x0100 != 0
            && port < 0x400
            && !(self.variant == Variant::Disk && matches!(port, 0x1F0..=0x1F7 | 0x2F8..=0x2FF | 0x378..=0x37A | 0x3F0..=0x3F7))
    }

    /// F700 bit 3: the bits of each byte written to the frame buffer are
    /// stored in reverse. That puts the PC's pixel order (leftmost in the
    /// high bits) in the ICON2's (leftmost in the low bits), and also swaps
    /// the two bits of a CGA pixel, which QDOS's /sys/xtm allows for: it
    /// loads CGA colour 1 (cyan) as palette entry 2 and colour 2 (magenta)
    /// as entry 1 (its 0x17D1). It sets the bit only while it copies CGA
    /// memory into the frame buffer.
    fn pc_pixel_order(&self) -> bool {
        self.pc_pixels
    }

    fn from_pc_pixels(&self, addr: u32, v: u8) -> u8 {
        let fb = (self.port16(VIDEO_HEADER) as u32 + 2) * 16;
        if !(fb..fb + 0x12C00).contains(&addr) {
            return v;
        }
        v.reverse_bits()
    }

    /// A memory write that traps, under F720 bit 8: the vectors xtm
    /// follows, int 09h (keyboard), 0Ch (COM1) and 11h, and 0000:0180, the
    /// kernel's pointer to its sysblock, which it puts back. Not their
    /// neighbours: xtm itself writes int 0Ah's and 5Fh's with trapping on.
    fn mem_trapped(&self, addr: u32) -> bool {
        self.trap_ctl & 0x0102 == 0x0102 && matches!(addr, 0x24..=0x27 | 0x30..=0x33 | 0x44..=0x47 | 0x180..=0x18F)
    }

    /// Record a trapped access; `data` already on its byte lanes; `status`
    /// bit 5 a memory write, bit 4 a byte.
    fn trap(&mut self, port: u16, read: bool, data: u16) {
        self.trap_with(port, if read { 0x40 } else { 0 }, data);
    }

    fn trap_with(&mut self, port: u16, status: u16, data: u16) {
        let read = status & 0x40 != 0;
        if self.trap_log.len() == 20000 {
            self.trap_log.pop_front();
        }
        self.trap_log.push_back((port, read, data, self.last_pc));
        // The NMI line goes up with the first record and stays up until F722
        // clears them: an access that joins the queue raises no other NMI.
        let line_was_up = !self.traps.is_empty();
        if self.traps.len() < TRAP_MAX {
            self.traps.push((port, 0x80 | status, data));
        }
        // Not a read, nor a write to memory.
        if status & 0x60 == 0 && matches!(port, 0x42 | 0x43 | 0x61) {
            let v = if port & 1 != 0 && status & 0x10 != 0 { (data >> 8) as u8 } else { data as u8 };
            let now = self.cycles;
            self.pc_speaker.get_or_insert_default().write(port, v, now);
            self.sound_changed();
        }
        if !line_was_up && self.ports.get(&TRAP_NMI_ENABLE).copied().unwrap_or(0) & 2 != 0 {
            // An IN waits for its bus cycle, so its NMI comes right after it. A
            // write is handed to the bus and the CPU goes on: its NMI comes one
            // instruction later. icon_emul counts on that: to answer a read
            // of the trackball's chips it finds the port on the program's
            // stack where it is once the library's `out` has popped BP (its
            // 0x9A7); else the program gets each count a bit out of place.
            if read {
                self.trap_nmi = true;
            } else {
                self.trap_nmi_next = true;
            }
        }
    }

    /// F724–F757: the trapped accesses' records.
    fn trap_record_byte(&self, port: u16) -> u8 {
        let off = (port - TRAP_RECORDS) as usize;
        let (k, field) = (off / 6, off % 6);
        let Some(&(p, status, data)) = self.traps.get(k) else { return 0 };
        let w = [p, status, data][field / 2];
        if field % 2 == 0 { w as u8 } else { (w >> 8) as u8 }
    }
}

impl CpuBus for Board {
    fn io_read16(&mut self, port: u16) -> u16 {
        if self.trapped(port) {
            self.trap(port, true, 0);
            return 0xFFFF;
        }
        if port == 0x1F0 && self.variant == Variant::Disk {
            return self.atdisk.as_mut().map_or(0xFFFF, |d| d.read16());
        }
        self.io_read8(port) as u16 | (self.io_read8(port.wrapping_add(1)) as u16) << 8
    }

    fn io_write16(&mut self, port: u16, val: u16) {
        if self.trapped(port) {
            return self.trap(port, false, val);
        }
        if port == 0x1F0 && self.variant == Variant::Disk {
            if let Some(d) = self.atdisk.as_mut() {
                d.write16(val);
            }
            return;
        }
        if port == SOUND_DAC {
            return self.dac_sample(val);
        }
        self.io_write8(port, val as u8);
        self.io_write8(port.wrapping_add(1), (val >> 8) as u8);
    }

    fn mem_read8(&mut self, addr: u32) -> u8 {
        let addr = addr & 0xF_FFFF;
        match addr {
            a if a < RAM_TOP => self.ram[a as usize],
            a if (ARCNET_RAM..ROM_BASE).contains(&a) => self.arcnet.ram[(a - ARCNET_RAM) as usize],
            a if a >= ROM_BASE => {
                if a as usize == ROM_BASE as usize + ROM_T_MINUS_2 {
                    self.fill_rom_font();
                }
                self.rom[(a - ROM_BASE) as usize]
            }
            _ => 0xFF,
        }
    }

    fn mem_write8(&mut self, addr: u32, mut val: u8) {
        let addr = addr & 0xF_FFFF;
        if self.pc_pixel_order() {
            val = self.from_pc_pixels(addr, val);
        }
        if (0xB8000..0xC0000).contains(&addr) {
            self.cga_dirty = true;
        } else if self.mem_trapped(addr) {
            self.trap_with(addr as u16, 0x30, if addr & 1 != 0 { (val as u16) << 8 } else { val as u16 });
        }
        match addr {
            a if a < RAM_TOP => self.ram[a as usize] = val,
            a if (ARCNET_RAM..ROM_BASE).contains(&a) => self.arcnet.ram[(a - ARCNET_RAM) as usize] = val,
            _ => {}
        }
    }

    fn mem_write16(&mut self, addr: u32, val: u16) {
        let addr = addr & 0xF_FFFF;
        if addr & 1 == 0 && addr < RAM_TOP && self.mem_trapped(addr) && !self.pc_pixel_order() {
            self.trap_with(addr as u16, 0x20, val);
            self.ram[addr as usize] = val as u8;
            self.ram[addr as usize + 1] = (val >> 8) as u8;
            return;
        }
        self.mem_write8(addr, val as u8);
        self.mem_write8((addr + 1) & 0xF_FFFF, (val >> 8) as u8);
    }

    fn io_read8(&mut self, port: u16) -> u8 {
        if self.trapped(port) {
            self.trap_with(port, 0x50, 0);
            return 0xFF;
        }
        match port {
            TRAP_STATUS => return if self.traps.is_empty() { 0 } else { 2 },
            TRAP_STATUS_HI => return 0,
            TRAP_CLEAR => return (self.cga_dirty as u8) << 7,
            TRAP_CLEAR_HI => return 0,
            p if (TRAP_RECORDS..TRAP_RECORDS + 6 * TRAP_MAX as u16).contains(&p) => return self.trap_record_byte(p),
            NET_STATUS => return self.arcnet.read_status(),
            NET_NODE => return self.node_reg,
            // Bit 7 always reads 1: the ICON2's video can show 640 x 240 x 4
            // (ui_mgr and the ROM's fn 0Fh refuse that mode without it).
            VIDEO_MODE => return self.ports.get(&VIDEO_MODE).copied().unwrap_or(0x20) | 0x80,
            0x1F0..=0x1F7 | 0x3F6 if self.variant == Variant::Disk => {
                return self.atdisk.as_mut().map_or(0xFF, |d| d.read8(port));
            }
            0x3F2..=0x3F7 if self.variant == Variant::Disk => return self.fdc.read(port),
            // The Disk card's PC UARTs aren't modelled: absent, not echoing.
            0x2F8..=0x2FF | 0x3F8..=0x3FF if self.variant == Variant::Disk => return 0xFF,
            SCSI_ADDR if self.variant == Variant::Io => return self.scsi.read_address(),
            SCSI_DATA if self.variant == Variant::Io => return self.scsi.read_data(),
            DMA_PORT if self.variant == Variant::Io => return self.scsi.dma_read(),
            SCC_B_CTL if self.variant == Variant::Io => return self.scc.read_control(z8530::B),
            SCC_B_DATA if self.variant == Variant::Io => return self.scc.read_data(z8530::B),
            SCC_A_CTL if self.variant == Variant::Io => return self.scc.read_control(z8530::A),
            SCC_A_DATA if self.variant == Variant::Io => return self.scc.read_data(z8530::A),
            // The Disk card: interrupt requests are active high (none modelled
            // yet) and bit 6 is the serial clock's data line.
            DISK_RTC if self.variant == Variant::Disk => return self.serial_rtc.latch(),
            INT_REQ if self.variant == Variant::Disk => return self.disk_requests(),
            // Requests are active low on the I/O card: bit 2 is the SCSI controller
            // and bit 3 the serial controller.
            INT_REQ if self.variant == Variant::Io => return !((self.scsi.irq() as u8) << 2 | (self.scc.irq() as u8) << 3),
            // The probe: F046 reads FEh/FFh only on the Video-card board, and
            // only the Disk card has a PC printer port that echoes.
            PROBE => return if self.variant == Variant::Video { 0xFF } else { 0x00 },
            PC_LPT => {
                let v = self.ports.get(&PC_LPT).copied().unwrap_or(0xFF);
                return if self.variant == Variant::Disk { v } else { !v };
            }
            RTC_CTRL => {
                let latch = self.ports.get(&RTC_CTRL).copied().unwrap_or(0);
                if latch & 0x10 != 0 {
                    let secs = self.rtc_secs();
                    return (latch & 0xF0) | (self.rtc.read(self.rtc_reg, secs) & 0x0F);
                }
                return latch;
            }
            // INT1's sources: bits 0-1 a keyboard byte, bit 2 a new frame
            // (int 5Dh). Reading takes the frame bit (the kernel's handler
            // only reads); a write acknowledges it too (QDOS's /sys/xtm
            // writes it after its int 5Dh) and is not read back [I].
            INT1_SOURCE => {
                let v = 0xF8 | (std::mem::take(&mut self.frame_flag) as u8) << 2 | if self.kbd_byte.is_some() { 3 } else { 0 };
                return v;
            }
            // Bit 4: a byte is waiting in F7F2.
            KBD_STATUS => return if self.kbd_byte.is_some() { 0x10 } else { 0 },
            KBD_DATA => {
                if let Some(b) = self.kbd_byte.take() {
                    self.kbd_last = b;
                    self.kbd_next_at = self.cycles + KBD_GAP;
                }
                return self.kbd_last;
            }
            _ => {}
        }
        let v = self.ports.get(&port).copied().unwrap_or(0xFF);
        self.log_port(port, v, false);
        v
    }

    fn io_write8(&mut self, port: u16, val: u8) {
        if self.trapped(port) {
            return self.trap_with(port, 0x10, if port & 1 != 0 { (val as u16) << 8 } else { val as u16 });
        }
        match port {
            TRAP_CTL => self.trap_ctl = (self.trap_ctl & 0xFF00) | val as u16,
            TRAP_CTL_HI => {
                self.trap_ctl = (self.trap_ctl & 0x00FF) | (val as u16) << 8;
                if val & 1 == 0 && self.pc_speaker.take().is_some() {
                    self.sound_changed(); // DOS has ended
                }
            }
            INT1_SOURCE => {
                self.frame_flag = false;
                return;
            }
            VIDEO_MODE => self.pc_pixels = val & 8 != 0,
            SOUND_CTL => {
                let before = self.ports.get(&SOUND_CTL).copied().unwrap_or(0);
                self.ports.insert(port, val);
                if val & 1 != 0 && before & 1 == 0 {
                    self.snd_next_at = (self.cycles << 16) + self.sample_period();
                }
                if val & 1 == 0 {
                    self.snd_drq = false;
                    self.snd_latch = None;
                    self.dac = 0.0;
                }
                self.sound_changed();
                return;
            }
            SOUND_DAC => return self.dac_sample((self.ports.get(&(SOUND_DAC + 1)).copied().unwrap_or(0) as u16) << 8 | val as u16),
            p if p == SOUND_DAC + 1 => {
                self.ports.insert(port, val);
                return self.dac_sample((val as u16) << 8);
            }
            TRAP_CLEAR => {
                if val & 2 != 0 {
                    self.traps.clear();
                }
                if val & 0x80 != 0 {
                    self.cga_dirty = false;
                }
            }
            NET_STATUS => return self.arcnet.write_mask(val),
            KBD_STATUS => self.kbd_sending = val & 7 == 7,
            0x1F0..=0x1F7 | 0x3F6 if self.variant == Variant::Disk => {
                if port == 0x1F7 && self.disk_cmd_pcs.len() < 400 {
                    self.disk_cmd_pcs.push((self.last_pc, val));
                    if std::env::var_os("ATTIME").is_some() {
                        eprintln!("disk cmd {val:02X} at t={:.4}", self.cycles as f64 / 7_159_090.0);
                    }
                }
                if let Some(d) = self.atdisk.as_mut() {
                    d.write8(port, val);
                }
                return;
            }
            0x3F2..=0x3F7 if self.variant == Variant::Disk => return self.fdc.write(port, val),
            SCSI_ADDR if self.variant == Variant::Io => return self.scsi.write_address(val),
            SCSI_DATA if self.variant == Variant::Io => return self.scsi.write_data(val),
            DMA_PORT if self.variant == Variant::Io => return self.scsi.dma_write(val),
            SCC_B_CTL if self.variant == Variant::Io => return self.scc.write_control(z8530::B, val),
            SCC_B_DATA if self.variant == Variant::Io => {
                // At any other speed it is a serial port, with nothing on it yet.
                let midi = self.midi_port();
                if let Some(b) = self.scc.write_data(z8530::B, val).filter(|_| midi) {
                    self.midi.send(self.cycles, b);
                }
                return;
            }
            SCC_A_CTL if self.variant == Variant::Io => return self.scc.write_control(z8530::A, val),
            SCC_A_DATA if self.variant == Variant::Io => {
                self.scc.write_data(z8530::A, val);
                return;
            }
            DISK_RTC if self.variant == Variant::Disk => {
                let secs = self.rtc_secs();
                let mut clock = SerialClock { rtc: &mut self.rtc, secs };
                return self.serial_rtc.write(val, &mut clock);
            }
            RTC_ADDR => {
                self.rtc_reg = val & 0x0F;
                self.rtc_data = val >> 4;
            }
            RTC_CTRL => {
                let before = self.ports.get(&RTC_CTRL).copied().unwrap_or(0);
                if val & 0x20 != 0 && before & 0x20 == 0 {
                    let secs = self.rtc_secs();
                    self.rtc.write(self.rtc_reg, self.rtc_data, secs);
                }
            }
            // A byte for the keyboard (after F7F0 = 07h): it answers FAh (ACK),
            // and the two ID bytes after F2h.
            KBD_DATA if self.kbd_sending => {
                self.kbd_sending = false;
                if self.kbd_sent.len() == 32 {
                    self.kbd_sent.pop_front();
                }
                self.kbd_sent.push_back(val);
                if self.kbd_cmd == 0xF0 {
                    self.kbd_xt = val == 1;
                    self.kbd_cmd = 0;
                } else {
                    self.kbd_cmd = val;
                }
                self.kbd_queue.push_front(0xFA);
                if val == 0xF2 {
                    self.kbd_queue.extend([0xAB, 0x83]);
                }
            }
            NET_COMMAND => return self.arcnet.command(val),
            NET_NODE => {
                self.node_reg = val;
                return;
            }
            // Bits 0-1 set run the chip; cleared, they hold it in reset (latching the node ID).
            NET_CONTROL => self.arcnet.set_reset(val & 3 == 0, self.node_reg, self.cycles),
            _ => {}
        }
        self.ports.insert(port, val);
        self.log_port(port, val, true);
    }
}

/// The replacement boot ROM (MIT, written for icon-emu; source in
/// icon2rom/icon2rom.asm). It netboots with the ICON protocol and provides
/// the ROM data table and the low int 5Ch functions.
pub const BUNDLED_ROM: &[u8] = include_bytes!("icon2rom/icon2rom.bin");
/// Where the bundled ROM keeps its 16-word NVRAM image.
pub const ROM_NVRAM_AT: usize = 0x7F60;

/// An ICON2 workstation's NVRAM: node `node` booting from `server` with
/// `card` fitted, laid out as release 5.00's nv_config reads it
/// ([`crate::icon2nv::workstation`]).
pub fn workstation_nvram(node: u8, server: u8, card: Variant) -> [u16; NVRAM_WORDS] {
    crate::icon2nv::workstation(node, server, card)
}

/// The NVRAM words a ROM image carries.
pub fn rom_nvram(rom: &[u8]) -> [u16; NVRAM_WORDS] {
    std::array::from_fn(|i| u16::from_le_bytes([rom[ROM_NVRAM_AT + 2 * i], rom[ROM_NVRAM_AT + 2 * i + 1]]))
}

/// Words in the ICON2 ROM's NVRAM image (the ICON2 kernel reads beyond the
/// ICON's 16: w15 and w16 are its console colours).
pub const NVRAM_WORDS: usize = 32;

/// Where the bundled ROM keeps the keyboard tables release 4.10 reads
/// through `[F000:T−4]` (T = FF40h), and the size the kernel expects.
pub const ROM_KEYTABLES_AT: usize = 0x7800;
pub const KEYTABLES_LEN: usize = 0x5DE;
const ROM_T_MINUS_4: usize = 0x7F3C;

/// Where the bundled ROM keeps its 8x10 font. The 5.00 kernel sets sysblock
/// +72h:+74h, which int 5Ch 46h returns, to F000:`[F000:T-2]`; Helicon's
/// Conduct and music_config, and ICON-LOOK's top_line, add 20h to skip the
/// header and draw with the 256 glyphs after it (the layout of the files in
/// /fonts).
pub const ROM_FONT_AT: usize = 0x6000;
const ROM_T_MINUS_2: usize = 0x7F3E;
const FONT_GLYPHS_LEN: usize = 256 * 10;
/// A font file's header: 8 wide, A00h bytes of glyphs, 10 lines high (the
/// meaning of 18h and 50h, perhaps lines and columns, is a guess).
const FONT_HEADER: [u8; 0x20] = {
    let mut h = [0; 0x20];
    h[3] = 8;
    h[5] = 0x0A;
    h[6] = 0x0A;
    h[9] = 0x18;
    h[11] = 0x50;
    h
};

/// The 4.10.01 kernel's keyboard tables, built from our own key map: 14
/// contiguous sub-tables whose sizes the kernel's dev admin knows (18h, then
/// 6Ah x 5, D0h, 68h, 6Ah x 5). P0 = special keys (`{key, type, mask,
/// action}`; Alt 37h is type 2 action 2), P1 = per-key flags (08h repeat,
/// 04h Caps Lock shifts), then one byte per key number (FFh = nothing):
/// P2 Alt/break, P3 normal, P4 shift, P5 ctrl, P6/P7 compose pairs, P8
/// break codes, P9-P13 the normal/shift/ctrl tables of the other tty
/// modes. Shift, Ctrl, Caps and Num Lock are handled in the kernel itself.
/// Release 5.00 does not read these. Format: docs/icon2_hardware.md §11.
pub fn keyboard_tables() -> [u8; KEYTABLES_LEN] {
    const P: [usize; 14] = [0, 0x18, 0x82, 0xEC, 0x156, 0x1C0, 0x22A, 0x2FA, 0x362, 0x3CC, 0x436, 0x4A0, 0x50A, 0x574];
    let mut t = [0xFFu8; KEYTABLES_LEN];
    t[..0x18].fill(0);
    t[0..4].copy_from_slice(&[0x37, 0x02, 0x00, 0x02]); // Alt
    for e in 1..6 {
        t[e * 4] = 0xFF;
    }
    t[P[1]..P[2]].fill(0x08); // every key repeats
    t[P[7]..P[8]].fill(0x00); // no compose results
    let mut set = |tables: &[usize], key: u8, c: u8| {
        for &p in tables {
            t[P[p] + key as usize] = c;
        }
    };
    for c in 0x20u8..0x7F {
        if let Some((k, shifted)) = key_for(c as char) {
            if k >= 0x6A {
                continue;
            }
            set(if shifted { &[4, 10, 12] } else { &[3, 9, 11] }, k, c);
            if c.is_ascii_lowercase() {
                set(&[5, 13], k, c & 0x1F);
            }
        }
    }
    for (k, c) in [(keys::ENTER, 0x0D), (keys::BACKSPACE, 0x08), (keys::TAB, 0x09), (keys::ESC, 0x1B), (keys::SPACE, 0x20)] {
        set(&[3, 4, 9, 10, 11, 12], k, c);
    }
    for c in b'a'..=b'z' {
        if let Some((k, _)) = key_for(c as char) {
            t[P[1] + k as usize] = 0x0C; // repeat, and Caps Lock shifts letters
        }
    }
    t
}

/// The bundled ROM with `nvram` in place, the 4.10 keyboard tables, and a
/// font that is blank until the kernel's is copied in.
pub fn rom_with_nvram(nvram: [u16; NVRAM_WORDS]) -> Vec<u8> {
    let mut rom = BUNDLED_ROM.to_vec();
    rom[ROM_KEYTABLES_AT..ROM_KEYTABLES_AT + KEYTABLES_LEN].copy_from_slice(&keyboard_tables());
    let at = (0x8000 + ROM_KEYTABLES_AT) as u16; // F000-relative offset
    rom[ROM_T_MINUS_4..ROM_T_MINUS_4 + 2].copy_from_slice(&at.to_le_bytes());
    rom[ROM_FONT_AT..][..FONT_HEADER.len()].copy_from_slice(&FONT_HEADER);
    rom[ROM_FONT_AT + FONT_HEADER.len()..][..FONT_GLYPHS_LEN].fill(0);
    rom[ROM_T_MINUS_2..ROM_T_MINUS_2 + 2].copy_from_slice(&((0x8000 + ROM_FONT_AT) as u16).to_le_bytes());
    for (i, w) in nvram.iter().enumerate() {
        rom[ROM_NVRAM_AT + 2 * i..ROM_NVRAM_AT + 2 * i + 2].copy_from_slice(&w.to_le_bytes());
    }
    rom
}

/// Video registers (docs/icon2_hardware.md §11).
pub const VIDEO_MODE: u16 = 0xF700;
pub const VIDEO_HEADER: u16 = 0xF708;
/// The screen is 640 x 240; 320-pixel modes are doubled horizontally.
pub const SCREEN_W: usize = 640;
pub const SCREEN_H: usize = 240;

/// A 640 x 240 frame as a PPM at 640 x 480, each line shown twice: the
/// monitor's 4:3 picture, as the app windows show it.
pub fn ppm_line_doubled(rgba: &[u8]) -> Vec<u8> {
    let mut ppm = format!("P6\n{SCREEN_W} {}\n255\n", SCREEN_H * 2).into_bytes();
    for line in rgba.chunks(SCREEN_W * 4) {
        let rgb: Vec<u8> = line.chunks(4).flat_map(|p| p[..3].to_vec()).collect();
        ppm.extend_from_slice(&rgb);
        ppm.extend_from_slice(&rgb);
    }
    ppm
}

/// The PC speaker, as a DOS program under QDOS drives it: the PIT's channel
/// 2 (ports 42h and 43h) and port 61h, whose accesses trap. QDOS's xtm plays
/// it on the ICON2's own sound hardware, and not well: nothing below 73 Hz,
/// the tone starts afresh at every change of pitch, and it stops while xtm
/// copies the DOS screen (docs/icon2_hardware.md §16). icon-emu plays what
/// the program asked for instead, while xtm's trapping is on.
#[derive(Default)]
struct PcSpeaker {
    /// Port 61h: bit 0 the PIT's gate, bit 1 the speaker.
    port61: u8,
    /// The divisor's low byte, waiting for the high one.
    low: Option<u8>,
    /// 0 until one is loaded.
    divisor: u32,
    /// The PIT's output, and when it next changes.
    out: bool,
    next_at: u64,
}

impl PcSpeaker {
    /// CPU clocks of half a period: the PIT's clock is the CPU's / 6.
    /// None: not counting, or too high to hear.
    fn half(&self) -> Option<u64> {
        (self.port61 & 1 != 0 && self.divisor >= 60).then_some(self.divisor as u64 * 3)
    }

    fn write(&mut self, port: u16, v: u8, now: u64) {
        let was_counting = self.half().is_some();
        match port {
            0x61 => self.port61 = v,
            0x43 if v >> 6 == 2 => (self.low, self.divisor, self.out) = (None, 0, true),
            0x42 => match self.low.take() {
                None => self.low = Some(v),
                // While it counts, a new divisor waits for the next change.
                Some(l) => self.divisor = match (v as u32) << 8 | l as u32 {
                    0 => 0x10000,
                    d => d,
                },
            },
            _ => {}
        }
        match self.half() {
            Some(h) if !was_counting => (self.out, self.next_at) = (true, now + h),
            None => self.out = true,
            _ => {}
        }
    }

    fn level(&self) -> f32 {
        if self.port61 & 2 != 0 && self.out { 0.5 } else { -0.5 }
    }
}

impl Board {
    /// Set the clock to the host's time (Unix seconds, local wall-clock time).
    pub fn set_clock(&mut self, host_time: i64) {
        self.rtc = crate::devices::rtc::Msm5832::new(host_time);
    }

    fn rtc_secs(&self) -> i64 {
        (self.cycles / crate::machine::CPU_HZ as u64) as i64
    }

    /// An ICON key event (key number, bit 7 = release), as the front ends
    /// send them: pressed and released through `from_icon_key`.
    ///
    /// An arrow arrives as the ICON has it, a keypad key with SHIFT held, and
    /// becomes the ICON2's own arrow. The ICON's lock keys report their state
    /// (press = locked, release = unlocked); the ICON2's are ordinary keys
    /// the kernel toggles, so each report is a tap.
    pub fn icon_key(&mut self, code: u8) {
        let (icon, up) = (code & 0x7F, code & 0x80 != 0);
        if matches!(icon, 0x2F | 0x3F) {
            if let Some(k) = from_icon_key(icon) {
                self.flush_motion();
                self.tap(k);
            }
            return;
        }
        if up {
            // Let go of what its press became, whatever SHIFT does now.
            if let Some(i) = self.keys_down.iter().position(|&(i, _)| i == icon) {
                let (_, k) = self.keys_down.swap_remove(i);
                self.flush_motion();
                self.kbd_queue.extend([keys::BREAK, k]);
            }
            return;
        }
        let shift = self.keys_down.iter().any(|&(i, _)| i == 0x30 || i == 0x3B);
        let key = match icon {
            0x5C if shift => Some(0x45), // up
            0x5F if shift => Some(0x46), // left
            0x60 if shift => Some(0x47), // down
            0x61 if shift => Some(0x48), // right
            _ => from_icon_key(icon),
        };
        if let Some(k) = key {
            if !self.keys_down.iter().any(|&(i, _)| i == icon) {
                self.keys_down.push((icon, k));
                self.flush_motion();
                self.kbd_queue.push_back(k);
            }
        }
    }

    fn log_port(&mut self, port: u16, val: u8, write: bool) {
        if self.port_log.len() < PORT_LOG_MAX {
            self.port_log.push((port, val, write));
        }
    }

    /// Press and release a key (key number).
    pub fn tap(&mut self, key: u8) {
        self.kbd_queue.extend([key, keys::BREAK, key]);
    }

    /// Move the trackball by (a, b) counts: packets `Fn a b` on the
    /// keyboard line, F1 = +a +b, F2 = +a -b, F3 = -a -b, F4 = -a +b, each
    /// magnitude at most 127 per packet. The kernel adds a to sysblock +82h
    /// and b to +80h.
    ///
    /// While earlier bytes wait, more movement is added up and goes as one
    /// packet when the line is free: the line carries a byte every 2 ms, and
    /// a packet for each report of a fast mouse would leave the pointer, and
    /// the clicks after it, further and further behind.
    pub fn trackball_raw(&mut self, a: i32, b: i32) {
        self.motion = (self.motion.0 + a, self.motion.1 + b);
        if self.kbd_queue.is_empty() {
            self.flush_motion();
        }
    }

    /// Host mouse movement (+x right, +y down). ICON-LOOK moves its pointer
    /// 0.4 pixels across and 0.3 lines down a count; scaled so that it keeps
    /// up with the host's pointer at the window's usual 960 x 720, and the
    /// same in every direction. DOS programs under QDOS scale for themselves.
    pub fn host_motion(&mut self, dx: i32, dy: i32) {
        if self.kbd_xt {
            return self.trackball_raw(dx, -dy);
        }
        // 5/3 and 10/9 counts a host count, over 9: 0.4 pixels are 0.6 points
        // there, 0.3 lines are 0.9.
        let (x, y) = (self.motion_rest.0 + dx * 15, self.motion_rest.1 - dy * 10);
        self.motion_rest = (x % 9, y % 9);
        self.trackball_raw(x / 9, y / 9);
    }

    /// Queue the movement added up so far (before a key, to keep their order).
    fn flush_motion(&mut self) {
        let (mut a, mut b) = std::mem::take(&mut self.motion);
        if (a, b) != (0, 0) {
            self.settle_at = Some(self.cycles + SETTLE);
        }
        while a != 0 || b != 0 {
            let (sa, sb) = (a.clamp(-127, 127), b.clamp(-127, 127));
            let code = match (sa >= 0, sb >= 0) {
                (true, true) => 0xF1,
                (true, false) => 0xF2,
                (false, false) => 0xF3,
                (false, true) => 0xF4,
            };
            self.kbd_queue.extend([code, sa.unsigned_abs() as u8, sb.unsigned_abs() as u8]);
            a -= sa;
            b -= sb;
        }
    }

    /// Type text as key presses (Shift where needed); unknown characters are skipped.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            match key_for(c) {
                Some((k, true)) => self.kbd_queue.extend([keys::SHIFT, k, keys::BREAK, k, keys::BREAK, keys::SHIFT]),
                Some((k, false)) => self.tap(k),
                None => {}
            }
        }
    }

    /// Move the next keyboard byte into F7F2 once the last one was read.
    fn service_keyboard(&mut self) {
        if self.kbd_byte.is_none() && self.cycles >= self.kbd_next_at {
            if self.kbd_queue.is_empty() && self.motion != (0, 0) {
                self.flush_motion();
            }
            // /sys/tball_mgr misses the kernel's event for a packet that comes
            // while it is still drawing, and the pointer then stops short
            // until the next one. A trackball rolls to a stop, with packets
            // all the way; a mouse just stops. So one empty packet follows.
            if self.kbd_queue.is_empty() && self.settle_at.is_some_and(|t| self.cycles >= t) {
                self.settle_at = None;
                if !self.kbd_xt {
                    self.kbd_queue.extend([0xF1, 0, 0]);
                }
            }
            while let Some(b) = self.kbd_queue.pop_front() {
                if !self.kbd_xt || b == 0xFA {
                    self.kbd_byte = Some(b);
                    break;
                }
                // XT mode: key numbers become scan codes (a release sets bit
                // 7); keys with no XT code are dropped. Trackball packets
                // (F1h-F4h and two counts) come through as they are: xtm
                // reads them itself (its 0x06DC).
                if self.kbd_raw_left > 0 {
                    self.kbd_raw_left -= 1;
                    self.kbd_byte = Some(b);
                    break;
                }
                match b {
                    keys::BREAK => {
                        if let Some(c) = self.kbd_queue.pop_front().and_then(xt_scan_code) {
                            self.kbd_byte = Some(c | 0x80);
                            break;
                        }
                    }
                    0xF1..=0xF4 => {
                        self.kbd_raw_left = 2;
                        self.kbd_byte = Some(b);
                        break;
                    }
                    k => {
                        if let Some(c) = xt_scan_code(k) {
                            self.kbd_byte = Some(c);
                            break;
                        }
                    }
                }
            }
        }
    }

    /// The I/O card's modem port is set to MIDI's speed.
    fn midi_port(&self) -> bool {
        self.variant == Variant::Io && self.scc.ch[z8530::B].baud(SCC_CLOCK) == Some(MIDI_BAUD)
    }

    /// Bytes from the host's MIDI keyboard. It is there with the I/O card,
    /// as the synthesizer is.
    pub fn midi_in(&mut self, bytes: &[u8]) {
        if self.variant != Variant::Io {
            return;
        }
        for &b in bytes {
            if let Some(m) = self.midi.keyboard(self.cycles, b).filter(|_| self.midi_port()) {
                m.bytes().iter().for_each(|&b| self.scc.receive(z8530::B, b));
            }
        }
    }

    /// INT3 on the I/O card: the SCSI controller interrupts while F044 bit 2
    /// (its mask) is clear, the serial controller while bit 3 is.
    fn int3(&self) -> bool {
        let mask = self.ports.get(&INT_MASK).copied().unwrap_or(0xFF);
        match self.variant {
            Variant::Io => self.scsi.irq() && mask & 0x04 == 0 || self.scc.irq() && mask & 0x08 == 0,
            // Active-high requests, bit 0 = the AT disk (kernel CEEE:8F09).
            Variant::Disk => self.disk_requests() & !mask & 0x1F != 0,
            Variant::Video => false,
        }
    }

    /// F042 on the Disk card: interrupt requests (active high; bit 0 = the AT
    /// disk, int 66h; bit 1 = the floppy controller, int 54h) and the serial
    /// clock's data on bit 6.
    fn disk_requests(&self) -> u8 {
        let disk = self.atdisk.as_ref().is_some_and(|d| d.irq()) as u8;
        disk | (self.fdc.irq() as u8) << 1 | (self.serial_rtc.data as u8) << 6
    }

    /// Attach an AT hard disk image to the Disk card (heads and sectors per
    /// track as the drive reports them).
    pub fn attach_at_disk(&mut self, data: Vec<u8>, heads: u8, sectors: u8) {
        self.atdisk = Some(crate::devices::atdisk::AtDisk::new(data, heads, sectors));
    }

    /// Attach a disk image as SCSI target `id` (the I/O card's bus).
    pub fn attach_scsi_disk(&mut self, id: usize, data: Vec<u8>) {
        self.scsi.targets[id & 7] = Some(crate::devices::wd33c93::ScsiDisk::new(data));
    }

    /// Fit an expansion card, in the board and in the NVRAM (card code in w0
    /// bits 12-15, its ports in w1: [`crate::icon2nv::set_card`]). With the
    /// I/O card that says SCSI is installed, which `/sys/scsi_admin` checks
    /// (scsi_admin 0x12B-0x155).
    pub fn set_variant(&mut self, v: Variant) {
        self.variant = v;
        let mut w = rom_nvram(&self.rom);
        crate::icon2nv::set_card(&mut w, v);
        for (i, x) in w.iter().enumerate() {
            self.rom[ROM_NVRAM_AT + 2 * i..ROM_NVRAM_AT + 2 * i + 2].copy_from_slice(&x.to_le_bytes());
        }
    }

    /// Put a CD-ROM drive holding an ISO image at SCSI ID `id` (I/O card).
    pub fn attach_scsi_cdrom(&mut self, id: usize, iso: Vec<u8>) {
        self.scsi.targets[id & 7] = Some(crate::devices::wd33c93::ScsiDisk::cdrom(iso));
    }

    /// INT1: a keyboard byte is waiting.
    fn int1(&self) -> bool {
        self.kbd_byte.is_some() || self.frame_flag
    }

    /// CPU cycles between samples, in 1/65536ths: the 20 MHz sound clock
    /// divided by F7E2 + 1 and by F7E4 + 1, as release 5.00's sound_admin
    /// sets them (19 and 82 for its 12000 samples a second).
    fn sample_period(&self) -> u64 {
        let by = |p: u16| self.ports.get(&p).copied().unwrap_or(0) as u64 + 1;
        ((by(SOUND_PRESCALE) * by(SOUND_PERIOD) * crate::machine::CPU_HZ as u64) << 16) / 20_000_000
    }

    /// The sample clock: while F7E0 bit 0 is set, it asks DMA channel 0
    /// for the next sample.
    fn service_sound(&mut self) {
        while let Some(p) = &mut self.pc_speaker {
            let Some(half) = p.half().filter(|_| self.cycles >= p.next_at) else { break };
            let at = p.next_at;
            p.out = !p.out;
            p.next_at += half;
            self.sound_changed_at(at);
        }
        if self.ports.get(&SOUND_CTL).copied().unwrap_or(0) & 1 == 0 || self.cycles < self.snd_next_at >> 16 {
            return;
        }
        let period = self.sample_period();
        // One instruction (a long REP MOVS) can take several samples' time.
        while self.cycles >= self.snd_next_at >> 16 {
            // The sample that came since the last tick plays now.
            if let Some(w) = self.snd_latch.take() {
                self.dac = w as i16 as f32 / 32768.0;
                self.sound_changed_at(self.snd_next_at >> 16);
            }
            self.snd_drq = true;
            self.snd_next_at += period;
        }
    }

    /// A word for the DAC: signed, full scale 8000h. With the sample clock
    /// running it plays at the next tick, so the samples stay evenly spaced.
    fn dac_sample(&mut self, w: u16) {
        self.snd_drq = false;
        if self.ports.get(&SOUND_CTL).copied().unwrap_or(0) & 1 != 0 {
            self.snd_latch = Some(w);
            return;
        }
        self.dac = w as i16 as f32 / 32768.0;
        self.sound_changed();
    }

    fn sound_level(&self) -> f32 {
        if let Some(p) = &self.pc_speaker {
            return p.level();
        }
        let spk = if self.ports.get(&SOUND_CTL).copied().unwrap_or(0) & 0x10 != 0 { 0.5 } else { -0.5 };
        self.dac + spk
    }

    fn sound_changed(&mut self) {
        self.sound_changed_at(self.cycles);
    }

    fn sound_changed_at(&mut self, at: u64) {
        if self.snd_events.len() < 1 << 18 {
            let l = self.sound_level();
            self.snd_events.push((at, l));
        }
    }

    /// The sound since the last call (or since `audio_restart`) as mono
    /// samples at `rate` Hz: the DAC plus the speaker, box-filtered, DC
    /// removed, as the ICON's speaker (`Machine::take_audio`), and the MIDI
    /// synthesizer.
    pub fn take_audio(&mut self, rate: u32) -> Vec<f32> {
        let per = crate::machine::CPU_HZ as f64 / rate as f64;
        let n = ((self.cycles.saturating_sub(self.audio_cursor)) as f64 / per) as usize;
        let mut out = Vec::with_capacity(n);
        let mut events = std::mem::take(&mut self.snd_events).into_iter().peekable();
        while events.peek().is_some_and(|&(c, _)| (c as f64) < self.audio_cursor as f64) {
            events.next();
        }
        let mut level = self.audio_level_at_cursor;
        for i in 0..n {
            let start = self.audio_cursor as f64 + i as f64 * per;
            let end = start + per;
            let (mut sum, mut t) = (0.0, start);
            while let Some(&(c, l)) = events.peek() {
                let c = c as f64;
                if c >= end {
                    break;
                }
                sum += level as f64 * (c.max(t) - t);
                t = c.max(t);
                level = l;
                events.next();
            }
            sum += level as f64 * (end - t);
            let x = (sum / per) as f32;
            let y = x - self.audio_prev + 0.995 * self.audio_dc;
            self.audio_prev = x;
            self.audio_dc = y;
            out.push(y * 0.25);
        }
        self.midi.mix(&mut out, self.audio_cursor as f64, per, rate);
        self.audio_level_at_cursor = level;
        self.audio_cursor += (n as f64 * per) as u64;
        self.snd_events = events.collect();
        out
    }

    /// Forget the sound so far: the next `take_audio` starts now.
    pub fn audio_restart(&mut self) {
        self.snd_events.clear();
        self.midi.restart();
        self.audio_cursor = self.cycles;
        self.audio_level_at_cursor = self.sound_level();
        // From rest at this level: no pop.
        (self.audio_prev, self.audio_dc) = (self.audio_level_at_cursor, 0.0);
    }

    /// Start a frame every 1/60 s: the frame interrupt.
    fn service_frame(&mut self) {
        if self.cycles >= self.frame_next_at {
            self.frame_next_at = self.cycles + FRAME_CYCLES;
            self.frame_flag = true;
        }
    }

    /// Where the kernel's 8x10 console font is in RAM: 256 glyphs of 10 bytes,
    /// bottom row first, found by its 'H'.
    fn kernel_font(&self) -> Option<usize> {
        const H: [u8; 10] = [0x00, 0x00, 0x44, 0x44, 0x44, 0x7C, 0x44, 0x44, 0x44, 0x00];
        self.ram.windows(10).enumerate().filter(|(_, w)| *w == H).find_map(|(p, _)| {
            let base = p.checked_sub(b'H' as usize * 10)?;
            let blank = self.ram.get(base + 0x20 * 10..base + 0x21 * 10)?.iter().all(|&b| b == 0);
            let has_letters = (b'A'..=b'Z').filter(|&c| self.ram.get(base + c as usize * 10..base + c as usize * 10 + 10).is_some_and(|g| g.iter().any(|&b| b != 0))).count() == 26;
            (blank && has_letters).then_some(base)
        })
    }

    /// The bundled ROM has no font of its own, so it offers the running
    /// kernel's: copied in when `[F000:T-2]`, the ROM font's address, is read
    /// (the 5.00 kernel does so once, as it starts). See [`ROM_FONT_AT`].
    fn fill_rom_font(&mut self) {
        let at = ((0x8000 + ROM_FONT_AT) as u16).to_le_bytes();
        if self.rom[ROM_T_MINUS_2..ROM_T_MINUS_2 + 2] != at {
            return; // another ROM, with its own font
        }
        if let Some(glyphs) = self.kernel_font().and_then(|f| self.ram.get(f..f + FONT_GLYPHS_LEN)) {
            self.rom[ROM_FONT_AT + FONT_HEADER.len()..][..FONT_GLYPHS_LEN].copy_from_slice(glyphs);
        }
    }

    /// The text console (mode 0) decoded back into characters, as
    /// `icon-ci screen` reads an ICON's; empty in the graphics modes or
    /// before the kernel's console font is in RAM. The font is the kernel's
    /// table of 8x10 glyphs (bottom row first, from character 0), found by
    /// its 'H'.
    pub fn screen_text(&self) -> String {
        if self.ports.get(&VIDEO_MODE).copied().unwrap_or(0x20) & 7 != 0 {
            return String::new();
        }
        let Some(font) = self.kernel_font() else { return String::new() };
        let glyph = |c: u8| -> [u8; 10] { std::array::from_fn(|k| self.ram[font + c as usize * 10 + 9 - k]) };
        let base = (self.port16(VIDEO_HEADER) as usize + 2) * 16;
        crate::machine::decode_console(&self.ram, base, &[&glyph])
    }

    fn port16(&self, p: u16) -> u16 {
        u16::from_le_bytes([self.ports.get(&p).copied().unwrap_or(0xFF), self.ports.get(&(p + 1)).copied().unwrap_or(0xFF)])
    }

    /// `render_rgba` with Math Maze's and iPaint II's corrected colours.
    pub fn render_corrected(&self) -> Vec<u8> {
        let mut rgba = self.render_rgba();
        if let Some(s) = self.four_colour_screen() {
            crate::recolour::redraw(&mut rgba, &s, &mut None);
        }
        rgba
    }

    /// The screen for `recolour`, in the 320 x 240 x 4 mode with four of the
    /// ICON's own colours.
    pub(crate) fn four_colour_screen(&self) -> Option<crate::recolour::Screen<'_>> {
        if self.ports.get(&VIDEO_MODE).copied().unwrap_or(0x20) & 0x27 != 0x24 {
            return None;
        }
        let header = self.port16(VIDEO_HEADER) as usize * 16;
        let mut colours = [0; 4];
        for (i, n) in colours.iter_mut().enumerate() {
            let w = self.ram.get(header + 2 * i..header + 2 * i + 2)?;
            let w = u16::from_le_bytes([w[0], w[1]]);
            let rgb = (w >> 4 & 15) << 8 | (w >> 8 & 15) << 4 | w >> 12;
            *n = crate::recolour::COLOURS.iter().position(|c| *c == rgb)? as u8;
        }
        Some(crate::recolour::Screen { colours, lines: self.ram.get(header + 32..header + 32 + 80 * 240)?, ram: &self.ram })
    }

    /// The screen as 640 x 240 RGBA. F700 bits 0-2 pick the mode and bit 5
    /// enables the picture; the 16-word palette (`0xBGR0`) is at F708:0000
    /// and the frame buffer follows it at (F708 + 2) * 16. Modes: 0 =
    /// 640x240x1, 1 = 640x240x2, 2 = 640x240x4, 4 = 320x240x2, 5 =
    /// 320x240x4, all packed with the leftmost pixel in the low bits [I].
    pub fn render_rgba(&self) -> Vec<u8> {
        let mut out = vec![0u8; SCREEN_W * SCREEN_H * 4];
        let mode = self.ports.get(&VIDEO_MODE).copied().unwrap_or(0x20);
        let seg = self.port16(VIDEO_HEADER) as usize;
        let read = |a: usize| self.ram.get(a & 0xF_FFFF).copied().unwrap_or(0);
        let palette: Vec<[u8; 3]> = (0..16)
            .map(|i| {
                let w = u16::from_le_bytes([read(seg * 16 + 2 * i), read(seg * 16 + 2 * i + 1)]);
                [((w >> 4) & 15) as u8 * 17, ((w >> 8) & 15) as u8 * 17, ((w >> 12) & 15) as u8 * 17]
            })
            .collect();
        let fb = (seg + 2) * 16;
        let (bpp, width, line) = match mode & 7 {
            0 => (1, 640, 80),
            1 => (2, 640, 160),
            2 => (4, 640, 320),
            4 => (2, 320, 80),
            5 => (4, 320, 160),
            _ => return out,
        };
        for y in 0..SCREEN_H {
            for x in 0..SCREEN_W {
                let px = x * width / SCREEN_W;
                let bit = px * bpp;
                let v = (read(fb + y * line + bit / 8) >> (bit % 8)) & ((1 << bpp) - 1);
                let c = if mode & 0x20 == 0 { [0; 3] } else { palette[v as usize] };
                out[(y * SCREEN_W + x) * 4..][..4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        out
    }
}

/// An ICON2: the CPU and its board.
pub struct Icon2 {
    pub cpu: I80186,
    pub board: Board,
    /// Registers at the first jump from the ROM into RAM: the hand-off to
    /// the loaded kernel.
    pub boot_entry: Option<crate::cpu::Regs>,
    /// Debugging: linear addresses to watch, and the registers each time
    /// the CPU reaches one (cycle, address, registers).
    pub watch: Vec<u32>,
    pub watch_log: Vec<(u64, u32, crate::cpu::Regs)>,
    /// Debugging: when set, the last instructions' addresses (CS:IP), newest last.
    pub trace: Option<std::collections::VecDeque<(u16, u16)>>,
    /// Debugging: a RAM word to watch for writes, its last value, and each
    /// change as (cycles, CS:IP of the instruction, new value).
    pub watch_write: Option<(u32, u16, Vec<(u64, u16, u16, u16)>)>,
    /// Debugging: when set, how many instructions ran at each CS (by CS:IP
    /// rounded to 16 bytes), to see where a stuck program spins.
    pub profile: Option<std::collections::HashMap<(u16, u16), u64>>,
}

impl Icon2 {
    pub fn new(rom: Vec<u8>) -> Self {
        let mut cpu = I80186::default();
        cpu.reset();
        Self { cpu, board: Board::new(rom), boot_entry: None, watch: Vec::new(), watch_log: Vec::new(), trace: None, watch_write: None, profile: None }
    }

    /// One instruction; returns its clocks.
    pub fn step(&mut self) -> u32 {
        let pc = self.cpu.pc();
        if !self.watch.is_empty() && self.watch.contains(&pc) && self.watch_log.len() < 100_000 {
            self.watch_log.push((self.board.cycles, pc, self.cpu.regs()));
        }
        let before = self.cpu.regs();
        if let Some(p) = self.profile.as_mut() {
            *p.entry((before.cs, before.ip & !15)).or_default() += 1;
        }
        if let Some(t) = self.trace.as_mut() {
            if t.len() == 400 {
                t.pop_front();
            }
            let r = self.cpu.regs();
            t.push_back((r.cs, r.ip));
        }
        let from_rom = pc >= ROM_BASE;
        self.board.last_pc = (before.cs, before.ip);
        let late = std::mem::take(&mut self.board.trap_nmi_next);
        let c = self.cpu.step(&mut self.board);
        if std::mem::take(&mut self.board.trap_nmi) || late {
            self.cpu.set_nmi(true);
            self.cpu.set_nmi(false);
        }
        if from_rom && self.boot_entry.is_none() && self.cpu.pc() < RAM_TOP {
            self.boot_entry = Some(self.cpu.regs());
        }
        self.board.cycles += c as u64;
        if let Some(d) = self.board.atdisk.as_mut() {
            d.tick(c);
        }
        if let Some((addr, last, log)) = self.watch_write.as_mut() {
            let a = *addr as usize;
            let v = u16::from_le_bytes([self.board.ram[a], self.board.ram[a + 1]]);
            if v != *last && log.len() < 1000 {
                log.push((self.board.cycles, before.cs, before.ip, v));
                *last = v;
            }
        }
        self.board.arcnet.tick(self.board.cycles);
        self.board.service_keyboard();
        self.board.service_frame();
        self.board.service_sound();
        self.cpu.set_drq(0, self.board.snd_drq);
        self.cpu.set_int_line(1, self.board.int1());
        self.cpu.set_int_line(2, self.board.arcnet.irq());
        match self.board.variant {
            Variant::Io => {
                self.cpu.set_int_line(3, self.board.int3());
                self.cpu.set_drq(1, self.board.scsi.drq());
            }
            Variant::Disk => self.cpu.set_int_line(3, self.board.int3()),
            Variant::Video => {}
        }
        c
    }

    /// Run for at least `cycles` CPU clocks.
    pub fn run(&mut self, cycles: u64) {
        self.run_until(self.board.cycles + cycles);
    }

    /// Run until the clock (`board.cycles`) reaches `end`. The last
    /// instruction may take it a little past; not at all if it is there.
    pub fn run_until(&mut self, end: u64) {
        while self.board.cycles < end {
            self.step();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ROM whose reset vector jumps to `code` at F800:0000.
    fn rom_with(code: &[u8]) -> Vec<u8> {
        let mut rom = vec![0xFF; ROM_SIZE];
        rom[..code.len()].copy_from_slice(code);
        rom[0x7FF0..0x7FF5].copy_from_slice(&[0xEA, 0x00, 0x00, 0x00, 0xF8]); // jmp F800:0000
        rom
    }

    /// The 5.00 kernel reads `[F000:T-2]` for the ROM's font; Conduct draws
    /// its text with it.
    #[test]
    fn the_rom_offers_the_kernels_font() {
        let mut b = Board::new(rom_with_nvram([0; NVRAM_WORDS]));
        // A font off the paragraph boundary, with a kernel's 'H' and capitals.
        let font = 0x2_1B87;
        for c in b'!'..=b'z' {
            b.ram[font + c as usize * 10 + 3] = c;
        }
        let h = [0x00, 0x00, 0x44, 0x44, 0x44, 0x7C, 0x44, 0x44, 0x44, 0x00];
        b.ram[font + b'H' as usize * 10..][..10].copy_from_slice(&h);
        let t = b.mem_read16(0xF_FFE2) as u32;
        let at = 0xF_0000 + b.mem_read16(0xF_0000 + t - 2) as u32;
        assert_eq!((b.mem_read8(at + 3), b.mem_read8(at + 6)), (8, 10), "a font file's header");
        for c in 0..256u32 {
            for k in 0..10 {
                assert_eq!(b.mem_read8(at + 0x20 + c * 10 + k), b.ram[font + (c * 10 + k) as usize], "glyph {c:02X} line {k}");
            }
        }
        // Another ROM's table is left alone.
        let mut b = Board::new(rom_with(&[]));
        assert_eq!(b.mem_read16(0xF_8000 + ROM_T_MINUS_2 as u32), 0xFFFF);
    }

    /// The trap unit as /sys/icon_emul drives it: an ICON program's IN from
    /// the PPI and OUT to its PCB become records and an NMI.
    #[test]
    fn icon_ports_trap_to_records_and_the_nmi() {
        let mut b = Board::new(BUNDLED_ROM.to_vec());
        assert_eq!(b.io_read8(0xF985), 0xFF);
        assert!(b.traps.is_empty(), "nothing traps until F720 is set");
        b.io_write16(TRAP_NMI_ENABLE, 2);
        b.io_write16(TRAP_CTL, 0xC002);
        assert_eq!(b.io_read8(0xF985), 0xFF);
        assert!(std::mem::take(&mut b.trap_nmi));
        assert_eq!(b.io_read16(TRAP_STATUS) & 2, 2);
        assert_eq!((b.io_read16(TRAP_RECORDS), b.io_read16(TRAP_RECORDS + 2)), (0xF985, 0xD0), "a byte IN");
        b.io_write8(0xF983, 0x5A);
        b.io_write16(0xFF58, 0x1234);
        assert_eq!((b.io_read16(TRAP_RECORDS + 6), b.io_read16(TRAP_RECORDS + 8), b.io_read16(TRAP_RECORDS + 10)), (0xF983, 0x90, 0x5A00), "an odd port's byte on the high lane");
        assert_eq!((b.io_read16(TRAP_RECORDS + 12), b.io_read16(TRAP_RECORDS + 16)), (0xFF58, 0x1234));
        assert_eq!(b.io_read16(TRAP_RECORDS + 20), 0, "no fourth record");
        assert!(!b.trap_nmi && !b.trap_nmi_next, "they joined the queue: the line was up already");
        b.io_write16(TRAP_CLEAR, 0xFFFF);
        b.io_write8(0xF987, 3);
        assert!(!b.trap_nmi && std::mem::take(&mut b.trap_nmi_next), "a write's NMI comes an instruction later");
        b.io_write16(TRAP_CLEAR, 0xFFFF);
        assert_eq!(b.io_read16(TRAP_STATUS) & 2, 0);
        b.io_write16(TRAP_CTL, 0);
        b.io_write8(0xF983, 1);
        assert!(b.traps.is_empty());
    }

    /// The trap unit as QDOS's /sys/xtm drives it: the PC's ports and the
    /// interrupt vectors trap, the ICON's ports don't, F722 bit 7 says the
    /// CGA's memory changed, and xtm's 012Ah clears the records but not it.
    #[test]
    fn pc_ports_and_vector_writes_trap_for_xtm() {
        let mut b = Board::new(BUNDLED_ROM.to_vec());
        b.io_write16(TRAP_CLEAR, 0xFFFF);
        assert_eq!(b.io_read16(TRAP_CLEAR) & 0x80, 0);
        b.io_write16(TRAP_CTL, 0x0102);
        b.io_write8(0x3D8, 0x29);
        b.io_write8(0xF985, 0);
        b.mem_write16(0x24, 0x1234);
        b.mem_write8(0x2000, 1);
        b.mem_write16(0x17C, 1);
        b.mem_write16(0x28, 1);
        assert_eq!(b.traps, vec![(0x3D8, 0x90, 0x29), (0x24, 0xA0, 0x1234)]);
        assert_eq!(b.ram[0x24..0x26], [0x34, 0x12], "the vector is written");
        b.mem_write8(0xB8000, 0x41);
        assert_eq!(b.io_read16(TRAP_CLEAR) & 0x80, 0x80);
        b.io_write16(TRAP_CLEAR, 0x012A);
        assert!(b.traps.is_empty());
        assert_eq!(b.io_read16(TRAP_CLEAR) & 0x80, 0x80);
        b.io_write16(TRAP_CLEAR, 0x80);
        assert_eq!(b.io_read16(TRAP_CLEAR) & 0x80, 0);
        b.io_write16(TRAP_CTL, 0x0100);
        b.io_write8(0x3D8, 0x29);
        assert!(b.traps.is_empty(), "bit 1 clear: nothing traps");
    }

    /// F700 bit 3 reverses the bits of bytes written to the frame buffer;
    /// elsewhere they are unchanged. CGA colour 1 becomes pixel value 2.
    #[test]
    fn f700_bit_3_reverses_bytes_for_the_frame_buffer() {
        let mut b = Board::new(BUNDLED_ROM.to_vec());
        b.io_write16(VIDEO_HEADER, 0x8000);
        let fb = 0x80020;
        b.io_write8(VIDEO_MODE, 0x0C);
        b.mem_write8(fb, 0b01_00_10_11);
        assert_eq!(b.ram[fb as usize], 0b11_01_00_10);
        b.mem_write8(0x1000, 0x80);
        assert_eq!(b.ram[0x1000], 0x80);
        b.io_write8(VIDEO_MODE, 0x04);
        b.mem_write8(fb, 0x80);
        assert_eq!(b.ram[fb as usize], 0x80);
    }

    /// The sample clock asks DMA channel 0 for a word at 20 MHz / (F7E2 + 1)
    /// / (F7E4 + 1) while F7E0 bit 0 is set; the word goes to the DAC.
    #[test]
    fn the_sound_clock_requests_samples_for_the_dac() {
        let mut b = Board::new(BUNDLED_ROM.to_vec());
        b.io_write8(SOUND_PRESCALE, 19); // 1 MHz
        b.io_write8(SOUND_PERIOD, 99); // 10 kHz: 715.9 cycles
        b.io_write8(SOUND_CTL, 1);
        b.cycles += 714;
        b.service_sound();
        assert!(!b.snd_drq);
        b.cycles += 2;
        b.service_sound();
        assert!(b.snd_drq);
        b.io_write16(SOUND_DAC, 0x4000);
        assert!(!b.snd_drq);
        b.cycles += 716;
        b.service_sound();
        assert_eq!(b.dac, 0.5, "played at the next tick");
        b.io_write8(SOUND_CTL, 0);
        b.cycles += 10_000;
        b.service_sound();
        assert!(!b.snd_drq, "stopped");
    }

    /// The I/O card's modem port as `SCC_MIDI.slib` sets it up plays the
    /// synthesizer; at another speed, or without the card, it is silent.
    #[test]
    fn midi_on_the_io_card_is_heard() {
        let play = |card: Variant, count: u8| {
            let mut b = Board::new(BUNDLED_ROM.to_vec());
            b.variant = card;
            b.audio_restart();
            for (reg, v) in [(9, 0xC2), (4, 0x4C), (6, 0), (7, 0), (3, 0xC1), (5, 0x68), (10, 0), (11, 0x56), (12, count), (13, 0), (14, 1), (15, 0), (1, 0x10), (9, 0x0A)] {
                b.io_write8(SCC_B_CTL, reg);
                b.io_write8(SCC_B_CTL, v);
            }
            for m in [0x90, 69, 100] {
                if card == Variant::Io {
                    assert_eq!(b.io_read8(SCC_B_CTL) & 4, 4, "ready to send");
                }
                b.io_write8(SCC_B_DATA, m);
            }
            b.cycles += crate::machine::CPU_HZ as u64;
            let a = b.take_audio(22_050);
            a[2_000..20_000].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
        };
        // 440 Hz for 18000 samples.
        assert!((355..=363).contains(&play(Variant::Io, 4)), "{}", play(Variant::Io, 4));
        assert_eq!(play(Variant::Io, 8), 0, "not MIDI's speed");
        assert_eq!(play(Variant::Video, 4), 0);
    }

    /// A DOS program's PC speaker: the PIT's tone at its own pitch, however
    /// low, the speaker bit by itself, and the ICON2's sound afterwards.
    #[test]
    fn the_pc_speaker_plays_what_dos_programs_ask() {
        let mut b = Board::new(BUNDLED_ROM.to_vec());
        b.audio_restart();
        b.io_write16(TRAP_CTL, 0x0102);
        let hz = |b: &mut Board, divisor: u16| {
            b.io_write8(0x43, 0xB6);
            b.io_write8(0x42, divisor as u8);
            b.io_write8(0x42, (divisor >> 8) as u8);
            b.io_write8(0x61, 3);
            b.take_audio(22_050);
            for _ in 0..71_590 {
                b.cycles += 100;
                b.service_sound();
            }
            let a = b.take_audio(22_050);
            a.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
        };
        assert!((439..=441).contains(&hz(&mut b, 2712)));
        assert!((29..=31).contains(&hz(&mut b, 39773)), "below what xtm can play");
        b.io_write8(0x61, 0);
        assert_eq!(b.sound_level(), -0.5);
        b.io_write8(0x61, 2);
        assert_eq!(b.sound_level(), 0.5);
        b.io_write8(SOUND_CTL, 0);
        assert_eq!(b.sound_level(), 0.5, "what xtm makes of it is not heard");
        b.io_write16(TRAP_CTL, 0);
        assert_eq!(b.sound_level(), -0.5);
    }

    /// After `F0 01` the keyboard sends XT scan codes; `F0 04` ends it.
    #[test]
    fn the_keyboard_sends_xt_scan_codes_in_xt_mode() {
        let mut b = Board::new(BUNDLED_ROM.to_vec());
        let send = |b: &mut Board, byte: u8| {
            b.io_write8(KBD_STATUS, 7);
            b.io_write8(KBD_DATA, byte);
        };
        let read = |b: &mut Board| {
            b.cycles += KBD_GAP;
            b.service_keyboard();
            b.io_read8(KBD_DATA)
        };
        send(&mut b, 0xF0);
        send(&mut b, 0x01);
        assert_eq!((read(&mut b), read(&mut b)), (0xFA, 0xFA));
        b.icon_key(0x40); // space
        b.icon_key(0xC0);
        b.kbd_queue.extend([0x4A]); // F1
        assert_eq!((read(&mut b), read(&mut b), read(&mut b)), (0x39, 0xB9, 0x3B));
        assert_eq!(b.io_read8(KBD_DATA), 0x3B, "F7F2 keeps its byte");
        b.icon_key(0x30); // the ICON's up arrow: SHIFT and keypad 8
        b.icon_key(0x5C);
        b.icon_key(0xDC);
        b.icon_key(0xB0);
        let got: Vec<u8> = (0..4).map(|_| read(&mut b)).collect();
        assert!(got.windows(2).any(|w| w == [0x48, 0xC8]), "the PC's up arrow: {got:02X?}");
        b.trackball_raw(5, -3);
        b.tap(0x56);
        let got: Vec<u8> = (0..5).map(|_| read(&mut b)).collect();
        assert_eq!(got, [0xF2, 5, 3, 0x58, 0xD8], "a packet as it is, then the left button");
        send(&mut b, 0xF0);
        send(&mut b, 0x04);
        assert_eq!((read(&mut b), read(&mut b)), (0xFA, 0xFA));
        b.tap(0x4A);
        assert_eq!(read(&mut b), 0x4A);
    }

    #[test]
    fn the_rom_moves_the_pcb_to_f600_and_drives_the_board_ports() {
        let code: &[u8] = &[
            0xBA, 0xFE, 0xFF, // mov dx,FFFE   (the relocation register, PCB at FF00 after reset)
            0xB8, 0xF6, 0x20, // mov ax,20F6   (PCB to I/O F600)
            0xEF, //             out dx,ax
            0xBA, 0xFE, 0xF6, // mov dx,F6FE   (the relocation register at its new place)
            0xED, //             in ax,dx
            0xA3, 0x00, 0x05, // mov [0500],ax
            0xBA, 0x00, 0xF7, // mov dx,F700   (video mode)
            0xB0, 0x27, //       mov al,27
            0xEE, //             out dx,al
            0xC6, 0x06, 0x10, 0x00, 0x5A, // mov byte [0010],5A (RAM)
            0xEB, 0xFE, //       jmp $
        ];
        let mut m = Icon2::new(rom_with(code));
        m.run(10_000);
        assert_eq!(u16::from_le_bytes([m.board.ram[0x500], m.board.ram[0x501]]), 0x20F6, "the PCB answers at F600");
        assert_eq!(m.board.ports.get(&0xF700), Some(&0x27));
        assert!(m.board.port_log.contains(&(0xF700, 0x27, true)));
        assert!(!m.board.port_log.iter().any(|&(p, ..)| (0xF600..0xF700).contains(&p) || p >= 0xFF00), "PCB accesses stay in the CPU");
        assert_eq!(m.board.ram[0x10], 0x5A);
    }

    #[test]
    fn an_icon_workstation_netboot_request_reaches_an_icon2_on_the_network() {
        let Ok(icon_rom) = std::fs::read("../../web/rom/icon1_rom_rel2.11_combined.bin") else { return };
        // The ICON2 is node 1 and waits for one packet in page 1; it stores the
        // packet's source and destination IDs at 0000:0600.
        let code: &[u8] = &[
            0xBA, 0xEC, 0xF7, 0xB0, 0x01, 0xEE, // node ID 1
            0xBA, 0xF8, 0xF7, 0xB0, 0x00, 0xEE, 0xB0, 0x03, 0xEE, // reset, then run
            0xBA, 0xEF, 0xF7, 0xB0, 0x1E, 0xEE, // clear POR and RECON
            0xB0, 0x8C, 0xEE, // receive into page 1, broadcasts too
            0xBA, 0xEE, 0xF7, 0xEC, 0xA8, 0x80, 0x74, 0xFB, // wait for RI
            0xB8, 0x80, 0xF7, 0x8E, 0xD8, // ds = F780
            0xA0, 0x00, 0x02, 0x8A, 0x26, 0x01, 0x02, // al = SID, ah = DID
            0x31, 0xDB, 0x8E, 0xDB, 0xA3, 0x00, 0x06, // [0000:0600] = ax
            0xEB, 0xFE,
        ];
        use crate::devices::nvram::presets;
        use crate::machine::{Config, Machine, STRAPS_NORMAL};
        let ws = Machine::new(Config {
            rom: icon_rom,
            patch_800k_floppy: false,
            ram_kb: 512,
            nvram: presets::workstation(),
            straps: STRAPS_NORMAL,
            host_time: 0,
            disk_controller: false,
        });
        let mut lan = crate::lan::Lan::new(1);
        lan.power_on(0, ws);
        lan.power_on_icon2(0, Icon2::new(rom_with(code)));
        let got = |lan: &crate::lan::Lan| {
            let m = lan.icon2[0].as_ref().unwrap();
            (m.board.ram[0x600], m.board.ram[0x601])
        };
        for _ in 0..60 {
            lan.run(7_159_090);
            if got(&lan) != (0, 0) {
                break;
            }
        }
        let ws_node = lan.nodes[0].as_ref().unwrap().board.arcnet.node_id;
        assert_eq!(got(&lan), (ws_node, 1), "a packet from the workstation (node {ws_node}) to node 1");
    }

    /// A boot reply as bootsnd sends it (short packet, broadcast).
    fn reply(server: u8, ty: u8, block: u16, last: bool, load: (u16, u16), data: &[u8], entry: [u16; 4]) -> [u8; 512] {
        let mut d = vec![0xDC, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, b'b', b'b', ty];
        for w in [block, last as u16, load.0, load.1, data.len() as u16, entry[0], entry[1], entry[2], entry[3], 0] {
            d.extend_from_slice(&w.to_le_bytes());
        }
        d.extend_from_slice(data);
        let mut p = [0u8; 512];
        p[0] = server;
        p[1] = 0;
        let count = 256 - d.len();
        p[2] = count as u8;
        p[count..256].copy_from_slice(&d);
        p
    }

    #[test]
    fn the_bundled_rom_netboots_and_hands_over_as_the_kernel_expects() {
        // A "kernel" in two blocks at 0060:0000: it stores AX, BX and ES at 0000:0700 and stops.
        let code: Vec<u8> = vec![
            0x31, 0xC9, 0x8E, 0xD9, // xor cx,cx ; mov ds,cx
            0xA3, 0x00, 0x07, // mov [0700],ax
            0x89, 0x1E, 0x02, 0x07, // mov [0702],bx
            0x8C, 0x06, 0x04, 0x07, // mov [0704],es
            0xEB, 0xFE,
        ];
        let (first, second) = code.split_at(8);
        let entry = [0x0000, 0x0060, 0x0456, 0x0123]; // IP, CS, BX, ES
        let mut m = Icon2::new(rom_with_nvram(workstation_nvram(0x18, 1, Variant::Video)));
        let replies = [
            reply(1, 16, 1, false, (0x0060, 8), second, [0; 4]),
            reply(1, 16, 0, false, (0x0060, 0), first, [0; 4]),
            reply(1, 16, 2, true, (0x0060, 0x200), &[0xAA; 30], entry),
        ];
        let (mut sent, mut asked) = (0, None);
        for _ in 0..4000 {
            m.run(5_000);
            if let Some((did, p)) = m.board.arcnet.pending_tx() {
                asked = Some((did, p[0], p[0xF6..0x100].to_vec()));
                m.board.arcnet.complete_tx(true);
            }
            if asked.is_some() && sent < replies.len() && m.board.arcnet.rx_ready(true) {
                m.board.arcnet.deliver(&replies[sent]);
                sent += 1;
            }
            if m.board.ram[0x704] == 0x23 {
                break;
            }
        }
        let (did, sid, req) = asked.expect("a boot request");
        assert_eq!((did, sid), (1, 0x18), "to the server, from our node");
        assert_eq!(req, [0xFF, 0xFF, 0x00, 0x03, 0x05, 0x00, b's', b'e', b'g', 16]);
        let w = |a: usize| u16::from_le_bytes([m.board.ram[a], m.board.ram[a + 1]]);
        assert_eq!((w(0x700), w(0x702), w(0x704)), (0x1801, 0x0456, 0x0123), "AX = node:server, ES:BX from the reply");
        assert_eq!(m.board.ram[0x600 + 0x200..0x600 + 0x200 + 30], [0xAA; 30], "every block loaded where its reply says");
    }

    /// The bundled ROM netboots the real `icon2_ws_boot` from a release 5.00
    /// fileserver. Needs a 5.00 LEXICON disk (`icon-cli disk … lexicon`,
    /// scripts/make-500-disk.sh), which is not in the repository:
    /// `ICON_500_DISK=lexicon-500.img cargo test -p icon-core -- --ignored icon2_netboots`.
    #[test]
    #[ignore]
    fn icon2_netboots_its_kernel_from_a_release_5_fileserver() {
        let (Ok(disk), Ok(rom)) = (std::env::var("ICON_500_DISK"), std::fs::read("../../web/rom/icon1_rom_rel2.11_combined.bin")) else { return };
        use crate::devices::{nvram::presets, wd1002::Disk};
        use crate::machine::{Config, Machine, STRAPS_NORMAL};
        let mut nv = presets::fileserver();
        presets::set_ram_kb(&mut nv, 1024);
        let mut fs = Machine::new(Config { rom, patch_800k_floppy: false, ram_kb: 1024, nvram: nv, straps: STRAPS_NORMAL, host_time: 0, disk_controller: true });
        fs.board.attach_hard_disk(Some(Disk::hard_auto(std::fs::read(disk).unwrap())));
        let mut lan = crate::lan::Lan::new(1);
        lan.power_on(0, fs);
        lan.run(40 * 7_159_090);
        lan.power_on_icon2(0, Icon2::new(rom_with_nvram(workstation_nvram(0x18, 1, Variant::Video))));
        for _ in 0..120 {
            lan.run(7_159_090);
            if lan.icon2[0].as_ref().unwrap().boot_entry.is_some() {
                break;
            }
        }
        let m = lan.icon2[0].as_ref().unwrap();
        let r = m.boot_entry.expect("the ROM handed over to a loaded kernel");
        // icon2_ws_boot's header: entry 0070:0000, ES:BX 28D2:0000; AX = node:server.
        assert_eq!((r.cs, r.ip, r.es, r.bx, r.ax), (0x0070, 0x0000, 0x28D2, 0x0000, 0x1801));
        // The kernel's entry jumps to its start-up code at 0060:0200.
        assert_eq!(&m.board.ram[0x700..0x703], &[0xEA, 0x00, 0x02]);
    }

    #[test]
    #[ignore]
    fn icon2_debug_run() {
        let (Ok(disk), Ok(rom)) = (std::env::var("ICON_500_DISK"), std::fs::read("../../web/rom/icon1_rom_rel2.11_combined.bin")) else { return };
        use crate::devices::{nvram::presets, wd1002::Disk};
        use crate::machine::{Config, Machine, STRAPS_NORMAL};
        let mut nv = presets::fileserver();
        presets::set_ram_kb(&mut nv, 1024);
        let mut fs = Machine::new(Config { rom, patch_800k_floppy: false, ram_kb: 1024, nvram: nv, straps: STRAPS_NORMAL, host_time: 0, disk_controller: true });
        fs.board.attach_hard_disk(Some(Disk::hard_auto(std::fs::read(disk).unwrap())));
        let mut lan = crate::lan::Lan::new(1);
        // NOFS: no fileserver on the network (a standalone ICON2 booting its own disk).
        if std::env::var_os("NOFS").is_none() {
            lan.power_on(0, fs);
        }
        lan.run(40 * 7_159_090);
        let mut nv = workstation_nvram(0x18, 1, Variant::Video);
        if let Ok(w) = std::env::var("NV") { for kv in w.split(',') { let (k, v) = kv.split_once('=').unwrap(); nv[k.parse::<usize>().unwrap()] = u16::from_str_radix(v, 16).unwrap(); } }
        let mut i2 = Icon2::new(rom_with_nvram(nv));
        i2.watch = std::env::var("WATCH").map(|w| w.split(',').map(|x| u32::from_str_radix(x, 16).unwrap()).collect()).unwrap_or(vec![0xFF000]);
        i2.trace = Some(Default::default());
        if let Ok(w) = std::env::var("WATCHW") { i2.watch_write = Some((u32::from_str_radix(&w, 16).unwrap(), 0, Vec::new())); }
        match std::env::var("VARIANT").as_deref() { Ok("io") => i2.board.set_variant(Variant::Io), Ok("disk") => i2.board.set_variant(Variant::Disk), _ => {} }
        if let Ok(id) = std::env::var("SCSI_ID") { 
            let id = id.parse().unwrap();
            match std::env::var("CDROM") {
                Ok(iso) => i2.board.attach_scsi_cdrom(id, std::fs::read(iso).unwrap()),
                Err(_) => i2.board.attach_scsi_disk(id, vec![0; 4 << 20]),
            }
            i2.board.scsi.trace = Some(vec![]);
        }
        if let Ok(a) = std::env::var("ATDISK") {
            let p: Vec<&str> = a.split(',').collect();
            let (h, spt) = (p.get(1).map_or(8, |x| x.parse().unwrap()), p.get(2).map_or(32, |x| x.parse().unwrap()));
            i2.board.attach_at_disk(std::fs::read(p[0]).unwrap(), h, spt);
        }
        lan.power_on_icon2(0, i2);
        let secs: u64 = std::env::var("SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(30);
        let mut hot = std::collections::HashMap::<u32, u64>::new();
        let ball: Option<(u64, i32, i32)> = std::env::var("BALL").ok().map(|v| { let p: Vec<i64> = v.split(',').map(|x| x.parse().unwrap()).collect(); (p[0] as u64 * 20, p[1] as i32, p[2] as i32) });
        // TYPE="text|text2" with TYPE_AT="s1|s2": type each at that many seconds (\r = Enter).
        let typing: Vec<(u64, String)> = std::env::var("TYPE").map(|t| {
            let at: Vec<u64> = std::env::var("TYPE_AT").unwrap_or_default().split('|').filter_map(|x| x.parse().ok()).collect();
            t.split('|').zip(at).map(|(x, a)| (a * 20, x.replace("\\r", "\r"))).collect()
        }).unwrap_or_default();
        for tick in 0..secs * 20 {
            if let Some((at, x, y)) = ball { if at == tick { lan.icon2[0].as_mut().unwrap().board.trackball_raw(x, y); } }
            for (at, text) in &typing {
                if *at == tick {
                    lan.icon2[0].as_mut().unwrap().board.type_text(text);
                }
            }
            lan.run(7_159_090 / 20);
            let m = lan.icon2[0].as_ref().unwrap();
            *hot.entry(m.cpu.pc()).or_default() += 1;
        }
        let m = lan.icon2[0].as_mut().unwrap();
        let mut ports = std::collections::BTreeMap::<(u16, bool), (u64, u8)>::new();
        for &(p, v, w) in &m.board.port_log { let e = ports.entry((p, w)).or_default(); e.0 += 1; e.1 = v; }
        for ((p, w), (n, v)) in &ports { eprintln!("port {p:04X} {} x{n} last {v:02X}", if *w { "out" } else { "in " }); }
        let mut h: Vec<_> = hot.into_iter().collect(); h.sort_by_key(|x| std::cmp::Reverse(x.1));
        eprintln!("hot PCs: {:05X?}", &h[..h.len().min(8)]);
        eprintln!("regs {:X?}", m.cpu.regs());
        eprintln!("packets {}", lan.packets);
        eprintln!("scsi log {:02X?}", m.board.scsi.log);
        eprintln!("fdc log {:02X?}", m.board.fdc.log);
        eprintln!("disk commands by {:04X?}", &m.board.disk_cmd_pcs[m.board.disk_cmd_pcs.len().saturating_sub(25)..]);
        if let Some(d) = &m.board.atdisk { eprintln!("atdisk irq {} F044 {:02X?} F042 {:02X}", d.irq(), m.board.ports.get(&INT_MASK), m.board.disk_requests()); }
        if let Some(d) = &m.board.atdisk {
            let from: usize = std::env::var("ATLOG_FROM").ok().and_then(|x| x.parse().ok()).unwrap_or(d.log.len().saturating_sub(40));
            eprintln!("atdisk log ({}) from {from}: {:02X?}", d.log.len(), &d.log[from.min(d.log.len())..d.log.len().min(from + 120)]);
        }
        let (isr, req, pm, ext) = m.cpu.intr_debug();
        eprintln!("intr in-service {isr:04X} request {req:04X} priority-mask {pm:X} ext {ext:04X?} IF {}", m.cpu.regs().flags & 0x200 != 0);
        if let Some((a, _, log)) = &m.watch_write {
            for (c, cs, ip, v) in log { eprintln!("write {a:05X} t={:.3} {cs:04X}:{ip:04X} = {v:04X}", *c as f64 / 7_159_090.0); }
        }
        if let Some(t) = &m.board.scsi.trace { eprintln!("scsi trace ({}): {}", t.len(), t.iter().take(400).cloned().collect::<Vec<_>>().join(" ")); }
        if std::env::var_os("GLYPHS").is_some() {
            eprintln!("text:\n{}", m.board.screen_text());
            let r = &m.board.ram;
            const H: [u8; 10] = [0x00, 0x00, 0x44, 0x44, 0x44, 0x7C, 0x44, 0x44, 0x44, 0x00];
            if let Some(p) = r.windows(10).position(|w| w == H) {
                let font = p - 0x48 * 10;
                for c in [b'g', b'p', b'_', b'c'] { eprintln!("font {:?}: {:02X?}", c as char, &r[font + c as usize * 10..][..10]); }
            }
            let base = (m.board.port16(0xF708) as usize + 2) * 16;
            for col in [3usize, 4] { let v: Vec<u8> = (16..34).map(|l| r[base + l * 80 + col]).collect(); eprintln!("screen col {col} lines 16-33: {v:02X?}"); }
        }
        if let Ok(f) = std::env::var("SHOT") {
            std::fs::write(f, ppm_line_doubled(&m.board.render_rgba())).unwrap();
            eprintln!("F700 {:02X?} F708 {:04X}", m.board.ports.get(&0xF700), m.board.port16(0xF708));
            { let h = m.board.port16(0xF708) as usize * 16; let w: Vec<String> = (0..16).map(|i| format!("{:04X}", u16::from_le_bytes([m.board.ram[h + 2 * i], m.board.ram[h + 2 * i + 1]]))).collect(); eprintln!("palette {}", w.join(" ")); }
        }
        { let r = &m.board.ram; let w = |a: usize| u16::from_le_bytes([r[a], r[a + 1]]); let sys = (w(0x182) as usize) * 16 + w(0x180) as usize; eprintln!("sysblock ptr {:04X}:{:04X} (+48h = {:04X}); boot ES:BX {:X?}", w(0x182), w(0x180), w(sys + 0x48), m.boot_entry.map(|b| (b.es, b.bx, b.ax))); eprintln!("trackball +80h {:04X} +82h {:04X}; kbd queue {} byte {:?}", w(sys + 0x80), w(sys + 0x82), m.board.kbd_queue.len(), m.board.kbd_byte); }
        { let mut c = std::collections::BTreeMap::<u32, usize>::new(); for (_, a, _) in &m.watch_log { *c.entry(*a).or_default() += 1; } eprintln!("watch hits {c:X?}"); eprintln!("arcnet status {:02X} mask {:02X} rx {:?} tx {:?}", m.board.arcnet.status, m.board.arcnet.mask, m.board.arcnet.rx_page, m.board.arcnet.tx_page); }
        if let Some(t) = &m.trace {
            let mut last = (0, 0);
            let mut out = Vec::new();
            for &(cs, ip) in t { if cs != last.0 || ip.wrapping_sub(last.1) > 6 { out.push(format!("{cs:04X}:{ip:04X}")); } last = (cs, ip); }
            eprintln!("trace (jumps): {}", out[out.len().saturating_sub(60)..].join(" "));
        }
        for (c, _, r) in &m.watch_log {
            let sp = (r.ss as usize) * 16 + r.sp as usize;
            let arg = |o: usize| u16::from_le_bytes([m.board.ram[sp + o], m.board.ram[sp + o + 1]]);
            eprintln!("watch t={:.3} {:04X}:{:04X} ax {:04X} stack+6.. {:04X} {:04X} {:04X} {:04X}", *c as f64 / 7_159_090.0, r.cs, r.ip, r.ax, arg(6), arg(8), arg(0x0A), arg(0x0C));
        }
        if let Ok(f) = std::env::var("DUMP") { std::fs::write(f, &m.board.ram).unwrap(); }
    }

    #[test]
    fn typed_text_reaches_f7f2_as_key_numbers_and_commands_are_acknowledged() {
        let mut b = Board::new(vec![0; ROM_SIZE]);
        b.type_text("aA");
        let mut got = Vec::new();
        for _ in 0..20 {
            b.service_keyboard();
            if b.io_read8(KBD_STATUS) & 0x10 != 0 {
                got.push(b.io_read8(KBD_DATA));
                b.cycles += KBD_GAP;
            }
        }
        assert_eq!(got, [0x1E, 0xF0, 0x1E, 0x2A, 0x1E, 0xF0, 0x1E, 0xF0, 0x2A]);
        // The kernel sends ED (set LEDs): F7F2 = 0, F7F0 = 07h, F7F2 = EDh; the keyboard answers FAh.
        b.io_write8(KBD_DATA, 0);
        b.io_write8(KBD_STATUS, 0x07);
        b.io_write8(KBD_DATA, 0xED);
        b.service_keyboard();
        assert_eq!(b.io_read8(KBD_DATA), 0xFA);
    }

    #[test]
    fn the_board_probe_sees_the_configured_card() {
        // As the kernel's probe (kern:7988): F046 & FEh == FEh means nothing
        // there (then the PPI echo test gives 2); otherwise 378h echoing ABh gives 3, else 1.
        let probe = |v: Variant| {
            let mut b = Board::new(vec![0; ROM_SIZE]);
            b.variant = v;
            if b.io_read8(PROBE) & 0xFE == 0xFE {
                b.io_write8(0xF036, 0x80);
                b.io_write8(RTC_CTRL, 0x0C);
                return if b.io_read8(RTC_CTRL) == 0x0C { 2 } else { 0 };
            }
            b.io_write8(PC_LPT, 0xAB);
            if b.io_read8(PC_LPT) == 0xAB { 3 } else { 1 }
        };
        assert_eq!((probe(Variant::Io), probe(Variant::Video), probe(Variant::Disk)), (1, 2, 3));
    }

    #[test]
    fn the_clock_reads_and_sets_through_f032_and_f034() {
        let mut b = Board::new(vec![0; ROM_SIZE]);
        b.set_clock(crate::devices::rtc::icon_time(0) + 3 * 3600 + 25 * 60); // 03:25
        let read = |b: &mut Board, r: u8| {
            b.io_write8(RTC_CTRL, 0x80 | 0x10);
            b.io_write8(RTC_ADDR, r);
            b.io_read8(RTC_CTRL) & 0x0F
        };
        assert_eq!((read(&mut b, 2), read(&mut b, 3)), (5, 2), "minutes 25");
        assert_eq!(read(&mut b, 4), 3, "hour 3");
        // Write the minutes' units: F032 = (data << 4) | register, then pulse bit 5.
        b.io_write8(RTC_CTRL, 0x00);
        b.io_write8(RTC_ADDR, (9 << 4) | 2);
        b.io_write8(RTC_CTRL, 0x20);
        b.io_write8(RTC_CTRL, 0x80);
        assert_eq!(read(&mut b, 2), 9);
    }

    #[test]
    fn the_arcnet_buffer_is_byte_addressed_at_f7800() {
        let mut b = Board::new(vec![0; ROM_SIZE]);
        b.mem_write8(0xF7801, 0x42);
        assert_eq!(b.arcnet.ram[1], 0x42);
        assert_eq!(b.mem_read8(0xF7801), 0x42);
        b.mem_write8(0xF8000, 1);
        assert_eq!(b.mem_read8(0xF8000), 0, "the ROM is read-only");
    }
}
