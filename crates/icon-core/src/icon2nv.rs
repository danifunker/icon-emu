//! The ICON2's NVRAM settings, decoded and edited by name the way release
//! 5.00's `/util/nv_config` 1.10 reads them on an ICON2 (machine kind 3; its
//! code at 0x636–0x6F1 and 0xA17–0xC02, docs/icon2_hardware.md §13).
//!
//! The ICON2 keeps 32 words (the ICON 16): w15 and w16 are the console
//! colours. Images are 64 bytes on disk, each word low byte first, as the
//! ICON's 32-byte images are. In icon-emu the bundled ROM carries the image
//! (`icon2::rom_with_nvram`) and serves it to int 5Ch.

use crate::icon2::Variant;
use crate::nvconfig::Field;

pub type Words = [u16; 32];

/// Size of an ICON2 NVRAM image file.
pub const FILE_LEN: usize = 64;

// Word 0 (nv_config 0x636–0x692; int 5Ch fn 3Eh reads it).
/// Set: 512 KB of memory; clear: 1024 KB.
pub const W0_MEM_512: u16 = 1 << 0;
/// Set: no keyboard.
pub const W0_NO_KEYBOARD: u16 = 1 << 1;
/// Set: no numeric co-processor.
pub const W0_NO_FPU: u16 = 1 << 4;
/// Bits 12–15: the expansion card.
pub const W0_CARD_SHIFT: u16 = 12;

// Word 2 bit 8: set for a workstation, clear for a fileserver. misl.icon2's
// int 5Ch fn 4Dh returns it (0x4D9: NVRAM w2 >> 8 & 1); on the ICON it is
// w0 bit 2.
pub const W2_WORKSTATION: u16 = 1 << 8;

// Word 1: the card's ports, each installed when its bit is clear
// (nv_config 0x697–0x6EE, printed at 0xAB3–0xBB1).
pub const W1_SCSI: u16 = 1 << 0;
pub const W1_SERIAL1: u16 = 1 << 1;
pub const W1_PARALLEL: u16 = 1 << 2;
pub const W1_SERIAL2: u16 = 1 << 5;
pub const W1_FLOPPY_PORT: u16 = 1 << 6;
pub const W1_HD_PORT: u16 = 1 << 7;
pub const W1_HARD_DISK: u16 = 1 << 8;
/// Word 1 bit 3 set: no real-time clock. misl.icon2's int 5Ch 4Ah/4Bh return
/// FFFFh without touching the clock (0x67–0x77); nv_config doesn't show it.
pub const W1_NO_RTC: u16 = 1 << 3;
const W1_PORTS: u16 = W1_SCSI | W1_SERIAL1 | W1_PARALLEL | W1_SERIAL2 | W1_FLOPPY_PORT | W1_HD_PORT | W1_HARD_DISK;

/// The word-1 options: (field name, bit, label as nv_config prints it).
pub const PORTS: [(&str, u16, &str); 7] = [
    ("scsi", W1_SCSI, "SCSI port"),
    ("serial1", W1_SERIAL1, "Serial port (1)"),
    ("parallel", W1_PARALLEL, "Parallel port"),
    ("serial2", W1_SERIAL2, "Serial port 2"),
    ("floppy-port", W1_FLOPPY_PORT, "Floppy drive port"),
    ("hd-port", W1_HD_PORT, "Hard disk port"),
    ("hard-disk", W1_HARD_DISK, "Hard disk"),
];

/// Word 12 bits 8-11: the loaders that may NOT run, as int 5Ch 39h reports
/// them to nv_config (0x129F): bit 0 network, 1 diskette, 2 hard disk;
/// nv_config lists them in the order diskette, fileserver, hard disk. The
/// ICON keeps this nibble in w0 bits 12-15, which hold the card on an ICON2,
/// so icon-emu's ROM keeps it here (a choice, not a finding) and follows it:
/// the network first, then the hard disk once no server answers.
pub const W12_LOADERS_SHIFT: u16 = 8;
const NO_NETWORK: u16 = 1;
const NO_FLOPPY: u16 = 2;
const NO_HD: u16 = 4;
const LOADER_BITS: [(&str, u16); 3] = [("floppy", NO_FLOPPY), ("network", NO_NETWORK), ("hd", NO_HD)];

/// The loaders enabled, in the order nv_config lists them.
pub fn loaders(w: &Words) -> Vec<&'static str> {
    let off = (w[12] >> W12_LOADERS_SHIFT) & 0xF;
    LOADER_BITS.iter().filter(|(_, b)| off & b == 0).map(|(n, _)| *n).collect()
}

/// Words icon-emu's ROM gives the hardware serial number (int 5Ch fn 3Ch,
/// high word first). Word 1 holds the ports on an ICON2, so the real ROM
/// must keep its serial elsewhere; where is not known.
pub const SERIAL_WORDS: (usize, usize) = (17, 18);

/// The card code in w0 bits 12–15: nv_config lists SCSI, serial and parallel
/// ports for 0 (the I/O card; /sys/scsi_admin wants 0), one serial port for
/// 1, and two serial ports, parallel, floppy and hard disk ports for 2 (the
/// Disk card). That 1 is the Video card is inferred.
pub fn card_code(card: Variant) -> u16 {
    match card {
        Variant::Io => 0,
        Variant::Video => 1,
        Variant::Disk => 2,
    }
}

pub fn card(w: &Words) -> Option<Variant> {
    match w[0] >> W0_CARD_SHIFT {
        0 => Some(Variant::Io),
        1 => Some(Variant::Video),
        2 => Some(Variant::Disk),
        _ => None,
    }
}

/// The ports a card has (word-1 bits that are clear when it is fitted).
pub fn card_ports(card: Variant) -> u16 {
    match card {
        Variant::Io => W1_SCSI | W1_SERIAL1 | W1_PARALLEL,
        Variant::Video => W1_SERIAL1,
        Variant::Disk => W1_SERIAL1 | W1_SERIAL2 | W1_PARALLEL | W1_FLOPPY_PORT | W1_HD_PORT,
    }
}

/// Fit `card`: its code in w0 and its ports in w1 (the other ports absent;
/// w1's other bits kept).
pub fn set_card(w: &mut Words, card: Variant) {
    w[0] = (w[0] & 0x0FFF) | card_code(card) << W0_CARD_SHIFT;
    let keep_disk = w[1] & W1_HARD_DISK == 0 && card == Variant::Disk;
    let ports = card_ports(card) | if keep_disk { W1_HARD_DISK } else { 0 };
    w[1] = (w[1] & !W1_PORTS) | (W1_PORTS & !ports);
}

/// A network workstation: node `node`, booting from `server`, 1 MB, keyboard,
/// no co-processor, `card` fitted, Standard Analog monitor, console white
/// on the ICON's dark blue.
pub fn workstation(node: u8, server: u8, card: Variant) -> Words {
    let mut w = [0xFFFF; 32];
    // Bits 2, 3, 5, 10 and 11 as the ICON workstation preset has them;
    // nv_config doesn't read them on an ICON2.
    w[0] = 0x0C2C | W0_NO_FPU;
    w[1] = !W1_NO_RTC;
    set_card(&mut w, card);
    let ws = crate::devices::nvram::presets::workstation();
    w[3..16].copy_from_slice(&ws[3..16]);
    w[2] = 0xFFFF; // only bit 8 (workstation) is known
    w[10] = (node as u16) << 8 | server as u16;
    // Boot type 16 (icon2_ws_boot); the Disk card may also boot its hard disk.
    let off = NO_FLOPPY | if card == Variant::Disk { 0 } else { NO_HD };
    w[12] = 16 | off << W12_LOADERS_SHIFT;
    w[13] = (w[13] & !0x000C) | 2 << 2; // Standard Analog
    w[15] = 0xB000;
    w[16] = 0xFFF0;
    let serial: u32 = 870_315_001;
    w[SERIAL_WORDS.0] = (serial >> 16) as u16;
    w[SERIAL_WORDS.1] = serial as u16;
    w
}

pub fn from_bin(b: &[u8]) -> Result<Words, String> {
    if b.len() != FILE_LEN {
        return Err(format!("an ICON2 NVRAM image is {FILE_LEN} bytes (32 words), not {}", b.len()));
    }
    Ok(std::array::from_fn(|i| u16::from_le_bytes([b[2 * i], b[2 * i + 1]])))
}

pub fn to_bin(w: &Words) -> Vec<u8> {
    w.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn yes_no(v: &str) -> Result<bool, String> {
    match v {
        "yes" | "y" | "1" | "true" | "on" => Ok(true),
        "no" | "n" | "0" | "false" | "off" => Ok(false),
        _ => Err(format!("{v:?}: expected yes or no")),
    }
}

const CARDS: [(&str, Variant, &str); 3] = [
    ("io", Variant::Io, "I/O card (SCSI, serial, parallel)"),
    ("video", Variant::Video, "Video card (one serial port)"),
    ("disk", Variant::Disk, "Disk card (floppy and hard disk, two serial, parallel)"),
];

/// Every named setting, as nv_config 1.10 reports it on an ICON2.
pub fn fields(w: &Words) -> Vec<Field> {
    let mut out = Vec::new();
    let mut f = |name, value: String, meaning: String| out.push(Field { name, value, meaning });
    let c = CARDS.iter().find(|c| Some(c.1) == card(w));
    f("card", c.map_or(format!("{}", w[0] >> 12), |c| c.0.to_string()), c.map_or("unknown card code".into(), |c| c.2.to_string()));
    let ws = w[2] & W2_WORKSTATION != 0;
    f("board", if ws { "workstation" } else { "fileserver" }.into(), format!("Machine Type: ICON2 {}", if ws { "Workstation" } else { "Fileserver" }));
    let kb = if w[0] & W0_MEM_512 != 0 { 512 } else { 1024 };
    f("ram", kb.to_string(), format!("Memory: {kb} KB"));
    for (name, bit, what) in [("keyboard", W0_NO_KEYBOARD, "Keyboard"), ("fpu", W0_NO_FPU, "Numeric Co-processor")] {
        let yes = w[0] & bit == 0;
        f(name, if yes { "yes" } else { "no" }.into(), format!("{what}: {}", if yes { "yes" } else { "no" }));
    }
    let rtc = w[1] & W1_NO_RTC == 0;
    f("rtc", if rtc { "yes" } else { "no" }.into(), format!("Real-time clock: {}", if rtc { "yes" } else { "no (int 5Ch 4Ah answers FFFFh)" }));
    for (name, bit, what) in PORTS {
        let yes = w[1] & bit == 0;
        f(name, if yes { "yes" } else { "no" }.into(), format!("{what}: {}", if yes { "installed" } else { "not installed" }));
    }
    let l = loaders(w);
    f("loaders", if l.is_empty() { "none".into() } else { l.join(",") },
      format!("boot: {}", if l.is_empty() { "nothing to boot from".to_string() } else { l.iter().map(|n| match *n { "floppy" => "local diskette (not in icon-emu's ROM)", "network" => "remote fileserver", _ => "local hard disk" }).collect::<Vec<_>>().join(", then ") }));
    let (node, server) = (w[10] >> 8, w[10] & 0xFF);
    f("node", node.to_string(), format!("Network node number {node}"));
    f("server", server.to_string(), format!("boots from the fileserver on node {server}"));
    // The bundled ROM netboots with w12 bits 0-4 (16 = icon2_ws_boot).
    f("boot-file", (w[12] & 0x1F).to_string(), format!("boot file type {}", w[12] & 0x1F));
    let m = match (w[13] >> 2) & 3 {
        1 => ("composite", "Composite"),
        2 => ("analog", "Standard Analog"),
        _ => ("unknown", "Unknown"),
    };
    f("monitor", m.0.into(), format!("Monitor: {}", m.1));
    f("background", format!("{:04X}", w[15]), "console background, a palette word 0xBGR0".into());
    f("text", format!("{:04X}", w[16]), "console text colour, a palette word 0xBGR0".into());
    let serial = (w[SERIAL_WORDS.0] as u32) << 16 | w[SERIAL_WORDS.1] as u32;
    f("serial", serial.to_string(), format!("Serial Number {serial:09} (icon-emu keeps it in w17–w18)"));
    out
}

/// A text report in the spirit of nv_config.
pub fn report(w: &Words) -> String {
    let mut s = String::new();
    for f in fields(w) {
        s += &format!("{:<13} {:<12} {}\n", f.name, f.value, f.meaning);
    }
    s += &format!("words         {}\n", w.iter().map(|x| format!("{x:04X}")).collect::<Vec<_>>().join(" "));
    s
}

/// Change one setting by its field name, or `wN` (hex word).
pub fn set(w: &mut Words, name: &str, value: &str) -> Result<(), String> {
    let lower = value.trim().to_ascii_lowercase();
    let v = lower.as_str();
    let num = |max: u32| v.parse::<u32>().ok().filter(|n| *n <= max).ok_or_else(|| format!("{v:?}: expected 0 to {max}"));
    let hex = || u16::from_str_radix(v.trim_start_matches("0x"), 16).map_err(|_| format!("{v:?}: expected a hex word"));
    match name {
        "loaders" => {
            let mut off = NO_NETWORK | NO_FLOPPY | NO_HD;
            // "rom" (the ICON's ROM-slot loader) has no ICON2 counterpart: ignored.
            for l in v.split(',').map(str::trim).filter(|l| !l.is_empty() && !matches!(*l, "none" | "rom")) {
                let (_, bit) = LOADER_BITS.iter().find(|(n, _)| *n == l).ok_or_else(|| format!("{l:?}: expected network, hd or floppy"))?;
                off &= !bit;
            }
            w[12] = (w[12] & !(0xF << W12_LOADERS_SHIFT)) | off << W12_LOADERS_SHIFT;
        }
        "card" => {
            let c = CARDS.iter().find(|c| c.0 == v).ok_or_else(|| format!("{v:?}: expected io, video or disk"))?;
            set_card(w, c.1);
        }
        "board" => match v {
            "workstation" => w[2] |= W2_WORKSTATION,
            "fileserver" => w[2] &= !W2_WORKSTATION,
            _ => return Err(format!("{v:?}: expected workstation or fileserver")),
        },
        "ram" => match v {
            "512" => w[0] |= W0_MEM_512,
            "1024" => w[0] &= !W0_MEM_512,
            _ => return Err(format!("{v:?}: expected 512 or 1024")),
        },
        "rtc" => w[1] = if yes_no(v)? { w[1] & !W1_NO_RTC } else { w[1] | W1_NO_RTC },
        "keyboard" | "fpu" => {
            let bit = if name == "keyboard" { W0_NO_KEYBOARD } else { W0_NO_FPU };
            w[0] = if yes_no(v)? { w[0] & !bit } else { w[0] | bit };
        }
        "node" => w[10] = (num(255)? as u16) << 8 | (w[10] & 0xFF),
        "server" => w[10] = (w[10] & 0xFF00) | num(255)? as u16,
        "boot-file" => w[12] = (w[12] & !0x1F) | num(31)? as u16,
        "monitor" => {
            let m = match v {
                "composite" => 1,
                "analog" => 2,
                _ => return Err(format!("{v:?}: expected composite or analog")),
            };
            w[13] = (w[13] & !0x000C) | m << 2;
        }
        "background" => w[15] = hex()?,
        "text" => w[16] = hex()?,
        "serial" => {
            let n: u32 = v.parse().ok().filter(|n| *n <= 999_999_999).ok_or_else(|| format!("{v:?}: expected up to nine digits"))?;
            w[SERIAL_WORDS.0] = (n >> 16) as u16;
            w[SERIAL_WORDS.1] = n as u16;
        }
        _ => {
            if let Some((_, bit, _)) = PORTS.iter().find(|p| p.0 == name) {
                w[1] = if yes_no(v)? { w[1] & !bit } else { w[1] | bit };
            } else if let Some(i) = name.strip_prefix('w').and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < 32) {
                w[i] = hex()?;
            } else {
                return Err(format!("no ICON2 NVRAM setting {name:?}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_card_reads_as_nv_config_lists_it() {
        let w = workstation(24, 1, Variant::Io);
        assert_eq!(w[0] >> 12, 0);
        assert_eq!(w[1] & (W1_SCSI | W1_SERIAL1 | W1_PARALLEL), 0, "I/O card ports installed");
        assert_ne!(w[1] & W1_FLOPPY_PORT, 0);
        let f = fields(&w);
        let get = |n: &str| f.iter().find(|x| x.name == n).unwrap().value.clone();
        assert_eq!((get("card"), get("board"), get("ram"), get("keyboard"), get("scsi")), ("io".into(), "workstation".into(), "1024".into(), "yes".into(), "yes".into()));
        let v = workstation(24, 1, Variant::Video);
        assert_eq!((v[0] >> 12, v[1] & W1_SCSI != 0, v[1] & W1_SERIAL1), (1, true, 0));
        let d = workstation(24, 1, Variant::Disk);
        assert_eq!(d[0] >> 12, 2);
        assert_eq!(d[1] & (W1_SERIAL2 | W1_HD_PORT | W1_FLOPPY_PORT), 0);
        assert_eq!(d[1] & W1_NO_RTC, 0, "a clock");
        assert_eq!((loaders(&w), loaders(&d)), (vec!["network"], vec!["network", "hd"]));
        let mut h = d;
        set(&mut h, "loaders", "hd").unwrap();
        assert_eq!((loaders(&h), h[12] & 0x1F), (vec!["hd"], 16), "the boot type stays");
        let mut x = d;
        set_card(&mut x, Variant::Io);
        assert_eq!((x[1] & W1_NO_RTC, x[1] & W1_SCSI, x[1] & W1_FLOPPY_PORT != 0), (0, 0, true), "the card changes only the ports");
    }

    #[test]
    fn settings_round_trip_through_set_and_the_image() {
        let mut w = workstation(24, 1, Variant::Video);
        for (n, v) in [("boot-file", "16"), ("card", "disk"), ("hard-disk", "yes"), ("node", "30"), ("ram", "512"), ("monitor", "composite"), ("serial", "123456789"), ("text", "0FF0")] {
            set(&mut w, n, v).unwrap();
        }
        let w = from_bin(&to_bin(&w)).unwrap();
        let f = fields(&w);
        let get = |n: &str| f.iter().find(|x| x.name == n).unwrap().value.clone();
        assert_eq!(card(&w), Some(Variant::Disk));
        assert_eq!(get("boot-file"), "16");
        assert_eq!((get("hard-disk"), get("node"), get("ram"), get("monitor"), get("serial"), get("text")),
                   ("yes".into(), "30".into(), "512".into(), "composite".into(), "123456789".into(), "0FF0".into()));
        assert!(set(&mut w.clone(), "card", "cga").is_err());
    }
}
