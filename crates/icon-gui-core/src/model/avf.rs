//! The Mac's recorder: H.264 and AAC through AVFoundation, as MiSTerKVMS
//! (apple/.../Recorder.swift) does it.

use std::path::Path;
use std::ptr::{self, NonNull};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_av_foundation::*;
use objc2_core_audio_types::{kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked, kAudioFormatLinearPCM, kAudioFormatMPEG4AAC, AudioStreamBasicDescription};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{
    kCMBlockBufferAssureMemoryNowFlag, CMAudioFormatDescriptionCreate, CMAudioSampleBufferCreateReadyWithPacketDescriptions, CMBlockBuffer, CMFormatDescription, CMSampleBuffer, CMTime,
};
use objc2_core_video::{
    kCVPixelBufferHeightKey, kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey, kCVPixelFormatType_32BGRA, CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferPool, CVPixelBufferUnlockBaseAddress,
};
use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString, NSURL};

use super::media::{HEIGHT, SCALE_X, SCALE_Y, WIDTH};
use super::record::{Encoder, FPS};

/// Generous: text needs it to stay crisp.
const VIDEO_BITS: i64 = (WIDTH * HEIGHT * 10) as i64;
/// How long an encoder that says "wait" is waited for.
const PATIENCE: Duration = Duration::from_secs(5);

pub struct Avf {
    writer: Retained<AVAssetWriter>,
    video: Retained<AVAssetWriterInput>,
    audio: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    format: CFRetained<CMFormatDescription>,
    rate: u32,
    frames: i64,
    samples: i64,
    /// The last picture, and the encoder's buffer with it: an unchanged
    /// screen sends the same buffer again.
    last: Vec<u8>,
    buffer: Option<CFRetained<CVPixelBuffer>>,
}

type Settings = Retained<NSDictionary<NSString, AnyObject>>;

fn dict(pairs: &[(&NSString, &AnyObject)]) -> Settings {
    let (k, v): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    NSDictionary::from_slices(&k, &v)
}

fn num(n: i64) -> Retained<NSNumber> {
    NSNumber::new_i64(n)
}

/// A constant the framework exports (weakly linked, so it may be missing).
fn key<T: ?Sized>(k: Option<&'static T>) -> Result<&'static T, String> {
    k.ok_or_else(|| "this macOS can't record video".to_string())
}

impl Avf {
    pub fn new(path: &Path, rate: u32) -> Result<Self, String> {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        // SAFETY: each call gets the object types its documentation asks for.
        unsafe {
            let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, key(AVFileTypeMPEG4)?).map_err(|e| e.localizedDescription().to_string())?;
            let colours = dict(&[
                (key(AVVideoColorPrimariesKey)?, key(AVVideoColorPrimaries_ITU_R_709_2)?),
                (key(AVVideoTransferFunctionKey)?, key(AVVideoTransferFunction_ITU_R_709_2)?),
                (key(AVVideoYCbCrMatrixKey)?, key(AVVideoYCbCrMatrix_ITU_R_709_2)?),
            ]);
            let compression = dict(&[
                (key(AVVideoAverageBitRateKey)?, &num(VIDEO_BITS)),
                (key(AVVideoExpectedSourceFrameRateKey)?, &num(FPS as i64)),
                (key(AVVideoProfileLevelKey)?, key(AVVideoProfileLevelH264HighAutoLevel)?),
            ]);
            let video = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                key(AVMediaTypeVideo)?,
                Some(&dict(&[
                    (key(AVVideoCodecKey)?, key(AVVideoCodecTypeH264)?),
                    (key(AVVideoWidthKey)?, &num(WIDTH as i64)),
                    (key(AVVideoHeightKey)?, &num(HEIGHT as i64)),
                    (key(AVVideoColorPropertiesKey)?, &colours),
                    (key(AVVideoCompressionPropertiesKey)?, &compression),
                ])),
            );
            video.setExpectsMediaDataInRealTime(true);
            let cf = |k: &'static objc2_core_foundation::CFString| -> &NSString { &*(k as *const _ as *const NSString) }; // toll-free bridged
            let adaptor = AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(
                &video,
                Some(&dict(&[
                    (cf(kCVPixelBufferPixelFormatTypeKey), &num(kCVPixelFormatType_32BGRA as i64)),
                    (cf(kCVPixelBufferWidthKey), &num(WIDTH as i64)),
                    (cf(kCVPixelBufferHeightKey), &num(HEIGHT as i64)),
                ])),
            );
            // The audio keys belong to AVFAudio; each one's value is its name.
            let audio = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                key(AVMediaTypeAudio)?,
                Some(&dict(&[
                    (ns_string!("AVFormatIDKey"), &num(kAudioFormatMPEG4AAC as i64)),
                    (ns_string!("AVSampleRateKey"), &num(48_000)),
                    (ns_string!("AVNumberOfChannelsKey"), &num(1)),
                    (ns_string!("AVEncoderBitRateKey"), &num(128_000)),
                ])),
            );
            audio.setExpectsMediaDataInRealTime(true);
            writer.addInput(&video);
            writer.addInput(&audio);
            let mut asbd = AudioStreamBasicDescription {
                mSampleRate: rate as f64,
                mFormatID: kAudioFormatLinearPCM,
                mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
                mBytesPerPacket: 4,
                mFramesPerPacket: 1,
                mBytesPerFrame: 4,
                mChannelsPerFrame: 1,
                mBitsPerChannel: 32,
                mReserved: 0,
            };
            let mut format = ptr::null();
            let r = CMAudioFormatDescriptionCreate(None, NonNull::from(&mut asbd), 0, ptr::null(), 0, ptr::null(), None, NonNull::from(&mut format));
            let format = NonNull::new(format as *mut CMFormatDescription).filter(|_| r == 0).map(|p| CFRetained::from_raw(p)).ok_or("no sound format")?;
            if !writer.startWriting() {
                return Err(failure(&writer));
            }
            writer.startSessionAtSourceTime(CMTime::new(0, FPS as i32));
            Ok(Self { writer, video, audio, adaptor, format, rate, frames: 0, samples: 0, last: Vec::new(), buffer: None })
        }
    }

    /// Wait until `input` takes more.
    fn ready(&self, input: &AVAssetWriterInput) -> Result<(), String> {
        let since = Instant::now();
        // SAFETY: plain property reads on objects this thread owns.
        while !unsafe { input.isReadyForMoreMediaData() } {
            if unsafe { self.writer.status() } != AVAssetWriterStatus::Writing {
                return Err(failure(&self.writer));
            }
            if since.elapsed() > PATIENCE {
                return Err("the video encoder stopped".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    /// `rgba` (640 x 240) at 4:3 in one of the encoder's buffers.
    fn buffer(&self, rgba: &[u8]) -> Result<CFRetained<CVPixelBuffer>, String> {
        // SAFETY: the pool's buffers are WIDTH x HEIGHT BGRA (the adaptor was
        // asked for that), written only between lock and unlock.
        unsafe {
            let pool = self.adaptor.pixelBufferPool().ok_or_else(|| failure(&self.writer))?;
            let mut raw: *mut CVPixelBuffer = ptr::null_mut();
            CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut raw));
            let buf = CFRetained::from_raw(NonNull::new(raw).ok_or("no video buffer")?);
            CVPixelBufferLockBaseAddress(&buf, CVPixelBufferLockFlags(0));
            let (base, stride) = (CVPixelBufferGetBaseAddress(&buf) as *mut u8, CVPixelBufferGetBytesPerRow(&buf));
            let mut line = Vec::with_capacity(WIDTH * 4);
            for (y, row) in rgba.chunks_exact(640 * 4).enumerate() {
                line.clear();
                for px in row.chunks_exact(4) {
                    for _ in 0..SCALE_X {
                        line.extend_from_slice(&[px[2], px[1], px[0], 255]);
                    }
                }
                for k in 0..SCALE_Y {
                    ptr::copy_nonoverlapping(line.as_ptr(), base.add((y * SCALE_Y + k) * stride), line.len());
                }
            }
            CVPixelBufferUnlockBaseAddress(&buf, CVPixelBufferLockFlags(0));
            Ok(buf)
        }
    }
}

fn failure(w: &AVAssetWriter) -> String {
    // SAFETY: a plain property read.
    unsafe { w.error() }.map(|e| e.localizedDescription().to_string()).unwrap_or_else(|| "the file could not be written".into())
}

impl Encoder for Avf {
    fn frame(&mut self, rgba: &[u8]) -> Result<(), String> {
        self.ready(&self.video)?;
        if self.buffer.is_none() || self.last != rgba {
            self.buffer = Some(self.buffer(rgba)?);
            self.last = rgba.to_vec();
        }
        let buf = self.buffer.as_ref().expect("made above");
        // SAFETY: a buffer from this adaptor's pool; times only grow.
        if !unsafe { self.adaptor.appendPixelBuffer_withPresentationTime(buf, CMTime::new(self.frames, FPS as i32)) } {
            return Err(failure(&self.writer));
        }
        self.frames += 1;
        Ok(())
    }

    fn sound(&mut self, samples: &[f32]) -> Result<(), String> {
        if samples.is_empty() {
            return Ok(());
        }
        self.ready(&self.audio)?;
        let bytes = std::mem::size_of_val(samples);
        // SAFETY: the block owns `bytes` bytes (allocated at once, as the flag
        // asks) and gets exactly the samples' bytes.
        let ok = unsafe {
            let mut block: *mut CMBlockBuffer = ptr::null_mut();
            let r = CMBlockBuffer::create_with_memory_block(None, ptr::null_mut(), bytes, None, ptr::null(), 0, bytes, kCMBlockBufferAssureMemoryNowFlag, NonNull::from(&mut block));
            let block = CFRetained::from_raw(NonNull::new(block).filter(|_| r == 0).ok_or("no sound buffer")?);
            CMBlockBuffer::replace_data_bytes(NonNull::new(samples.as_ptr() as *mut _).expect("not empty"), &block, 0, bytes);
            let mut sample: *mut CMSampleBuffer = ptr::null_mut();
            let r = CMAudioSampleBufferCreateReadyWithPacketDescriptions(
                None,
                &block,
                &self.format,
                samples.len() as isize,
                CMTime::new(self.samples, self.rate as i32),
                ptr::null(),
                NonNull::from(&mut sample),
            );
            let sample = CFRetained::from_raw(NonNull::new(sample).filter(|_| r == 0).ok_or("no sound sample")?);
            self.audio.appendSampleBuffer(&sample)
        };
        if !ok {
            return Err(failure(&self.writer));
        }
        self.samples += samples.len() as i64;
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<(), String> {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        // SAFETY: the inputs are done with; the block only signals.
        unsafe {
            self.video.markAsFinished();
            self.audio.markAsFinished();
            self.writer.endSessionAtSourceTime(CMTime::new(self.frames, FPS as i32));
            self.writer.finishWritingWithCompletionHandler(&RcBlock::new(move || {
                let _ = tx.send(());
            }));
        }
        let _ = rx.recv();
        match unsafe { self.writer.status() } {
            AVAssetWriterStatus::Completed => Ok(()),
            _ => Err(failure(&self.writer)),
        }
    }
}
