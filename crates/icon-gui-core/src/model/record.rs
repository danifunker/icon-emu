//! Recording a machine's screen and sound to MP4 (H.264 and AAC), as
//! MiSTerKVMS does: with AVFoundation on a Mac (`super::avf`), elsewhere by
//! piping to ffmpeg.
//!
//! The controller hands over every emulated frame and the sound of the same
//! frame. The file runs on that count, not on the wall clock, so picture and
//! sound stay together and the pace is the ICON's own even if this computer
//! stutters. Encoding is on a thread of its own.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

/// Emulated frames a second (`Network::run_frame`).
pub const FPS: u32 = 60;
/// New pictures waiting for the encoder (2 s' worth); with more, the one
/// before is shown again, so a slow computer costs smoothness, not memory.
const MAX_WAITING: usize = 120;

/// What turns frames into a file. It is made, used and dropped on one thread.
pub(super) trait Encoder {
    /// The next frame: a 640 x 240 RGBA screen.
    fn frame(&mut self, rgba: &[u8]) -> Result<(), String>;
    /// Mono samples following on from the last.
    fn sound(&mut self, samples: &[f32]) -> Result<(), String>;
    /// Complete the file.
    fn finish(self: Box<Self>) -> Result<(), String>;
}

struct Msg {
    /// `None`: the same picture as before.
    picture: Option<Vec<u8>>,
    sound: Vec<f32>,
}

pub struct Recorder {
    tx: Sender<Msg>,
    worker: JoinHandle<Result<PathBuf, String>>,
    waiting: Arc<AtomicUsize>,
    last: Vec<u8>,
    frames: u64,
    rate: u32,
    resampler: Resampler,
}

/// A file being completed.
pub struct Finishing(JoinHandle<Result<PathBuf, String>>);

impl Finishing {
    pub fn is_done(&self) -> bool {
        self.0.is_finished()
    }

    /// The file, once it is complete (waits for it).
    pub fn result(self) -> Result<PathBuf, String> {
        self.0.join().unwrap_or_else(|_| Err("the recorder stopped".into()))
    }
}

impl Recorder {
    /// Start recording to `path` (.mp4), with sound at `rate`.
    pub fn start(path: &Path, rate: u32) -> Result<Self, String> {
        check()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let (tx, rx) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let waiting = Arc::new(AtomicUsize::new(0));
        let (out, queued) = (path.to_path_buf(), waiting.clone());
        let worker = thread::Builder::new()
            .name("icon-record".into())
            .spawn(move || {
                let enc = match encoder(&out, rate) {
                    Ok(e) => e,
                    Err(e) => {
                        let _ = ready.send(Err(e.clone()));
                        return Err(e);
                    }
                };
                let _ = ready.send(Ok(()));
                run(enc, rx, &queued).map(|()| out)
            })
            .map_err(|e| e.to_string())?;
        started.recv().map_err(|_| "the recorder did not start".to_string())??;
        Ok(Self { tx, worker, waiting, last: Vec::new(), frames: 0, rate, resampler: Resampler::default() })
    }

    /// One emulated frame: the screen (640 x 240 RGBA) and its sound, at `rate`.
    /// False once the encoder has given up.
    pub fn push(&mut self, rgba: &[u8], sound: &[f32], rate: u32) -> bool {
        let new = rgba != self.last && (self.frames == 0 || self.waiting.load(Ordering::Relaxed) < MAX_WAITING);
        if new {
            self.last = rgba.to_vec();
            self.waiting.fetch_add(1, Ordering::Relaxed);
        }
        self.frames += 1;
        // The sound device's rate can change under a recording (it opens
        // late, or another is plugged in); the file's cannot.
        let sound = if rate == self.rate { sound.to_vec() } else { self.resampler.run(sound, rate, self.rate) };
        self.tx.send(Msg { picture: new.then(|| rgba.to_vec()), sound }).is_ok()
    }

    pub fn seconds(&self) -> u64 {
        self.frames / FPS as u64
    }

    /// No more frames: the file is completed on its own thread.
    pub fn stop(self) -> Finishing {
        drop(self.tx);
        Finishing(self.worker)
    }
}

fn run(mut enc: Box<dyn Encoder>, rx: Receiver<Msg>, waiting: &AtomicUsize) -> Result<(), String> {
    let mut picture = Vec::new();
    for m in rx {
        if let Some(p) = m.picture {
            picture = p;
            waiting.fetch_sub(1, Ordering::Relaxed);
        }
        enc.frame(&picture)?;
        enc.sound(&m.sound)?;
    }
    if picture.is_empty() {
        return Err("nothing was recorded".into());
    }
    enc.finish()
}

/// Linear interpolation from one rate to another, across calls.
#[derive(Default)]
struct Resampler {
    last: f32,
    /// Where the next output sample lies, in input samples after `last`.
    at: f64,
}

impl Resampler {
    fn run(&mut self, input: &[f32], from: u32, to: u32) -> Vec<f32> {
        let step = from as f64 / to as f64;
        let sample = |i: usize| if i == 0 { self.last } else { input[i - 1] };
        let mut out = Vec::new();
        while (self.at as usize) < input.len() {
            let i = self.at as usize;
            let t = (self.at - i as f64) as f32;
            out.push(sample(i) * (1.0 - t) + sample(i + 1) * t);
            self.at += step;
        }
        self.at -= input.len() as f64;
        self.last = input.last().copied().unwrap_or(self.last);
        out
    }
}

#[cfg(target_os = "macos")]
fn check() -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "macos")]
fn encoder(path: &Path, rate: u32) -> Result<Box<dyn Encoder>, String> {
    Ok(Box::new(super::avf::Avf::new(path, rate)?))
}

#[cfg(not(target_os = "macos"))]
use ffmpeg::{check, encoder};

#[cfg(any(not(target_os = "macos"), test))]
mod ffmpeg {
    use super::{Encoder, FPS};
    use crate::model::media::{HEIGHT, WIDTH};
    use std::fs::File;
    use std::io::{BufWriter, Read, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Child, ChildStdin, Command, Stdio};

    /// ffmpeg beside the app if there is one, else the one on the PATH.
    fn command() -> Command {
        let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join(name))).filter(|p| p.is_file());
        #[allow(unused_mut)]
        let mut cmd = Command::new(beside.unwrap_or_else(|| PathBuf::from(name)));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes up
        }
        cmd
    }

    pub fn check() -> Result<(), String> {
        let ok = command().arg("-version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        if ok {
            return Ok(());
        }
        Err(format!(
            "Recording needs ffmpeg, which isn't installed. {}",
            if cfg!(windows) {
                "Install it with \"winget install ffmpeg\" and start this app again, or put ffmpeg.exe beside it."
            } else {
                "Install your system's ffmpeg package."
            }
        ))
    }

    pub fn encoder(path: &Path, rate: u32) -> Result<Box<dyn Encoder>, String> {
        Ok(Box::new(Ffmpeg::new(path, rate)?))
    }

    /// The picture goes to ffmpeg as it comes; the sound to a file beside
    /// the recording, put in when it ends.
    pub struct Ffmpeg {
        out: PathBuf,
        video: PathBuf,
        audio: PathBuf,
        child: Child,
        pixels: Option<BufWriter<ChildStdin>>,
        samples: Option<BufWriter<File>>,
        rate: u32,
    }

    impl Ffmpeg {
        pub fn new(out: &Path, rate: u32) -> Result<Self, String> {
            let (video, audio) = (out.with_extension("video.mp4"), out.with_extension("sound.tmp"));
            let samples = File::create(&audio).map_err(|e| format!("{}: {e}", audio.display()))?;
            let spawned = command()
                .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", "640x240", "-r", &FPS.to_string(), "-i", "-"])
                // Whole-pixel blocks, and the colours players expect of a picture this size.
                .args(["-vf", &format!("scale={WIDTH}:{HEIGHT}:flags=neighbor:out_color_matrix=bt709:out_range=tv,setsar=1")])
                .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"])
                .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p"])
                .arg(&video)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn();
            let mut child = match spawned {
                Ok(c) => c,
                Err(e) => {
                    let _ = std::fs::remove_file(&audio);
                    return Err(format!("ffmpeg: {e}"));
                }
            };
            let stdin = child.stdin.take().expect("piped");
            Ok(Self { out: out.to_path_buf(), video, audio, child, pixels: Some(BufWriter::with_capacity(1 << 20, stdin)), samples: Some(BufWriter::new(samples)), rate })
        }

        /// What ffmpeg said went wrong.
        fn complaint(&mut self) -> String {
            let mut s = String::new();
            if let Some(mut e) = self.child.stderr.take() {
                let _ = e.read_to_string(&mut s);
            }
            s.lines().last().unwrap_or("it stopped").to_string()
        }
    }

    impl Drop for Ffmpeg {
        fn drop(&mut self) {
            self.pixels = None;
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_file(&self.video);
            let _ = std::fs::remove_file(&self.audio);
        }
    }

    impl Encoder for Ffmpeg {
        fn frame(&mut self, rgba: &[u8]) -> Result<(), String> {
            match self.pixels.as_mut().expect("recording").write_all(rgba) {
                Ok(()) => Ok(()),
                Err(_) => {
                    let _ = self.child.wait();
                    Err(format!("ffmpeg: {}", self.complaint()))
                }
            }
        }

        fn sound(&mut self, samples: &[f32]) -> Result<(), String> {
            let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            self.samples.as_mut().expect("recording").write_all(&bytes).map_err(|e| e.to_string())
        }

        fn finish(mut self: Box<Self>) -> Result<(), String> {
            let flushed = self.pixels.take().expect("recording").into_inner().map(drop).map_err(|e| e.to_string());
            let status = self.child.wait().map_err(|e| e.to_string())?;
            if flushed.is_err() || !status.success() {
                return Err(format!("ffmpeg: {}", self.complaint()));
            }
            self.samples.take().expect("recording").flush().map_err(|e| e.to_string())?;
            let done = command()
                .args(["-y", "-loglevel", "error", "-i"])
                .arg(&self.video)
                .args(["-f", "f32le", "-ar", &self.rate.to_string(), "-ac", "1", "-i"])
                .arg(&self.audio)
                .args(["-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart"])
                .arg(&self.out)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("ffmpeg: {e}"))?;
            if !done.status.success() {
                let _ = std::fs::remove_file(&self.out);
                return Err(format!("ffmpeg: {}", String::from_utf8_lossy(&done.stderr).lines().last().unwrap_or("adding the sound failed")));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_the_length() {
        let mut r = Resampler::default();
        let n: usize = (0..60).map(|_| r.run(&[0.5; 735], 44_100, 48_000).len()).sum();
        assert!((47_999..=48_001).contains(&n), "{n}");
        let mut r = Resampler::default();
        assert_eq!(r.run(&[1.0, 2.0, 3.0, 4.0], 2, 1), vec![0.0, 2.0]);
    }

    /// Two seconds: one red, one blue, a tone throughout. Read back with ffprobe.
    fn check_file(path: &Path) {
        let ask = |what: &str, entry: &str| {
            let o = std::process::Command::new("ffprobe").args(["-v", "error", "-select_streams", what, "-count_frames", "-show_entries", &format!("stream={entry}"), "-of", "csv=p=0"]).arg(path).output().unwrap();
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        assert_eq!(ask("v:0", "codec_name,width,height,nb_read_frames"), "h264,1280,960,120");
        assert_eq!(ask("a:0", "codec_name,sample_rate,channels"), "aac,48000,1");
        for (track, want) in [("v:0", 2.0), ("a:0", 2.0)] {
            let d: f64 = ask(track, "duration").parse().unwrap();
            assert!((d - want as f64).abs() < 0.06, "{track} lasts {d}");
        }
        let colour = |at: &str| {
            let o = std::process::Command::new("ffmpeg").args(["-v", "error", "-ss", at, "-i"]).arg(path).args(["-frames:v", "1", "-vf", "crop=16:16:600:400,scale=1:1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]).output().unwrap();
            [o.stdout[0], o.stdout[1], o.stdout[2]]
        };
        let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 8);
        assert!(near(colour("0.5"), [200, 40, 40]), "{:?}", colour("0.5"));
        assert!(near(colour("1.5"), [0, 0, 176]), "{:?}", colour("1.5"));
    }

    fn feed(mut push: impl FnMut(&[u8], &[f32])) {
        let screen = |c: [u8; 3]| [c[0], c[1], c[2], 255].repeat(640 * 240);
        let (red, blue) = (screen([200, 40, 40]), screen([0, 0, 176]));
        for i in 0..120 {
            let tone: Vec<f32> = (0..800).map(|k| ((i * 800 + k) as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.3).collect();
            push(if i < 60 { &red } else { &blue }, &tone);
        }
    }

    fn have_ffmpeg() -> bool {
        let have = ffmpeg::check().is_ok() && std::process::Command::new("ffprobe").arg("-version").output().is_ok();
        if !have {
            eprintln!("no ffmpeg here: skipped");
        }
        have
    }

    #[test]
    fn records_video_and_sound() {
        if !have_ffmpeg() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("icon-rec-{}", std::process::id()));
        let path = dir.join("a recording.mp4");
        let mut r = Recorder::start(&path, 48_000).unwrap();
        feed(|p, s| assert!(r.push(p, s, 48_000)));
        assert_eq!(r.seconds(), 2);
        assert_eq!(r.stop().result().unwrap(), path);
        check_file(&path);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing left beside it");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The Windows and Linux encoder, wherever ffmpeg is.
    #[test]
    fn records_with_ffmpeg() {
        if !have_ffmpeg() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("icon-ffrec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("b.mp4");
        let mut e = ffmpeg::encoder(&path, 48_000).unwrap();
        feed(|p, s| {
            e.frame(p).unwrap();
            e.sound(s).unwrap();
        });
        e.finish().unwrap();
        check_file(&path);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing left beside it");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
