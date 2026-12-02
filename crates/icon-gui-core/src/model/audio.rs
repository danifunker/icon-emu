//! Sound output: the machines' speakers and speech, mixed by the network,
//! played through the host's default output device.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// At most this much sound waits to be played; more is dropped, so a stall
/// never builds up a delay.
const MAX_QUEUE_SECONDS: f32 = 0.25;

pub struct Output {
    _stream: cpal::Stream,
    queue: Arc<Mutex<VecDeque<f32>>>,
    rate: u32,
}

impl Output {
    /// Open the default output device. `None` when there is none, or it
    /// refuses a float stream.
    pub fn open() -> Option<Self> {
        let device = cpal::default_host().default_output_device()?;
        let config = device.default_output_config().ok()?;
        if config.sample_format() != cpal::SampleFormat::F32 {
            return None;
        }
        let config: cpal::StreamConfig = config.into();
        let channels = config.channels as usize;
        let rate = config.sample_rate.0;
        let queue = Arc::new(Mutex::new(VecDeque::<f32>::new()));
        let q = queue.clone();
        let stream = device
            .build_output_stream(
                &config,
                move |out: &mut [f32], _| {
                    let mut q = q.lock().unwrap();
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
        Some(Self { _stream: stream, queue, rate })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Queue mono samples.
    pub fn push(&self, samples: &[f32]) {
        let mut q = self.queue.lock().unwrap();
        q.extend(samples);
        let max = (self.rate as f32 * MAX_QUEUE_SECONDS) as usize;
        if q.len() > max {
            let drop = q.len() - max;
            q.drain(..drop);
        }
    }
}
