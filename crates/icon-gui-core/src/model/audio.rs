//! Sound output: the machines' speakers and speech, mixed by the network,
//! played through the host's default output device.
//!
//! The device is opened, and its stream kept, on a thread of its own: finding
//! and opening a sound device can take seconds (an ALSA configuration that
//! probes for a sound server that is not there), and the shell's main thread
//! runs the machines, so it must never wait for it. Until the stream is up,
//! samples are dropped.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};

/// At most this much sound waits to be played; more is dropped, so a stall
/// never builds up a delay.
const MAX_QUEUE_SECONDS: f32 = 0.25;

/// The rate the network mixes for until the device says its own.
const DEFAULT_RATE: u32 = 48_000;

pub struct Output {
    queue: Arc<Mutex<VecDeque<f32>>>,
    /// The device's rate once its stream plays; 0 until then (or if there
    /// is no device).
    rate: Arc<AtomicU32>,
    /// Dropping this ends the audio thread, and the stream with it.
    _keep: mpsc::Sender<()>,
}

impl Output {
    /// Start opening the default output device. Returns at once; sound
    /// plays once the device is open, and never if there is none or it
    /// refuses a float stream. `None` only if no thread could be started.
    pub fn open() -> Option<Self> {
        let queue = Arc::new(Mutex::new(VecDeque::<f32>::new()));
        let rate = Arc::new(AtomicU32::new(0));
        let (keep, gone) = mpsc::channel::<()>();
        let (q, r) = (queue.clone(), rate.clone());
        std::thread::Builder::new()
            .name("icon-audio".into())
            .spawn(move || {
                // The stream lives on this thread (it need not be Send), until
                // the Output is dropped.
                let Some(_stream) = start(q, &r) else { return };
                let _ = gone.recv();
            })
            .ok()?;
        Some(Self { queue, rate, _keep: keep })
    }

    /// The rate to mix for.
    pub fn rate(&self) -> u32 {
        match self.rate.load(Ordering::Acquire) {
            0 => DEFAULT_RATE,
            r => r,
        }
    }

    /// Queue mono samples (dropped until the device is open).
    pub fn push(&self, samples: &[f32]) {
        let rate = self.rate.load(Ordering::Acquire);
        if rate == 0 {
            return;
        }
        let mut q = self.queue.lock().unwrap();
        q.extend(samples);
        let max = (rate as f32 * MAX_QUEUE_SECONDS) as usize;
        if q.len() > max {
            let drop = q.len() - max;
            q.drain(..drop);
        }
    }
}

/// Open the default device and play from `queue`; sets `rate` once it plays.
fn start(queue: Arc<Mutex<VecDeque<f32>>>, rate: &AtomicU32) -> Option<cpal::Stream> {
    let device = cpal::default_host().default_output_device()?;
    let config = device.default_output_config().ok()?;
    if config.sample_format() != cpal::SampleFormat::F32 {
        return None;
    }
    let config: cpal::StreamConfig = config.into();
    let channels = config.channels as usize;
    let sample_rate = config.sample_rate;
    let stream = device
        .build_output_stream(
            config,
            move |out: &mut [f32], _| {
                let mut q = queue.lock().unwrap();
                for frame in out.chunks_mut(channels) {
                    let v = q.pop_front().unwrap_or(0.0);
                    frame.iter_mut().for_each(|s| *s = v);
                }
            },
            |e| eprintln!("audio: {e}"),
            None,
        )
        .ok()?;
    stream.play().ok()?;
    rate.store(sample_rate, Ordering::Release);
    Some(stream)
}
