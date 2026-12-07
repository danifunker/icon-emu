//! Screenshots of a machine's screen, and where they and recordings go.
//! After MiSTerKVMS (core/src/screenshot.rs), so the two apps work alike: a
//! PNG of the picture, with a bar under it saying which machine and when if
//! the user wants one, copied or saved as "ICON workstation 1 2026-12-06
//! 14.32.05.png".

use std::path::{Path, PathBuf};

use font8x8::legacy::BASIC_LEGACY;

/// The ICON's picture is 640 x 240 on a 4:3 screen: each pixel becomes a
/// block of 2 x 4, so it has the right shape and stays sharp, also in video,
/// whose colours are stored at half the resolution.
pub const SCALE_X: usize = 2;
pub const SCALE_Y: usize = 4;
pub const WIDTH: usize = 640 * SCALE_X;
pub const HEIGHT: usize = 240 * SCALE_Y;

/// The folder screenshots and recordings go in, inside Pictures and Movies.
const FOLDER: &str = "ICON Emulator";

/// One screenshot, ready to copy or save.
#[derive(Clone, PartialEq, Eq)]
pub struct Screenshot {
    pub png: Vec<u8>,
    /// The same picture as RGB, rows packed (a Windows bitmap needs it).
    pub rgb: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// Without a folder.
    pub file_name: String,
}

impl std::fmt::Debug for Screenshot {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Screenshot({}, {} x {})", self.file_name, self.width, self.height)
    }
}

/// A machine's screen (640 x 240 RGBA) at its 4:3 size, as RGB.
pub fn picture(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(WIDTH * HEIGHT * 3);
    for line in rgba.chunks_exact(640 * 4) {
        let start = out.len();
        for px in line.chunks_exact(4) {
            for _ in 0..SCALE_X {
                out.extend_from_slice(&px[..3]);
            }
        }
        let end = out.len();
        for _ in 1..SCALE_Y {
            out.extend_from_within(start..end);
        }
    }
    out
}

/// `rgba` (a 640 x 240 screen, or one drawn at `WIDTH` x `HEIGHT`) as a PNG. `machine` and `taken_at`
/// ("2026-12-06 14:32:05") name the file and, with `stamp`, go in the bar.
pub fn screenshot(rgba: &[u8], machine: &str, taken_at: &str, stamp: bool) -> Result<Screenshot, String> {
    let rgb = match rgba.len() {
        n if n == 640 * 240 * 4 => picture(rgba),
        n if n == WIDTH * HEIGHT * 4 => rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
        _ => return Err("there is no picture".into()),
    };
    let mut img = Image { width: WIDTH, height: HEIGHT, rgb };
    if stamp {
        img.add_bar(machine, taken_at);
    }
    let mut png = Vec::new();
    let mut enc = png::Encoder::new(&mut png, img.width as u32, img.height as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&img.rgb).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(Screenshot { png, rgb: img.rgb, width: img.width, height: img.height, file_name: file_name(machine, taken_at, "png") })
}

/// "ICON workstation 1 2026-12-06 14.32.05.png", safe on every system.
pub fn file_name(machine: &str, taken_at: &str, ext: &str) -> String {
    let safe: String = format!("{machine} {taken_at}")
        .chars()
        .map(|c| match c {
            ':' => '.',
            '/' | '\\' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    format!("{}.{ext}", safe.trim())
}

/// `name` in `dir`, or "name 2", "name 3"... if that is taken: two in one
/// second must not overwrite each other.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    (1..)
        .map(|n| dir.join(if n == 1 { name.to_string() } else { format!("{stem} {n}.{ext}") }))
        .find(|p| !p.exists())
        .expect("a free name")
}

/// Now, as it goes in names and pictures.
pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Pictures/ICON Emulator.
pub fn screenshots_dir() -> PathBuf {
    user_dir(UserDir::Pictures).join(FOLDER)
}

/// Movies/ICON Emulator (Videos on Windows and Linux).
pub fn recordings_dir() -> PathBuf {
    user_dir(UserDir::Videos).join(FOLDER)
}

#[derive(Clone, Copy)]
enum UserDir {
    Pictures,
    Videos,
}

#[cfg(windows)]
fn user_dir(which: UserDir) -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Pictures, FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    let (id, name) = match which {
        UserDir::Pictures => (&FOLDERID_Pictures, "Pictures"),
        UserDir::Videos => (&FOLDERID_Videos, "Videos"),
    };
    // The user may have moved it (OneDrive does): ask Windows.
    // SAFETY: the string is copied, then freed as the call asks.
    let known = unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        })
    };
    known.map(PathBuf::from).unwrap_or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join(name))
}

#[cfg(not(windows))]
fn user_dir(which: UserDir) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "macos") {
        return home.join(match which {
            UserDir::Pictures => "Pictures",
            UserDir::Videos => "Movies",
        });
    }
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let (key, name) = match which {
        UserDir::Pictures => ("XDG_PICTURES_DIR", "Pictures"),
        UserDir::Videos => ("XDG_VIDEOS_DIR", "Videos"),
    };
    std::fs::read_to_string(config.join("user-dirs.dirs")).ok().and_then(|t| xdg_dir(&t, key, &home)).unwrap_or_else(|| home.join(name))
}

/// A folder from `user-dirs.dirs` (they have translated names):
/// `XDG_PICTURES_DIR="$HOME/Images"`.
#[cfg_attr(windows, allow(dead_code))]
fn xdg_dir(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let v = text.lines().find_map(|l| l.trim().strip_prefix(key)?.trim_start().strip_prefix('='))?.trim().trim_matches('"');
    match v.strip_prefix("$HOME") {
        Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
        None => v.starts_with('/').then(|| PathBuf::from(v)),
    }
}

const BAR: [u8; 3] = [0x12, 0x12, 0x14];
const TEXT: [u8; 3] = [0xE8, 0xE8, 0xE8];
const DIM: [u8; 3] = [0x9A, 0x9A, 0xA0];
/// Pixels to a font pixel in the bar.
const LETTER: usize = 3;

struct Image {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

impl Image {
    /// A bar under the picture: `left`, and `right` at the right edge.
    fn add_bar(&mut self, left: &str, right: &str) {
        let pad = 4 * LETTER;
        let top = self.height + pad;
        let rows = 8 * LETTER + 2 * pad;
        self.rgb.extend(std::iter::repeat_n(BAR, self.width * rows).flatten());
        self.height += rows;
        let x = self.width.saturating_sub(pad + right.chars().count() * 8 * LETTER);
        self.text(right, x, top, DIM);
        let room = x.saturating_sub(2 * pad) / (8 * LETTER);
        self.text(&left.chars().take(room).collect::<String>(), pad, top, TEXT);
    }

    fn text(&mut self, text: &str, x: usize, y: usize, color: [u8; 3]) {
        for (i, c) in text.chars().enumerate() {
            let code = if c.is_ascii() && !c.is_ascii_control() { c } else { '?' } as usize;
            for (row, bits) in BASIC_LEGACY[code].iter().enumerate() {
                for col in (0..8).filter(|c| bits >> c & 1 != 0) {
                    for py in 0..LETTER {
                        for px in 0..LETTER {
                            let (px, py) = (x + (i * 8 + col) * LETTER + px, y + row * LETTER + py);
                            let at = (py * self.width + px) * 3;
                            if px < self.width && py < self.height {
                                self.rgb[at..at + 3].copy_from_slice(&color);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screenshot_is_the_screen_at_4_3() {
        let mut px = vec![0u8; 640 * 240 * 4];
        px[4..8].copy_from_slice(&[10, 20, 30, 255]); // the second pixel
        let s = screenshot(&px, "ICON workstation 1", "2026-12-06 14:32:05", false).unwrap();
        assert_eq!((s.width, s.height), (1280, 960));
        assert_eq!(s.file_name, "ICON workstation 1 2026-12-06 14.32.05.png");
        let at = |x: usize, y: usize| &s.rgb[(y * 1280 + x) * 3..(y * 1280 + x) * 3 + 3];
        assert_eq!((at(1, 0), at(2, 0), at(3, 3), at(4, 0), at(2, 4)), (&[0, 0, 0][..], &[10, 20, 30][..], &[10, 20, 30][..], &[0, 0, 0][..], &[0, 0, 0][..]));
        let mut r = png::Decoder::new(std::io::Cursor::new(&s.png)).read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut buf).unwrap();
        assert_eq!(buf, s.rgb);
        let s = screenshot(&px, "ICON workstation 1", "2026-12-06 14:32:05", true).unwrap();
        assert_eq!(s.height, 960 + 48);
        assert!(s.rgb[1280 * 960 * 3..].chunks(3).any(|p| p == TEXT) && s.rgb[1280 * 960 * 3..].chunks(3).any(|p| p == DIM));
        assert!(screenshot(&[], "x", "y", true).is_err());
    }

    #[test]
    fn names_and_folders() {
        assert_eq!(file_name("Lab 3/A: \"x\"", "2026-12-06 14:32:05", "mp4"), "Lab 3-A. -x- 2026-12-06 14.32.05.mp4");
        let home = Path::new("/home/u");
        let t = "# comment\nXDG_PICTURES_DIR=\"$HOME/Images\"\nXDG_VIDEOS_DIR=\"/media/video\"\n";
        assert_eq!(xdg_dir(t, "XDG_PICTURES_DIR", home), Some("/home/u/Images".into()));
        assert_eq!(xdg_dir(t, "XDG_VIDEOS_DIR", home), Some("/media/video".into()));
        assert_eq!(xdg_dir(t, "XDG_MUSIC_DIR", home), None);
        let dir = std::env::temp_dir().join(format!("icon-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"").unwrap();
        assert_eq!(free_path(&dir, "a.png"), dir.join("a 2.png"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
