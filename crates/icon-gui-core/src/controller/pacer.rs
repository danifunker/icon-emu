//! How many emulated frames a shell's frame timer runs when it fires.
//!
//! The machines run at 60 frames a second of emulated time, whatever the
//! display manages. A shell's timer fires when its main loop gets round to
//! it, which on a slow display (software OpenGL, a VM, Xvfb) can be a few
//! times a second. Running only a frame or three per firing then slows the
//! emulated machine down with the display: the ROM's timers run late and
//! the machine crawls. So every firing runs all the frames that are due, up
//! to a quarter of a second's worth, and only a real stall (the computer
//! asleep, a debugger) starts the count afresh instead of replaying it.

use std::time::{Duration, Instant};

/// One emulated frame.
pub const FRAME: Duration = Duration::from_micros(16_667);

/// The most frames one firing runs: a quarter of a second.
pub const MAX_CATCH_UP: u32 = 15;

/// Further behind than this (a second), the time is given up, not replayed.
pub const STALL: u32 = 60;

/// Keeps the emulated clock in step with the wall clock.
#[derive(Debug, Default, Clone)]
pub struct FramePacer {
    next: Option<Instant>,
}

impl FramePacer {
    pub fn new() -> Self {
        Self::default()
    }

    /// The timer fired at `now`: how many frames to run (0 if none is due yet).
    pub fn due(&mut self, now: Instant) -> u32 {
        let next = self.next.unwrap_or(now);
        if now < next {
            return 0;
        }
        let behind = ((now - next).as_micros() / FRAME.as_micros()) as u32;
        if behind > STALL {
            self.next = Some(now + FRAME);
            return 1;
        }
        let frames = (behind + 1).min(MAX_CATCH_UP);
        self.next = Some(next + FRAME * frames);
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_firing_runs_one_frame() {
        let mut p = FramePacer::new();
        let t = Instant::now();
        assert_eq!(p.due(t), 1);
        assert_eq!(p.due(t), 0);
        assert_eq!(p.due(t + FRAME), 1);
    }

    #[test]
    fn a_slow_display_keeps_real_time() {
        // Firing every 200 ms for 10 s still runs 60 frames a second.
        let mut p = FramePacer::new();
        let t = Instant::now();
        let mut frames = 0;
        for i in 0..=50 {
            frames += p.due(t + Duration::from_millis(200 * i));
        }
        assert!((595..=605).contains(&frames), "{frames}");
    }

    #[test]
    fn a_long_gap_is_caught_up_over_several_firings() {
        let mut p = FramePacer::new();
        let t = Instant::now();
        assert_eq!(p.due(t), 1);
        // Half a second later, 30 frames in all are due: a quarter of a
        // second's worth per firing until they have run, then none.
        let later = t + Duration::from_millis(500);
        assert_eq!(p.due(later), MAX_CATCH_UP);
        assert_eq!(1 + MAX_CATCH_UP + p.due(later), 30);
        assert_eq!(p.due(later), 0);
    }

    #[test]
    fn a_stall_is_given_up() {
        let mut p = FramePacer::new();
        let t = Instant::now();
        p.due(t);
        let later = t + Duration::from_secs(5);
        assert_eq!(p.due(later), 1);
        assert_eq!(p.due(later), 0);
    }
}
