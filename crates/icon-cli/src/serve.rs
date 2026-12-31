//! `icon-cli serve`: a headless ICON network driven over a control socket.
//! Use the `icon-ci` client.
//!
//! Protocol: one JSON object per line, `{"cmd": "...", "args": {...}}`; each
//! gets one reply line `{"ok": true, "data": ...}` or `{"ok": false,
//! "error": "..."}`. Emulated time only advances while a command runs, so a
//! scripted session is deterministic.
//!
//! With `--hub ADDR` or `--join ADDR` the network is part of a larger one
//! (ARCNET over IP, docs/NETWORK.md): time runs with the clock, commands
//! come in on a separate thread, and other processes' stations share the
//! segment.

use icon_core::devices::wd1002::{Disk, HD_10MB, HD_64MB};
use icon_core::files::{self, qnx2fs};
use icon_core::nvconfig;
use icon_core::session::{Rig, FILESERVER};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use crate::host::{UnixListener, UnixStream};

struct Server {
    rig: Rig,
    /// Disks to attach the next time the fileserver powers on.
    hd: Option<Vec<u8>>,
    floppy: Option<Disk>,
    quit: bool,
}

pub fn main(argv: Vec<String>) {
    let mut socket = std::env::var("ICON_CI_SOCKET").unwrap_or_else(|_| crate::host::default_socket());
    let mut rom = crate::host::default_rom();
    let (mut hd, mut floppy, mut workstations, mut ram_kb) = (None, None, 1usize, 512u32);
    let mut nvram: Vec<(usize, String)> = Vec::new();
    let (mut hub, mut join): (Option<String>, Option<String>) = (None, None);
    let mut identity: Option<String> = None;
    // --rom is used by every machine unless --fs-rom / --ws-rom override it.
    let (mut fs_rom, mut ws_rom): (Option<String>, Option<String>) = (None, None);
    let mut it = argv.into_iter();
    while let Some(k) = it.next() {
        let mut v = || it.next().unwrap_or_else(|| panic!("missing value for {k}"));
        match k.as_str() {
            "--socket" => socket = v(),
            "--rom" => rom = v(),
            "--fs-rom" => fs_rom = Some(v()),
            "--ws-rom" => ws_rom = Some(v()),
            "--hd" => hd = Some(std::fs::read(v()).expect("read hard disk image")),
            "--floppy" => floppy = Some(crate::floppy_or_exit(&v())),
            "--workstations" => workstations = v().parse().expect("number"),
            "--ram-kb" => ram_kb = v().parse().expect("number"),
            "--hub" => hub = Some(v()),
            "--join" => join = Some(v()),
            "--identity" => identity = Some(v()),
            "--nvram" => {
                let s = v();
                let (slot, path) = s.split_once('=').expect("--nvram SLOT=FILE");
                nvram.push((slot.parse().expect("--nvram SLOT=FILE: slot number"), path.to_string()));
            }
            "-h" | "--help" => {
                println!("icon-cli serve [--socket {}] [--rom F] [--fs-rom F] [--ws-rom F] [--hd IMG] [--floppy IMG] [--workstations N] [--ram-kb 512|1024] [--nvram SLOT=FILE ...] [--hub ADDR:PORT [--identity FILE] | --join HOST:PORT]", crate::host::default_socket());
                return;
            }
            _ => panic!("unknown serve argument {k}"),
        }
    }
    let read = |f: &str| std::fs::read(f).unwrap_or_else(|e| panic!("read ROM {f}: {e}"));
    let mut rig = Rig::new(&read(fs_rom.as_deref().unwrap_or(&rom)), workstations).expect("fileserver ROM");
    if fs_rom.is_some() || ws_rom.is_some() {
        let ws = read(ws_rom.as_deref().unwrap_or(&rom));
        if ws.len() != 0x8000 {
            panic!("workstation ROM must be the 32 KB interleaved image");
        }
        rig.workstation_rom = Some(ws);
    }
    rig.ram_kb = ram_kb;
    rig.clock = crate::local_now;
    for (slot, path) in nvram {
        let w = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| nvconfig::from_bin(&b)).unwrap_or_else(|e| panic!("--nvram {path}: {e}"));
        rig.set_nvram(slot, Some(w)).unwrap_or_else(|e| panic!("--nvram {slot}={path}: {e}"));
    }
    let mut server = Server { rig, hd, floppy, quit: false };
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).unwrap_or_else(|e| panic!("bind {socket}: {e}"));
    eprintln!("icon-cli serve: listening on {socket} ({} slots: fileserver + {workstations} workstations)", server.rig.slots());
    if hub.is_some() || join.is_some() {
        if hub.is_some() && join.is_some() {
            panic!("--hub and --join can't be used together");
        }
        server.realtime(listener, hub, join, identity);
        let _ = std::fs::remove_file(&socket);
        return;
    }
    for stream in listener.incoming() {
        match stream {
            Ok(s) => server.handle(s),
            Err(e) => eprintln!("accept: {e}"),
        }
        if server.quit {
            break;
        }
    }
    let _ = std::fs::remove_file(&socket);
}

/// Local wall-clock time, as the ICON keeps it (see `crate::local_now`).
fn now_secs() -> i64 {
    crate::local_now()
}

/// A control-socket request, handed to the emulation thread.
type Request = (String, Value, std::sync::mpsc::Sender<Value>);

impl Server {
    /// ARCNET over IP: run with the clock, take commands from a thread, and
    /// accept remote stations (`hub`) or join a hub (`join`).
    fn realtime(&mut self, listener: UnixListener, hub: Option<String>, join: Option<String>, identity: Option<String>) {
        use icon_core::iplink::Peer;
        use icon_core::iplink_secure::{fingerprint, Identity, SecureWire};
        // The hub's identity: kept in --identity FILE (made if missing), else new each run.
        let id = hub.as_ref().map(|_| match &identity {
            Some(f) => std::fs::read_to_string(f).ok().and_then(|t| Identity::from_hex(&t)).unwrap_or_else(|| {
                let id = Identity::generate().expect("identity");
                std::fs::write(f, id.to_hex()).unwrap_or_else(|e| panic!("--identity {f}: {e}"));
                id
            }),
            None => Identity::generate().expect("identity"),
        });
        let tcp = hub.as_deref().map(|a| {
            let l = std::net::TcpListener::bind(a).unwrap_or_else(|e| panic!("--hub {a}: {e}"));
            l.set_nonblocking(true).expect("non-blocking listener");
            eprintln!("icon-cli serve: ARCNET hub on {a}, encrypted; identity {}", id.as_ref().map(|i| fingerprint(&i.public)).unwrap_or_default());
            l
        });
        if let Some(a) = join.as_deref() {
            let s = std::net::TcpStream::connect(a).unwrap_or_else(|e| panic!("--join {a}: {e}"));
            let tcp = crate::tcpwire::TcpWire::new(s).expect("socket options");
            let (wire, _) = SecureWire::initiator(tcp, None).expect("encryption");
            let mut up = Peer::new(Box::new(wire), a);
            let want = (1..self.rig.slots()).count().max(1) as u8;
            up.send(&icon_core::iplink::Msg::Join { want, icon2: false, name: "icon-cli".into() });
            self.rig.lan.uplink = Some(up);
            eprintln!("icon-cli serve: joined the ARCNET hub at {a}");
        }
        self.rig.lan.auto_handshake = true;
        self.rig.lan.keep_pace = true;
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let mut out = stream.try_clone().expect("clone stream");
                    for line in BufReader::new(stream).lines() {
                        let Ok(line) = line else { break };
                        if line.trim().is_empty() {
                            continue;
                        }
                        let reply = match serde_json::from_str::<Value>(&line) {
                            Ok(req) => {
                                let (rtx, rrx) = std::sync::mpsc::channel();
                                let cmd = req["cmd"].as_str().unwrap_or("").to_string();
                                let args = req.get("args").cloned().unwrap_or(json!({}));
                                if tx.send((cmd, args, rtx)).is_err() {
                                    break;
                                }
                                rrx.recv().unwrap_or(json!({"ok": false, "error": "server stopped"}))
                            }
                            Err(e) => json!({"ok": false, "error": format!("bad JSON: {e}")}),
                        };
                        if writeln!(out, "{reply}").is_err() {
                            break;
                        }
                    }
                });
            }
        });
        // Every frame of every machine at the wall clock's pace, commands included.
        let frame = std::time::Duration::from_secs_f64(1.0 / 60.0);
        let mut next = std::time::Instant::now();
        self.rig.on_frame = Some(Box::new(move || {
            next += frame;
            let now = std::time::Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else if now - next > frame * 30 {
                next = now; // fell behind: don't race to catch up
            }
        }));
        while !self.quit {
            if let Some(l) = &tcp {
                while let Ok((s, addr)) = l.accept() {
                    match crate::tcpwire::TcpWire::new(s).map_err(|e| e.to_string()).and_then(|t| SecureWire::responder(t, id.as_ref().expect("hub identity")).map(|(w, _)| w)) {
                        Ok(w) => {
                            eprintln!("ARCNET link from {addr}");
                            self.rig.lan.peers.push(Peer::new(Box::new(w), &addr.to_string()));
                        }
                        Err(e) => eprintln!("ARCNET link from {addr}: {e}"),
                    }
                }
            }
            while let Ok((cmd, args, reply)) = rx.try_recv() {
                let r = match self.dispatch(&cmd, &args) {
                    Ok(data) => json!({"ok": true, "data": data}),
                    Err(e) => json!({"ok": false, "error": e}),
                };
                let _ = reply.send(r);
            }
            self.rig.step();
        }
    }

    /// The current image of `a["disk"]` ("fd" or "hd"): what the running
    /// fileserver holds, else what it will get at its next power-on.
    fn disk_image(&self, a: &Value) -> Result<Vec<u8>, String> {
        match a["disk"].as_str().unwrap_or("hd") {
            "fd" => self.diskette().map(|d| d.data.clone()).ok_or_else(|| "no diskette".into()),
            "hd" => self
                .rig
                .hard_disk()
                .or_else(|| self.hd.clone().map(|d| Disk::hard_auto(d).data))
                .ok_or_else(|| "no hard disk".into()),
            d => Err(format!("unknown disk {d:?} (fd or hd)")),
        }
    }

    /// The disk image and the byte offset of the QNX volume `a["part"]` in it.
    fn volume(&self, a: &Value) -> Result<(Vec<u8>, u64), String> {
        let img = self.disk_image(a)?;
        let off = files::select(&img, a["part"].as_u64().unwrap_or(0) as usize)?;
        Ok((img, off))
    }

    /// Change a disk with `f(image, volume offset)`, keeping the result.
    fn edit<T>(&mut self, a: &Value, f: impl FnOnce(&mut Vec<u8>, u64) -> qnx2fs::Result<T>) -> Result<T, String> {
        let fd = a["disk"].as_str() == Some("fd");
        if fd && self.diskette().is_some_and(|d| d.write_protected) {
            return Err("The diskette is write-protected".into());
        }
        let running = self.rig.machine(FILESERVER).is_ok();
        let on: Vec<usize> = (0..self.rig.slots()).filter(|&i| self.rig.machine(i).is_ok()).collect();
        if !fd && !on.is_empty() {
            let slots: Vec<String> = on.iter().map(|i| i.to_string()).collect();
            return Err(format!(
                "the hard disk is read-only while any machine is on (on: slot {}); switch them off first (power N off)",
                slots.join(", ")
            ));
        }
        let (mut img, off) = self.volume(a)?;
        let out = f(&mut img, off).map_err(|x| x.to_string())?;
        if !fd {
            self.hd = Some(img);
        } else if running {
            // As swapping diskettes by hand: out, then back in with the change.
            self.rig.insert_floppy(Some(img)).map_err(|x| x.to_string())?;
        } else {
            self.floppy = Some(Disk::floppy_from_image(img).ok_or("Unknown diskette size")?);
        }
        Ok(out)
    }

    fn handle(&mut self, stream: UnixStream) {
        let mut out = stream.try_clone().expect("clone stream");
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Value>(&line) {
                Ok(req) => {
                    let cmd = req["cmd"].as_str().unwrap_or("").to_string();
                    let args = req.get("args").cloned().unwrap_or(json!({}));
                    match self.dispatch(&cmd, &args) {
                        Ok(data) => json!({"ok": true, "data": data}),
                        Err(e) => json!({"ok": false, "error": e}),
                    }
                }
                Err(e) => json!({"ok": false, "error": format!("bad JSON: {e}")}),
            };
            if writeln!(out, "{reply}").is_err() || self.quit {
                break;
            }
        }
    }

    fn diskette(&self) -> Option<&Disk> {
        match self.rig.machine(FILESERVER) {
            Ok(m) => m.board.wd.drives[3].as_ref(),
            Err(_) => self.floppy.as_ref(),
        }
    }

    fn swap_diskette(&mut self, disk: Option<Disk>) {
        if let Ok(m) = self.rig.machine_mut(FILESERVER) {
            m.board.insert_floppy(disk);
        } else {
            self.floppy = disk;
        }
    }

    fn dispatch(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let slot = || a["slot"].as_u64().unwrap_or(0) as usize;
        let s = |k: &str| a[k].as_str().map(str::to_string).ok_or_else(|| format!("missing argument {k}"));
        let read = |k: &str| -> Result<Vec<u8>, String> {
            let p = a[k].as_str().ok_or_else(|| format!("missing argument {k}"))?;
            std::fs::read(p).map_err(|e| format!("{p}: {e}"))
        };
        let e = |x: icon_core::session::SessionError| x.to_string();
        match cmd {
            "ping" => Ok(json!("pong")),
            "status" => Ok(json!({
                "slots": self.rig.slots(),
                "powered": (0..self.rig.slots()).map(|i| self.rig.machine(i).is_ok()).collect::<Vec<_>>(),
                "seconds": self.rig.seconds(),
                "packets": self.rig.lan.packets,
                "hard_disk_attached": self.rig.hard_disk().is_some() || self.hd.is_some(),
            })),
            "hd-load" => {
                self.hd = Some(read("path")?);
                Ok(json!("hard disk will be attached at the next fileserver power-on"))
            }
            "hd-new" => {
                let size = a["size"].as_str().unwrap_or("10mb").to_ascii_lowercase();
                let (c, h, sec) = match size.as_str() {
                    "64mb" => HD_64MB,
                    "10mb" => HD_10MB,
                    other => {
                        // Larger: a release 5.00 disk, partitioned and formatted, with nothing on it.
                        let mb: u32 = other.trim_end_matches("mb").parse().map_err(|_| format!("hd-new takes 10mb, 64mb or a size such as 256mb, not {other}"))?;
                        self.hd = Some(icon_core::lexicon::blank_disk(mb)?);
                        return Ok(json!(format!("empty {mb} MB release 5.00 disk (8 heads x 32 sectors) will be attached at the next fileserver power-on")));
                    }
                };
                self.hd = Some(Disk::blank_hard(c, h, sec).data);
                Ok(json!(format!("blank {c}x{h}x{sec} disk will be attached at the next fileserver power-on")))
            }
            "floppy" => {
                let img = if a["path"].is_null() { None } else { Some(crate::read_floppy(&s("path")?)?) };
                self.swap_diskette(img);
                Ok(json!("ok"))
            }
            "floppy-new" => {
                let kb = a["kb"].as_u64().unwrap_or(640) as u32;
                let img = Some(Disk::floppy_from_image(icon_core::hd_diskettes::blank_diskette(kb)?).ok_or("Unknown diskette size")?);
                self.swap_diskette(img);
                Ok(json!(format!("blank pre-formatted {kb}K diskette inserted")))
            }
            "power" => {
                let on = a["on"].as_bool().unwrap_or(true);
                let n = slot();
                if !on {
                    if n == FILESERVER {
                        // Keep the disks for the next power-on.
                        if let Ok(m) = self.rig.machine(FILESERVER) {
                            self.hd = m.board.wd.drives[0].as_ref().map(|d| d.data.clone());
                            self.floppy = m.board.wd.drives[3].clone();
                        }
                    }
                    self.rig.power_off(n);
                    return Ok(json!("off"));
                }
                if n == FILESERVER {
                    self.rig.power_on_with_disk(self.hd.clone(), self.floppy.clone()).map_err(e)?;
                } else {
                    self.rig.power_on_workstation(n).map_err(e)?;
                }
                if a["wait"].as_bool().unwrap_or(true) {
                    self.rig.wait_login(n).map_err(e)?;
                }
                Ok(json!({"slot": n, "seconds": self.rig.seconds()}))
            }
            "nvram" => {
                let n = slot();
                if n >= self.rig.slots() {
                    return Err(format!("no slot {n}"));
                }
                match a["action"].as_str().unwrap_or("show") {
                    "show" => {}
                    "set" => {
                        let mut w = self.rig.nvram_words(n);
                        let sets: Vec<&str> = a["set"].as_array().map(|v| v.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                        if sets.is_empty() {
                            return Err("set needs NAME=VALUE".into());
                        }
                        nvconfig::apply(&mut w, sets)?;
                        self.rig.set_nvram(n, Some(w)).map_err(e)?;
                    }
                    "load" => {
                        let w = nvconfig::from_bin(&read("path")?)?;
                        self.rig.set_nvram(n, Some(w)).map_err(e)?;
                    }
                    "save" => {
                        let p = s("path")?;
                        std::fs::write(&p, nvconfig::to_bin(&self.rig.nvram_words(n))).map_err(|x| format!("{p}: {x}"))?;
                    }
                    "reset" => self.rig.set_nvram(n, None).map_err(e)?,
                    x => return Err(format!("unknown nvram action {x:?} (show, set, load, save, reset)")),
                }
                let w = self.rig.nvram_words(n);
                Ok(json!({
                    "slot": n,
                    "own": self.rig.nvram[n].is_some(),
                    "words": nvconfig::to_hex(&w),
                    "report": nvconfig::report(&w),
                    "note": if self.rig.machine(n).is_ok() && a["action"].as_str().is_some_and(|x| x != "show" && x != "save") { "the machine is on: the ROM reads the NVRAM at the next power-on" } else { "" },
                }))
            }
            "printouts" => Ok(json!(self
                .rig
                .printouts
                .iter()
                .enumerate()
                .map(|(i, p)| json!({"index": i, "slot": p.slot, "bytes": p.data.len(), "seconds": p.seconds, "pages": icon_printer::interpret(&p.data).pages.len()}))
                .collect::<Vec<_>>())),
            "printout" => {
                let i = a["index"].as_u64().unwrap_or(0) as usize;
                let p = self.rig.printouts.get(i).ok_or_else(|| format!("no printout {i}"))?;
                let opt = icon_printer::Options::parse(a["style"].as_str().unwrap_or("authentic"), a["green_bar"].as_bool().unwrap_or(false), a["worn"].as_bool().unwrap_or(false), a["tractor"].as_bool().unwrap_or(false))?;
                let doc = icon_printer::interpret(&p.data);
                let path = s("path")?;
                std::fs::write(&path, icon_printer::pdf(&doc, &opt)).map_err(|x| format!("{path}: {x}"))?;
                Ok(json!({"path": path, "pages": doc.pages.len()}))
            }
            "printer" => {
                let n = slot();
                let on = a["on"].as_bool().unwrap_or(true);
                *self.rig.printers.get_mut(n).ok_or_else(|| format!("no slot {n}"))? = on;
                if let Ok(m) = self.rig.machine_mut(n) {
                    m.board.parallel.online = on;
                }
                Ok(json!(format!("slot {n}: {}", if on { "printer attached" } else { "no printer" })))
            }
            "printout-raw" => {
                let i = a["index"].as_u64().unwrap_or(0) as usize;
                let p = self.rig.printouts.get(i).ok_or_else(|| format!("no printout {i}"))?;
                let path = s("path")?;
                std::fs::write(&path, &p.data).map_err(|x| format!("{path}: {x}"))?;
                Ok(json!({"path": path, "bytes": p.data.len()}))
            }
            "add-workstation" => Ok(json!({"slot": self.rig.add_workstation(), "node": 15 + self.rig.slots() - 1})),
            "login" => {
                let user = a["user"].as_str().unwrap_or("root");
                let pass = a["password"].as_str().unwrap_or("superuser");
                self.rig.login(slot(), user, pass).map_err(e)?;
                Ok(json!("logged in"))
            }
            "run" => {
                if let Some(t) = a["timeout"].as_f64() {
                    self.rig.command_timeout = t;
                }
                let out = self.rig.run(slot(), &s("command")?).map_err(e)?;
                Ok(json!({"output": out}))
            }
            "type" => {
                self.rig.type_text(slot(), &s("text")?).map_err(e)?;
                Ok(json!("ok"))
            }
            "key" => {
                self.rig.key(slot(), a["code"].as_u64().ok_or("missing code")? as u8).map_err(e)?;
                Ok(json!("ok"))
            }
            "mouse" => {
                self.rig.trackball(slot(), a["dx"].as_i64().unwrap_or(0) as i32, a["dy"].as_i64().unwrap_or(0) as i32).map_err(e)?;
                Ok(json!("ok"))
            }
            "click" => {
                // Press and release the left (or right) ACTION key.
                let code = if a["button"].as_str() == Some("right") { 0x52 } else { 0x45 };
                self.rig.key(slot(), code).map_err(e)?;
                self.rig.idle(0.1);
                self.rig.key(slot(), code | 0x80).map_err(e)?;
                Ok(json!("ok"))
            }
            "wait-text" => {
                let text = s("text")?;
                let t = a["timeout"].as_f64().unwrap_or(120.0);
                self.rig.wait_for(slot(), |scr| scr.contains(text.as_str()), &text, t).map_err(e)?;
                Ok(json!("found"))
            }
            "idle" => {
                self.rig.idle(a["seconds"].as_f64().unwrap_or(1.0));
                Ok(json!({"seconds": self.rig.seconds()}))
            }
            "screen" => Ok(json!({"text": self.rig.screen(slot()).map_err(e)?})),
            "transcript" => Ok(json!({"text": self.rig.transcript(slot())})),
            "speech-wav" => {
                // The speech chip's recent output as an 8 kHz mono WAV file.
                let path = s("path")?;
                let pcm = self.rig.machine_mut(slot()).map_err(e)?.board.take_speech_samples();
                let peak = pcm.iter().map(|&v| (v as i32).abs()).max().unwrap_or(0);
                let mut wav = Vec::with_capacity(44 + pcm.len() * 2);
                let n = (pcm.len() * 2) as u32;
                wav.extend_from_slice(b"RIFF");
                wav.extend_from_slice(&(36 + n).to_le_bytes());
                wav.extend_from_slice(b"WAVEfmt ");
                for v in [16u32, 0x0001_0001, 8000, 16000, 0x0010_0002] {
                    wav.extend_from_slice(&v.to_le_bytes());
                }
                wav.extend_from_slice(b"data");
                wav.extend_from_slice(&n.to_le_bytes());
                pcm.iter().for_each(|v| wav.extend_from_slice(&v.to_le_bytes()));
                std::fs::write(&path, wav).map_err(|x| x.to_string())?;
                Ok(json!({"path": path, "samples": pcm.len(), "peak": peak}))
            }
            "icon2" => {
                let k = a["k"].as_u64().unwrap_or(0) as usize;
                if a["on"].as_bool().unwrap_or(true) {
                    let node = a["node"].as_u64().unwrap_or(24) as u8;
                    use icon_core::icon2::{rom_with_nvram, workstation_nvram, Icon2};
                    let card = match a["card"].as_str().unwrap_or("io") {
                        "io" => icon_core::icon2::Variant::Io,
                        "disk" => icon_core::icon2::Variant::Disk,
                        _ => icon_core::icon2::Variant::Video,
                    };
                    let mut nv = workstation_nvram(node, 1, card);
                    let atdisk = a["atdisk"].as_str();
                    if atdisk.is_some() {
                        // A disk to boot: the hard disk only (made with `icon-cli disk IMG icon2 OUT`).
                        icon_core::icon2nv::set(&mut nv, "loaders", "hd")?;
                    }
                    // Raw NVRAM words, "wN=HEX,...", to try settings by hand.
                    for set in a["nv"].as_str().unwrap_or("").split(',').filter(|s| !s.is_empty()) {
                        let word = set.strip_prefix('w').and_then(|s| s.split_once('=')).and_then(|(n, v)| Some((n.parse::<usize>().ok().filter(|n| *n < nv.len())?, u16::from_str_radix(v, 16).ok()?)));
                        let (n, v) = word.ok_or(format!("{set:?} is not wN=HEX (N 0 to 31)"))?;
                        nv[n] = v;
                    }
                    let mut m = Icon2::new(rom_with_nvram(nv));
                    m.board.variant = card;
                    if let Some(p) = atdisk {
                        let data = std::fs::read(p).map_err(|e| format!("{p}: {e}"))?;
                        m.board.atdisk = Some(icon_core::devices::atdisk::AtDisk::from_image(data));
                    }
                    if let Some(iso) = a["cdrom"].as_str() {
                        let data = std::fs::read(iso).map_err(|e| format!("{iso}: {e}"))?;
                        m.board.attach_scsi_cdrom(a["scsi_id"].as_u64().unwrap_or(1) as usize, data);
                    }
                    m.board.set_clock(icon_core::devices::rtc::icon_time(crate::local_now()));
                    self.rig.lan.power_on_icon2(k, m);
                    Ok(json!(if atdisk.is_some() {
                        format!("ICON2 {k} on as node {node}, booting from its hard disk")
                    } else {
                        format!("ICON2 {k} on as node {node}, booting from node 1")
                    }))
                } else {
                    if let Some(m) = self.rig.lan.icon2.get_mut(k) {
                        *m = None;
                    }
                    Ok(json!(format!("ICON2 {k} off")))
                }
            }
            "icon2-hd-save" => {
                let k = a["k"].as_u64().unwrap_or(0) as usize;
                let path = s("path")?;
                let m = self.rig.lan.icon2.get(k).and_then(|m| m.as_ref()).ok_or(format!("ICON2 {k} is off"))?;
                let d = m.board.atdisk.as_ref().ok_or(format!("ICON2 {k} has no hard disk"))?;
                std::fs::write(&path, &d.data).map_err(|e| format!("{path}: {e}"))?;
                Ok(json!({"path": path, "bytes": d.data.len()}))
            }
            "icon2-type" => {
                let k = a["k"].as_u64().unwrap_or(0) as usize;
                let m = self.rig.lan.icon2.get_mut(k).and_then(|m| m.as_mut()).ok_or(format!("ICON2 {k} is off"))?;
                m.board.type_text(&s("text")?);
                Ok(json!("ok"))
            }
            // Sound: `start` forgets what was played so far, `save FILE.wav`
            // writes what was played since (mono, 16-bit, 22050 Hz).
            "icon2-audio" => {
                let k = a["k"].as_u64().unwrap_or(0) as usize;
                let m = self.rig.lan.icon2.get_mut(k).and_then(|m| m.as_mut()).ok_or(format!("ICON2 {k} is off"))?;
                match a["what"].as_str().unwrap_or("") {
                    "start" => {
                        m.board.audio_restart();
                        Ok(json!("recording"))
                    }
                    "save" => {
                        let path = s("path")?;
                        let rate = 22050u32;
                        let samples = m.board.take_audio(rate);
                        write_wav(&path, rate, &samples)?;
                        Ok(json!({"path": path, "samples": samples.len(), "rate": rate}))
                    }
                    _ => Err("icon2-audio K start|save FILE.wav".into()),
                }
            }
            // The same for an ICON: its speaker, speech and MIDI.
            "audio" => {
                let b = &mut self.rig.machine_mut(slot()).map_err(e)?.board;
                match a["what"].as_str().unwrap_or("") {
                    "start" => {
                        b.audio_restart();
                        Ok(json!("recording"))
                    }
                    "save" => {
                        let (path, rate) = (s("path")?, 22050u32);
                        let samples = b.take_audio(rate);
                        write_wav(&path, rate, &samples)?;
                        Ok(json!({"path": path, "samples": samples.len(), "rate": rate}))
                    }
                    _ => Err("audio SLOT start|save FILE.wav".into()),
                }
            }
            // Play the MIDI keyboard: bytes in hex.
            "midi-in" | "icon2-midi-in" => {
                let bytes = s("bytes")?.split_whitespace().map(|b| u8::from_str_radix(b, 16).map_err(|_| format!("{b:?} is not a hex byte"))).collect::<Result<Vec<u8>, _>>()?;
                if cmd == "midi-in" {
                    self.rig.machine_mut(slot()).map_err(e)?.board.midi_in(&bytes);
                } else {
                    let k = a["k"].as_u64().unwrap_or(0) as usize;
                    self.rig.lan.icon2.get_mut(k).and_then(|m| m.as_mut()).ok_or(format!("ICON2 {k} is off"))?.board.midi_in(&bytes);
                }
                Ok(json!("ok"))
            }
            "midi" => Ok(json!(midi_log(&self.rig.machine(slot()).map_err(e)?.board.midi))),
            // ICON2 key numbers (hex, bit 7 = release; docs/icon2_hardware.md
            // §11): a lone key is pressed and released, e.g. 4A = F1.
            "icon2-key" => {
                let k = a["k"].as_u64().unwrap_or(0) as usize;
                let m = self.rig.lan.icon2.get_mut(k).and_then(|m| m.as_mut()).ok_or(format!("ICON2 {k} is off"))?;
                let codes: Vec<u8> = a["keys"].as_str().unwrap_or("").split(|c: char| c == ',' || c == ' ').filter_map(|x| u8::from_str_radix(x.trim(), 16).ok()).collect();
                if let [one] = codes.as_slice() {
                    m.board.tap(*one);
                } else {
                    for c in codes {
                        if c & 0x80 != 0 {
                            m.board.kbd_queue.extend([icon_core::icon2::keys::BREAK, c & 0x7F]);
                        } else {
                            m.board.kbd_queue.push_back(c);
                        }
                    }
                }
                Ok(json!("ok"))
            }
            // Debugging a stuck ICON2: `watch` HEX,… linear addresses (the
            // ROM's int 5Ch entry is FF000), `profile` starts counting where
            // the CPU runs, `dump` reports both and clears them.
            "icon2-debug" => {
                let k = a["k"].as_u64().unwrap_or(0) as usize;
                let m = self.rig.lan.icon2.get_mut(k).and_then(|m| m.as_mut()).ok_or(format!("ICON2 {k} is off"))?;
                match a["what"].as_str().unwrap_or("dump") {
                    "watch" => {
                        m.watch = a["arg"].as_str().unwrap_or("").split(',').filter_map(|x| u32::from_str_radix(x.trim(), 16).ok()).collect();
                        m.watch_log.clear();
                        Ok(json!(format!("watching {} addresses", m.watch.len())))
                    }
                    "mem" => {
                        // SEG:OFF[:LEN] (hex): bytes of RAM, as hex.
                        let p: Vec<usize> = a["arg"].as_str().unwrap_or("").split(':').filter_map(|x| usize::from_str_radix(x, 16).ok()).collect();
                        let (at, len) = match p.as_slice() {
                            [seg, off, len, ..] => ((seg << 4) + off, *len),
                            [seg, off] => ((seg << 4) + off, 0x100),
                            _ => return Err("mem SEG:OFF[:LEN]".into()),
                        };
                        let ram = &m.board.ram;
                        let b = ram.get(at..(at + len).min(ram.len())).unwrap_or(&[]);
                        Ok(json!(b.iter().map(|x| format!("{x:02x}")).collect::<String>()))
                    }
                    "video" => {
                        let b = &m.board;
                        let p = |x: u16| b.ports.get(&x).copied().unwrap_or(0);
                        Ok(json!(format!("F700 {:02X} F708 {:02X}{:02X} trap F720 {:04X} pending {} keyboard{} queue {} waiting {:?} sound F7E0 {:02X} E2 {:02X} E4 {:02X} E6 {:02X} sent {:02X?}", p(0xF700), p(0xF709), p(0xF708), b.trap_ctl, b.traps.len(), if b.kbd_xt { " XT" } else { "" }, b.kbd_queue.len(), b.kbd_byte, p(0xF7E0), p(0xF7E2), p(0xF7E4), p(0xF7E6), b.kbd_sent)))
                    }
                    "midi" => {
                        // The last bytes sent to the MIDI synthesizer, with the time in seconds.
                        Ok(json!(midi_log(&m.board.midi)))
                    }
                    "traps" => {
                        let l: Vec<String> = m.board.trap_log.drain(..).map(|(p, r, d, (cs, ip))| format!("{p:04X} {} {d:04X} at {cs:04X}:{ip:04X}", if r { "in " } else { "out" })).collect();
                        Ok(json!(l))
                    }
                    "atlog" => {
                        // The AT disk's last commands: (command, cylinder, head, sector, count).
                        let d = m.board.atdisk.as_mut().ok_or("no AT disk")?;
                        let n = d.log.len();
                        let tail: Vec<String> = d.log[n.saturating_sub(60)..].iter().map(|(c, cy, h, s, k)| format!("{c:02X} {cy}/{h}/{s} x{k}")).collect();
                        d.log.clear();
                        Ok(json!({"commands": n, "last": tail}))
                    }
                    "poke" => {
                        // SEG:OFF:HEXBYTES: write bytes to RAM.
                        let p: Vec<&str> = a["arg"].as_str().unwrap_or("").split(':').collect();
                        let [seg, off, hex] = p.as_slice() else { return Err("poke SEG:OFF:HEXBYTES".into()) };
                        let at = (usize::from_str_radix(seg, 16).map_err(|x| x.to_string())? << 4) + usize::from_str_radix(off, 16).map_err(|x| x.to_string())?;
                        let bytes: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect();
                        for (i, b) in bytes.iter().enumerate() {
                            if let Some(x) = m.board.ram.get_mut(at + i) {
                                *x = *b;
                            }
                        }
                        Ok(json!(format!("{} bytes", bytes.len())))
                    }
                    "regs" => {
                        let r = m.cpu.regs();
                        Ok(json!(format!("{r:04X?}")))
                    }
                    "profile" => {
                        m.profile = Some(Default::default());
                        Ok(json!("profiling"))
                    }
                    _ => {
                        let mut prof: Vec<((u16, u16), u64)> = m.profile.take().unwrap_or_default().into_iter().collect();
                        prof.sort_by(|x, y| y.1.cmp(&x.1));
                        let total: u64 = prof.iter().map(|p| p.1).sum();
                        let top: Vec<String> = prof.iter().take(40).map(|((cs, ip), n)| format!("{cs:04X}:{ip:04X} {:.1}%", *n as f64 * 100.0 / total.max(1) as f64)).collect();
                        let ram = &m.board.ram;
                        let w = |a: usize| ram.get(a..a + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
                        let log: Vec<String> = m.watch_log.iter().rev().take(300).rev().map(|(c, pc, r)| {
                            let sp = ((r.ss as usize) << 4) + r.sp as usize;
                            format!("t={:.3} {pc:05X} ax={:04X} bx={:04X} cx={:04X} dx={:04X} ds={:04X} es={:04X} from {:04X}:{:04X} stack {:04X} {:04X} {:04X} {:04X} {:04X} {:04X}",
                                *c as f64 / 7_159_090.0, r.ax, r.bx, r.cx, r.dx, r.ds, r.es, w(sp + 2), w(sp), w(sp + 6), w(sp + 8), w(sp + 0x0A), w(sp + 0x0C), w(sp + 0x0E), w(sp + 0x10))
                        }).collect();
                        m.watch_log.clear();
                        Ok(json!({"profile": top, "watch": log}))
                    }
                }
            }
            "icon2-mouse" => {
                // The trackball's packets (a = X right, b = Y up), then a tap
                // of its first button, key 56h (docs/icon2_hardware.md §11).
                let k = a["k"].as_u64().unwrap_or(0) as usize;
                let m = self.rig.lan.icon2.get_mut(k).and_then(|m| m.as_mut()).ok_or(format!("ICON2 {k} is off"))?;
                m.board.trackball_raw(a["dx"].as_i64().unwrap_or(0) as i32, -(a["dy"].as_i64().unwrap_or(0) as i32));
                if a["click"].as_bool().unwrap_or(false) {
                    m.board.tap(0x56);
                }
                Ok(json!("ok"))
            }
            "icon2-screen" => {
                let k = a["k"].as_u64().unwrap_or(0) as usize;
                let m = self.rig.lan.icon2.get(k).and_then(|m| m.as_ref()).ok_or(format!("ICON2 {k} is off"))?;
                Ok(json!(m.board.screen_text()))
            }
            "icon2-screenshot" => {
                let k = a["k"].as_u64().unwrap_or(0) as usize;
                let path = s("path")?;
                let m = self.rig.lan.icon2.get(k).and_then(|m| m.as_ref()).ok_or(format!("ICON2 {k} is off"))?;
                let ppm = icon_core::icon2::ppm_line_doubled(&if a["corrected"] == true { m.board.render_corrected() } else { m.board.render_rgba() });
                std::fs::write(&path, ppm).map_err(|x| x.to_string())?;
                Ok(json!({"path": path, "format": "ppm"}))
            }
            "screenshot" => {
                let path = s("path")?;
                // 640x240, each line written twice: the monitor's 4:3 picture.
                let b = &self.rig.machine(slot()).map_err(e)?.board;
                let rgba = if a["corrected"] == true { b.render_corrected() } else { b.render_rgba() };
                let ppm = icon_core::icon2::ppm_line_doubled(&rgba);
                std::fs::write(&path, ppm).map_err(|x| x.to_string())?;
                Ok(json!({"path": path, "format": "ppm"}))
            }
            "hd-save" => {
                let path = s("path")?;
                let d = self.rig.hard_disk().or_else(|| self.hd.clone()).ok_or("no hard disk")?;
                std::fs::write(&path, d).map_err(|x| x.to_string())?;
                Ok(json!({"path": path}))
            }
            "floppy-save" => {
                let path = s("path")?;
                let d = self.diskette().ok_or("no diskette")?;
                crate::save_floppy(&path, &d.data)?;
                Ok(json!({"path": path}))
            }
            // Files on the fileserver's disks. `disk` is "fd" or "hd"; `part`
            // picks a hard-disk partition (default the first). Reads see the
            // disk as the running machine holds it. A diskette can be written
            // any time (it is swapped out and back in); the hard disk only
            // while every machine is off, since QNX caches it.
            "files" => {
                let (img, off) = self.volume(a)?;
                let mut img = img;
                let mut vol = files::open(&mut img, off).map_err(|x| x.to_string())?;
                let list = vol.list(&s("path").unwrap_or_else(|_| "/".into())).map_err(|x| x.to_string())?;
                Ok(json!({
                    "free": vol.free_blocks() * 512,
                    "total": vol.total_blocks() * 512,
                    "entries": list.iter().map(|e| json!({
                        "name": e.name,
                        "dir": e.is_dir,
                        "size": e.size,
                        "date": e.modified().map(qnx2fs::format_date),
                        "attrs": e.describe(),
                    })).collect::<Vec<_>>(),
                }))
            }
            "file-get" => {
                let (mut img, off) = self.volume(a)?;
                let data = files::read_file(&mut img, off, &s("path")?, a["text"].as_bool().unwrap_or(false)).map_err(|x| x.to_string())?;
                let out = s("out")?;
                std::fs::write(&out, &data).map_err(|x| format!("{out}: {x}"))?;
                Ok(json!({"path": out, "bytes": data.len()}))
            }
            "file-put" => {
                let data = read("src")?;
                let path = s("path")?;
                let (text, replace) = (a["text"].as_bool().unwrap_or(false), a["replace"].as_bool().unwrap_or(false));
                let now = icon_core::devices::rtc::icon_time(now_secs());
                let e = self.edit(a, |img, off| files::write_file(img, off, &path, &data, text, replace, now))?;
                Ok(json!({"path": e.path, "bytes": e.size}))
            }
            "file-cp" => {
                // From any disk (read as it is now) into a folder on any disk
                // (written under the usual rules), keeping metadata.
                let from = json!({"disk": a["from_disk"], "part": a["from_part"]});
                let (src, src_off) = self.volume(&from)?;
                let path = s("path")?;
                let dir = s("dir")?;
                let replace = a["replace"].as_bool().unwrap_or(false);
                let now = icon_core::devices::rtc::icon_time(now_secs());
                let r = self.edit(a, |img, off| files::copy(&src, src_off, &path, img, off, &dir, replace, now))?;
                Ok(json!({"files": r.files, "folders": r.dirs}))
            }
            "file-mkdir" => {
                let path = s("path")?;
                let now = icon_core::devices::rtc::icon_time(now_secs());
                self.edit(a, |img, off| {
                    let mut vol = files::open(img, off)?;
                    vol.set_clock(now);
                    vol.mkdir(&path, &qnx2fs::NewEntry::default())
                })?;
                Ok(json!({"path": path}))
            }
            "file-rm" => {
                // A folder goes with everything in it.
                let path = s("path")?;
                let now = icon_core::devices::rtc::icon_time(now_secs());
                let (files, dirs) = self.edit(a, |img, off| {
                    let mut vol = files::open(img, off)?;
                    vol.set_clock(now);
                    files::remove_tree(&mut vol, &path)
                })?;
                Ok(json!({"path": path, "files": files, "folders": dirs}))
            }
            "quit" => {
                self.quit = true;
                Ok(json!("bye"))
            }
            _ => Err(format!("unknown command {cmd:?}")),
        }
    }
}

/// Write `samples` as a 16-bit mono WAV file.
fn write_wav(path: &str, rate: u32, samples: &[f32]) -> Result<(), String> {
    let mut w = Vec::with_capacity(44 + samples.len() * 2);
    let data = (samples.len() * 2) as u32;
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 1 | 1 << 16, rate, rate * 2, 2 | 16 << 16] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for x in samples {
        w.extend_from_slice(&((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, w).map_err(|e| format!("{path}: {e}"))
}

/// The last bytes a machine sent to its MIDI synthesizer, each with its time in seconds.
fn midi_log(synth: &icon_core::devices::midi_synth::MidiSynth) -> Vec<String> {
    synth.log.iter().map(|(c, b)| format!("{:.4} {b:02X}", *c as f64 / icon_core::machine::CPU_HZ as f64)).collect()
}
