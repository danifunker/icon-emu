//! `icon-cli disk`: the files on an ICON disk image, with no machine running.
//! The standalone counterpart of `icon-ci ls/get/put/mkdir/rm` (which work on
//! a running network) and of the web page's Open image.

use icon_core::devices::rtc::icon_time;
use icon_core::devices::wd1002::Disk;
use icon_core::files::{self, qnx2fs};

const USAGE: &str = "icon-cli disk IMAGE [--part N] COMMAND
  new [--mb N]                       create IMAGE: an empty release 5.00 hard disk of N MB
                                     (default 256; 8 heads x 32 sectors, one QNX partition)
  new-diskette [--kb N]              create IMAGE: a blank QNX diskette of 640 (default),
                                     1200 or 1440 KB, as fdformat and dinit leave it
  ls [PATH] [-l]                     list a folder (default /); -l adds owner and permissions
  cat PATH                           print a text file (accents and line ends decoded)
  get PATH HOSTFILE [--text]         copy a file to this computer (a folder: its whole
                                     tree into the folder HOSTFILE)
  put HOSTFILE PATH [--text] [--replace]   copy a file onto the image
  mkdir PATH                         make a folder
  rdf HOSTFILE                       apply a release distribution file (/config/rdf_os):
                                     make its folders, set its owners and permissions
  chown PATH GROUP.MEMBER            give a file or folder to a user
  chmod PATH OWNER GROUP OTHER       set its permissions, each as QNX letters
                                     (rwaem for a file, rcbm for a folder, - for none)
  rm PATH                            delete a file, or a folder with everything in it
  cp PATH TO_IMAGE DIR [--to-part N] [--replace]
                                     copy a file or folder into DIR on another (or
                                     the same) image, keeping permissions, owners, dates
  check                              check the filesystem
  lexicon OUT [--node N] [--type N] [--replace]
                                     write a copy of a release 5.00 hard disk that boots on
                                     the emulated LEXICON: at most 8 heads, a boot loader and
                                     the kernel /config/boot_config names for --type (default
                                     0, the ICON1 fileserver) in the sectors before the first
                                     partition; --node is the fileserver's node (default 1)
  icon2 OUT [--node N] [--type N] [--replace]
                                     write a copy of a release 5.00 hard disk that boots an
                                     ICON2 with the Disk card from its AT disk: atload and the
                                     kernel for --type (default 20, icon2_dcio_boot); sectors
                                     numbered from 1; --node is the ICON2's node (default 1)
  solo OUT [--replace]               write a copy of a fileserver's hard disk set up for a
                                     LEXICON used on its own, as the app's Prepare the Disk
                                     for Solo Use does: release 4.10.05 or 5.00 (which needs
                                     the 1 MB card). A standalone ICON2's disk is solo already
  fix-starts OUT [--to one-based|zero-based] [--replace]
                                     write a copy of a hard disk with its QNX partition
                                     starts in the other convention: 0-based is release
                                     5.00, 1-based is release 4.10. Only to move a volume
                                     between releases; a 5.00 disk boots as it is
  fix-watcom                         fix Watcom Pascal 3.00 programs (wedit, pascal_m) that
                                     blank the screen on system 4.10 (keeps dates, permissions)
  hd-diskettes on|off                let a release 5.00 fileserver use 1.2 MB and 1.44 MB
                                     diskettes (an emulator extra; no real ICON has the drive):
                                     raises its diskette driver's 10-sector limit, in
                                     /boot/auxi/icon1_fd.auxi and the boot image; off undoes it
  fix-adventure                      fix Adventure Ontario (/oess/ao.exe), which stops at an
                                     empty box on an ICON2 (keeps dates, permissions)

IMAGE is a diskette or hard-disk image; --part picks a hard-disk partition
(default the first QNX one). Changes are written back to IMAGE. --text converts
text: UTF-8 with LF line ends here, RS line ends and the ICON's accents there.";

/// `lexicon`: a copy of a 5.00 disk that boots on the emulated LEXICON.
fn lexicon(path: &str, mut img: Vec<u8>, out: &str, opts: icon_core::lexicon::Options, replace: bool) -> Result<(), String> {
    if std::fs::canonicalize(out).ok() == std::fs::canonicalize(path).ok() {
        return Err("the output is the input; pick another file (the original is never changed)".into());
    }
    if std::path::Path::new(out).exists() && !replace {
        return Err(format!("{out} already exists; pass --replace to overwrite it"));
    }
    let r = icon_core::lexicon::make_bootable(&mut img, opts)?;
    let tmp = format!("{out}.tmp");
    std::fs::write(&tmp, &img).map_err(|x| format!("{tmp}: {x}"))?;
    std::fs::rename(&tmp, out).map_err(|x| format!("{out}: {x}"))?;
    println!("{out}: {} heads x {} sectors x {} cylinders; boots {} from partition {}", r.heads, r.sectors_per_track, r.cylinders, r.kernel, r.partition);
    println!("  with {} ({} sectors from sector {})", r.auxi.join(", "), r.image_sectors, icon_core::lexicon::IMAGE_SECTOR);
    if opts.target == icon_core::lexicon::Target::Icon2Disk {
        println!("  boots an ICON2 with the Disk card (icon2 K on NODE disk, NVRAM boot from the hard disk)");
    } else {
        println!("  needs the 1 MB memory card (ram 1024) on the fileserver");
    }
    Ok(())
}

/// `fix-starts`: a copy of the disk with its QNX 2 starts rebased. Only
/// sector 0 changes, so a padded image keeps its padding.
fn fix_starts(path: &str, raw: &[u8], img: &[u8], out: &str, to: Option<files::StartBase>, replace: bool) -> Result<(), String> {
    let from = files::start_base(img).ok_or("not a hard disk with a formatted QNX partition")?;
    let to = to.unwrap_or(from.other());
    if std::fs::canonicalize(out).ok() == std::fs::canonicalize(path).ok() {
        return Err("the output is the input; pick another file (the original is never changed)".into());
    }
    if std::path::Path::new(out).exists() && !replace {
        return Err(format!("{out} already exists; pass --replace to overwrite it"));
    }
    let mut fixed = img.to_vec();
    let moved = files::rebase_starts(&mut fixed, to)?;
    let mut copy = raw.to_vec();
    copy[..512].copy_from_slice(&fixed[..512]);
    let tmp = format!("{out}.tmp");
    std::fs::write(&tmp, &copy).map_err(|x| format!("{tmp}: {x}"))?;
    std::fs::rename(&tmp, out).map_err(|x| format!("{out}: {x}"))?;
    println!("{path} ({}) -> {out} ({})", from.label(), to.label());
    for r in moved {
        println!("partition {}: start {} -> {}", r.slot + 1, r.from, r.to);
    }
    Ok(())
}

/// An ICON date (local wall-clock seconds) as a host time, in this machine's time zone.
fn local_to_system_time(t: i64) -> Option<std::time::SystemTime> {
    use chrono::{Local, TimeZone};
    let naive = chrono::DateTime::from_timestamp(t, 0)?.naive_utc();
    let local = Local.from_local_datetime(&naive).earliest()?;
    let secs = u64::try_from(local.timestamp()).ok()?;
    Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
}

fn now() -> i64 {
    icon_time(crate::local_now())
}

pub fn main(argv: Vec<String>) {
    if let Err(e) = run(argv) {
        eprintln!("icon-cli disk: {e}");
        std::process::exit(1);
    }
}

fn run(argv: Vec<String>) -> Result<(), String> {
    let flags: Vec<&str> = argv.iter().map(String::as_str).filter(|a| a.starts_with("--") || *a == "-l").collect();
    let mut pos: Vec<String> = Vec::new();
    let mut part = 0usize;
    let mut to_part = 0usize;
    let mut to_base = None;
    let mut node = 1u8;
    let mut mb = icon_core::lexicon::NEW_MB;
    let mut kb = 640u32;
    let mut boot_type = None;
    let mut it = argv.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--part" => part = it.next().and_then(|n| n.parse().ok()).ok_or("--part needs a number")?,
            "--kb" => kb = it.next().and_then(|n| n.parse().ok()).ok_or("--kb needs a size in KB: 640, 1200 or 1440")?,
            "--mb" => mb = it.next().and_then(|n| n.parse().ok()).ok_or("--mb needs a size in MB")?,
            "--node" => node = it.next().and_then(|n| n.parse().ok()).filter(|&n| n > 0).ok_or("--node needs a node number, 1-255")?,
            "--type" => boot_type = Some(it.next().and_then(|n| n.parse().ok()).ok_or("--type needs a boot_config machine type")?),
            "--to" => {
                let v = it.next().ok_or("--to needs one-based or zero-based")?;
                to_base = Some(files::StartBase::parse(v).ok_or_else(|| format!("--to takes one-based or zero-based, not {v:?}"))?);
            }
            "--to-part" => to_part = it.next().and_then(|n| n.parse().ok()).ok_or("--to-part needs a number")?,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--text" | "--replace" | "-l" => {}
            f if f.starts_with("--") => return Err(format!("unknown option {f}\n\n{USAGE}")),
            _ => pos.push(a.clone()),
        }
    }
    let text = flags.contains(&"--text");
    let replace = flags.contains(&"--replace");
    let long = flags.contains(&"-l");
    let arg = |i: usize| pos.get(i).cloned().ok_or_else(|| format!("missing argument\n\n{USAGE}"));
    let path = arg(0)?;
    let cmd = arg(1)?;
    if cmd == "new" {
        if std::path::Path::new(&path).exists() && !replace {
            return Err(format!("{path} already exists; pass --replace to overwrite it"));
        }
        let img = icon_core::lexicon::blank_disk(mb)?;
        std::fs::write(&path, &img).map_err(|e| format!("{path}: {e}"))?;
        println!("{path}: empty {mb} MB release 5.00 hard disk, 8 heads x 32 sectors, partition 1 from sector {}", icon_core::lexicon::NEW_PARTITION);
        return Ok(());
    }
    if cmd == "new-diskette" {
        if std::path::Path::new(&path).exists() && !replace {
            return Err(format!("{path} already exists; pass --replace to overwrite it"));
        }
        let img = icon_core::hd_diskettes::blank_diskette(kb)?;
        std::fs::write(&path, &img).map_err(|e| format!("{path}: {e}"))?;
        println!("{path}: blank {kb}K QNX diskette");
        if kb > 800 {
            println!("  a release 5.00 fileserver needs `hd-diskettes on` on its hard disk to use it");
        }
        return Ok(());
    }
    let raw = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    // Hard disks read with padding heads are laid out as the emulator sees them.
    let mut img = Disk::hard_auto(raw.clone()).data;
    let padded = img.len() != raw.len();
    if cmd == "fix-starts" {
        return fix_starts(&path, &raw, &img, &arg(2)?, to_base, replace);
    }
    if cmd == "lexicon" || cmd == "icon2" {
        use icon_core::lexicon::{Options, Target};
        let (target, default_type) = if cmd == "icon2" { (Target::Icon2Disk, 20) } else { (Target::Lexicon, 0) };
        let opts = Options { node, partition: part, boot_type: boot_type.unwrap_or(default_type), target };
        return lexicon(&path, img, &arg(2)?, opts, replace);
    }
    if cmd == "solo" {
        let out = arg(2)?;
        if std::fs::canonicalize(&out).ok() == std::fs::canonicalize(&path).ok() {
            return Err("the output is the input; pick another file (the original is never changed)".into());
        }
        if std::path::Path::new(&out).exists() && !replace {
            return Err(format!("{out} already exists; pass --replace to overwrite it"));
        }
        let off = files::select(&img, part)?;
        let done = icon_core::solo::prepare_disk(&mut img, off, now())?;
        let tmp = format!("{out}.tmp");
        std::fs::write(&tmp, &img).map_err(|x| format!("{tmp}: {x}"))?;
        std::fs::rename(&tmp, &out).map_err(|x| format!("{out}: {x}"))?;
        println!("{out}:");
        for d in done {
            println!("  {d}");
        }
        return Ok(());
    }
    let off = files::select(&img, part)?;
    let get_is_dir = cmd == "get" && pos.get(2).is_some_and(|p| files::open(&mut img.clone(), off).ok().and_then(|mut v| v.lookup(p).ok()).is_some_and(|x| x.is_dir));
    if padded && matches!(cmd.as_str(), "put" | "mkdir" | "rm" | "chown" | "chmod" | "rdf" | "fix-watcom" | "fix-adventure" | "hd-diskettes") {
        return Err("this image stores padding heads; save a plain copy first (the web page's Download image does), then edit that".into());
    }
    let e = |x: qnx2fs::Error| x.to_string();
    let mut changed = false;
    match cmd.as_str() {
        "ls" => {
            let dir = pos.get(2).cloned().unwrap_or_else(|| "/".into());
            let mut vol = files::open(&mut img, off).map_err(e)?;
            let mut list = vol.list(&dir).map_err(e)?;
            list.sort_by_key(|x| (!x.is_dir, x.name.to_lowercase()));
            for x in &list {
                let size = if x.is_dir { String::new() } else { x.size.to_string() };
                let date = x.modified().map(qnx2fs::format_date).unwrap_or_default();
                if long {
                    println!("{size:>8}  {date:19}  {:7} {:34} {}{}", x.owner_label(), x.describe(), x.name, if x.is_dir { "/" } else { "" });
                } else {
                    println!("{size:>8}  {date:19}  {}{}", x.name, if x.is_dir { "/" } else { "" });
                }
            }
            println!("{} KB free of {} KB", vol.free_blocks() / 2, vol.total_blocks() / 2);
        }
        "cat" => {
            let data = files::read_file(&mut img, off, &arg(2)?, true).map_err(e)?;
            use std::io::Write;
            std::io::stdout().write_all(&data).map_err(|x| x.to_string())?;
        }
        "get" if get_is_dir => {
            let (src, out) = (arg(2)?, arg(3)?);
            let mut vol = files::open(&mut img, off).map_err(e)?;
            let mut n = 0usize;
            let mut stack = vec![(src.trim_end_matches('/').to_string(), std::path::PathBuf::from(&out))];
            while let Some((dir, host)) = stack.pop() {
                std::fs::create_dir_all(&host).map_err(|x| format!("{}: {x}", host.display()))?;
                for entry in vol.list(if dir.is_empty() { "/" } else { &dir }).map_err(e)? {
                    let path = format!("{dir}/{}", entry.name);
                    let to = host.join(&entry.name);
                    if entry.is_dir {
                        stack.push((path, to));
                        continue;
                    }
                    let mut data = vol.get(&path).map_err(e)?;
                    if text {
                        data = match icon_core::text::decode(&data) {
                            Some(d) if d.exact => d.text.into_bytes(),
                            _ if qnx2fs::looks_like_rs_text(&data) => qnx2fs::rs_to_lf(&data),
                            _ => data,
                        };
                    }
                    std::fs::write(&to, &data).map_err(|x| format!("{}: {x}", to.display()))?;
                    n += 1;
                }
            }
            println!("{n} files from {src} to {out}");
        }
        "get" => {
            let src = arg(2)?;
            let data = files::read_file(&mut img, off, &src, text).map_err(e)?;
            let out = arg(3)?;
            std::fs::write(&out, &data).map_err(|x| format!("{out}: {x}"))?;
            // Give the copy the ICON file's date. The ICON kept local time, so
            // read it as local time here.
            let when = files::open(&mut img, off).and_then(|mut v| v.lookup(&src)).ok().and_then(|x| x.modified());
            if let Some(t) = when.and_then(local_to_system_time) {
                let _ = std::fs::File::options().write(true).open(&out).and_then(|f| f.set_modified(t));
            }
            println!("{} bytes to {out}", data.len());
        }
        "cp" => {
            // Into another image (or this one), written back to that image.
            let to_path = arg(3)?;
            let dir = arg(4)?;
            let same = std::fs::canonicalize(&to_path).ok() == std::fs::canonicalize(&path).ok();
            let to_raw = if same { raw.clone() } else { std::fs::read(&to_path).map_err(|x| format!("{to_path}: {x}"))? };
            let mut to = Disk::hard_auto(to_raw.clone()).data;
            if to.len() != to_raw.len() {
                return Err(format!("{to_path} stores padding heads; save a plain copy first, then copy into that"));
            }
            let to_off = files::select(&to, to_part)?;
            let r = files::copy(&img, off, &arg(2)?, &mut to, to_off, &dir, replace, now()).map_err(e)?;
            println!("copied {} files, {} folders", r.files, r.dirs);
            let tmp = format!("{to_path}.tmp");
            std::fs::write(&tmp, &to).map_err(|x| format!("{tmp}: {x}"))?;
            std::fs::rename(&tmp, &to_path).map_err(|x| format!("{to_path}: {x}"))?;
        }
        "put" => {
            let src = arg(2)?;
            let data = std::fs::read(&src).map_err(|x| format!("{src}: {x}"))?;
            let entry = files::write_file(&mut img, off, &arg(3)?, &data, text, replace, now()).map_err(e)?;
            println!("{} ({} bytes)", entry.path, entry.size);
            changed = true;
        }
        "mkdir" => {
            let mut vol = files::open(&mut img, off).map_err(e)?;
            vol.set_clock(now());
            vol.mkdir(&arg(2)?, &qnx2fs::NewEntry::default()).map_err(e)?;
            changed = true;
        }
        "rdf" => {
            let text = std::fs::read(arg(2)?).map_err(|x| format!("{}: {x}", arg(2).unwrap_or_default()))?;
            let (made, set) = files::apply_rdf(&mut img, off, &text, now())?;
            println!("{made} folders made, {set} owners and permissions set");
            changed = true;
        }
        "chown" => {
            let (g, m) = arg(3)?.split_once('.').and_then(|(g, m)| Some((g.parse().ok()?, m.parse().ok()?))).ok_or("chown PATH GROUP.MEMBER (numbers 0-255)")?;
            files::set_owner_perms(&mut img, off, &arg(2)?, Some((g, m)), None)?;
            changed = true;
        }
        "chmod" => {
            let (o, g, x) = (arg(3)?, arg(4)?, arg(5)?);
            files::set_owner_perms(&mut img, off, &arg(2)?, None, Some([&o, &g, &x]))?;
            changed = true;
        }
        "rm" => {
            let mut vol = files::open(&mut img, off).map_err(e)?;
            vol.set_clock(now());
            let (f, d) = files::remove_tree(&mut vol, &arg(2)?).map_err(e)?;
            println!("deleted {f} files, {d} folders");
            changed = true;
        }
        "fix-watcom" => {
            let fixed = files::fix_watcom(&mut img, off).map_err(e)?;
            if fixed.is_empty() {
                println!("nothing to fix: no Watcom program in /util with the 4.10 palette bug");
            } else {
                println!("fixed: {}", fixed.join(", "));
                changed = true;
            }
        }
        "fix-adventure" => match files::fix_adventure(&mut img, off).map_err(e)? {
            None => println!("nothing to fix: no /oess/ao.exe with the divide by zero"),
            Some(path) => {
                println!("fixed: {path}");
                changed = true;
            }
        },
        "hd-diskettes" => {
            let allow = match pos.get(2).map(String::as_str) {
                Some("on") => true,
                Some("off") => false,
                Some(_) => return Err("hd-diskettes takes on or off".into()),
                None => {
                    match icon_core::hd_diskettes::hd_diskettes(&mut img, off) {
                        Some(true) => println!("high-density diskettes: on"),
                        Some(false) => println!("high-density diskettes: off (release 5.00's own driver)"),
                        None => println!("high-density diskettes: not available (no release 5.00 /boot/auxi/icon1_fd.auxi)"),
                    }
                    return Ok(());
                }
            };
            let done = icon_core::hd_diskettes::set_hd_diskettes(&mut img, off, allow)?;
            println!("{done}");
            changed = !done.contains("were already");
        }
        "check" => {
            let r = files::open(&mut img, off).and_then(|mut v| v.check()).map_err(e)?;
            for i in r.errors.iter().chain(r.warnings.iter().filter(|w| !w.debug)) {
                println!("{}: {}", i.code, i.message);
            }
            println!(
                "{} files, {} folders; {} of {} blocks free; {} deleted entries ({} recoverable){}",
                r.files,
                r.dirs,
                r.free_blocks,
                r.total_blocks,
                r.deleted,
                r.recoverable,
                if r.is_clean() { "; clean" } else { "" }
            );
            if !r.is_clean() {
                return Err("the filesystem has errors".into());
            }
        }
        c => return Err(format!("unknown command {c:?}\n\n{USAGE}")),
    }
    if changed {
        // Write a temporary file and rename it, so a failure can't leave half an image.
        let tmp = format!("{path}.tmp");
        std::fs::write(&tmp, &img).map_err(|x| format!("{tmp}: {x}"))?;
        std::fs::rename(&tmp, &path).map_err(|x| format!("{path}: {x}"))?;
    }
    Ok(())
}
