//! Screenshots and recordings of a machine's screen, on [`AppController`].
//! They work as MiSTerKVMS's do: Copy Screenshot, Save Screenshot and Record,
//! saved without asking in Pictures and Movies (Videos).

use std::path::PathBuf;

use super::{alert, AppAction, AppController};
use crate::controller::ids::cmd;
use crate::controller::{Effect, Enabled};
use crate::model::media;
use crate::model::record::{Finishing, Recorder};

/// What is being recorded, and what was.
pub(super) struct MediaState {
    /// The recording under way, and the machine it is of.
    recording: Option<(usize, Recorder)>,
    finishing: Vec<Finishing>,
    last: Option<PathBuf>,
    pub(super) screenshots: PathBuf,
    pub(super) recordings: PathBuf,
}

impl Default for MediaState {
    fn default() -> Self {
        Self { recording: None, finishing: Vec::new(), last: None, screenshots: media::screenshots_dir(), recordings: media::recordings_dir() }
    }
}

/// "1:05", "1:02:03"
fn clock(s: u64) -> String {
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

impl AppController {
    /// The machine being recorded.
    pub fn recording(&self) -> Option<usize> {
        self.media.recording.as_ref().map(|(slot, _)| *slot)
    }

    /// How long it has been, "0:12", and of which machine when that is not
    /// the one on screen.
    pub fn recording_text(&self) -> Option<String> {
        let (slot, r) = self.media.recording.as_ref()?;
        let of = if *slot == self.selected() { String::new() } else { format!(" ({})", self.machine_label(*slot)) };
        Some(format!("{}{of}", clock(r.seconds())))
    }

    /// What a menu item that does one thing or the other says now: "Power
    /// On" or "Power Off", not a name for both with a check mark.
    pub fn menu_label(&self, id: &str) -> Option<&'static str> {
        Some(match id {
            cmd::POWER => if self.is_on(self.selected()) { "Power Off" } else { "Power On" },
            cmd::RECORD => if self.recording().is_some() { "Stop Recording" } else { "Start Recording" },
            _ => return None,
        })
    }

    pub(super) fn media_enabled(&self, action: &AppAction) -> Enabled {
        let on = || Enabled::when(self.is_on(self.selected()), || "Power the machine on first".into());
        match action {
            AppAction::ToggleRecording if self.recording().is_some() => Enabled::Yes,
            AppAction::ShowRecording => Enabled::when(self.media.last.is_some(), || "Nothing has been recorded yet".into()),
            AppAction::ShowScreenshots | AppAction::SetScreenshotStamp(_) => Enabled::Yes,
            _ => on(),
        }
    }

    pub(super) fn media_action(&mut self, action: AppAction, fx: &mut Vec<Effect>) {
        match action {
            AppAction::CopyScreenshot => match self.screenshot() {
                Ok(s) => fx.push(Effect::CopyImage(s)),
                Err(e) => fx.push(alert("No screenshot", e)),
            },
            AppAction::SaveScreenshot => {
                let dir = self.media.screenshots.clone();
                let saved = self.screenshot().and_then(|s| {
                    let path = media::free_path(&dir, &s.file_name);
                    std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &s.png)).map_err(|e| format!("{}: {e}", path.display()))?;
                    Ok(path)
                });
                match saved {
                    Ok(p) => fx.push(Effect::Toast(format!("Saved {}", p.file_name().unwrap_or_default().to_string_lossy()))),
                    Err(e) => fx.push(alert("The screenshot could not be saved", e)),
                }
            }
            AppAction::SetScreenshotStamp(on) => {
                self.settings.screenshot_stamp = on;
                self.save_settings();
            }
            AppAction::ShowScreenshots => {
                let _ = std::fs::create_dir_all(&self.media.screenshots);
                fx.push(Effect::Reveal(self.media.screenshots.clone()));
            }
            AppAction::ShowRecording => fx.extend(self.media.last.clone().map(Effect::Reveal)),
            AppAction::ToggleRecording => {
                if self.recording().is_some() {
                    return self.stop_recording();
                }
                let slot = self.selected();
                let path = media::free_path(&self.media.recordings, &media::file_name(&self.machine_label(slot), &media::now(), "mp4"));
                match Recorder::start(&path, self.audio_rate()) {
                    Ok(r) => self.media.recording = Some((slot, r)),
                    Err(e) => fx.push(alert("Can't record", e)),
                }
            }
            _ => {}
        }
    }

    fn screenshot(&self) -> Result<media::Screenshot, String> {
        let s = self.selected();
        media::screenshot(&self.picture().rgba, &self.machine_label(s), &media::now(), self.settings.screenshot_stamp)
    }

    /// The frame just run, for the recording: `sound` is its machine's own.
    pub(super) fn record_frame(&mut self, sound: &[f32], rate: u32) {
        let Some((slot, r)) = &mut self.media.recording else { return };
        let going = r.push(&self.net.screen(*slot), sound, rate);
        if !going {
            self.stop_recording(); // it failed; `finish_recordings` says why
        }
    }

    /// End the recording; the file is completed in the background.
    pub(super) fn stop_recording(&mut self) {
        if let Some((_, r)) = self.media.recording.take() {
            self.media.finishing.push(r.stop());
        }
    }

    /// Say which recordings are complete. `wait` for those that are not yet
    /// (the app is closing).
    pub(super) fn finish_recordings(&mut self, wait: bool, fx: &mut Vec<Effect>) {
        while let Some(i) = self.media.finishing.iter().position(|f| wait || f.is_done()) {
            match self.media.finishing.remove(i).result() {
                Ok(p) => {
                    fx.push(Effect::Toast(format!("Saved {}", p.file_name().unwrap_or_default().to_string_lossy())));
                    self.media.last = Some(p);
                }
                Err(e) => fx.push(alert("The recording could not be saved", e)),
            }
        }
    }

    /// Become `next` (another network's controller): the recordings, which
    /// belong to the app, go along.
    pub(super) fn become_network(&mut self, mut next: AppController) {
        self.stop_recording();
        std::mem::swap(&mut next.media, &mut self.media);
        *self = next;
    }
}
