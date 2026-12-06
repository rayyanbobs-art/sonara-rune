use std::fs::File;
use std::io::{BufReader, Read};
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, Stream, StreamConfig};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

use crate::audio::dsp::DspProcessor;
use crate::audio::stream_source::ProgressiveHttpSource;
use crate::model::{AudioDeviceInfo, AudioTelemetry, BufferSizePreset, EqSettings};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const RING_CAP: usize = 262_144; // 131,072 stereo interleaved floats (~2.73s @ 48kHz)

#[derive(Clone, Debug)]
pub enum PlaybackSource {
    Local(PathBuf),
    Url {
        url: String,
        codec_hint: Option<String>,
    },
}

enum DecodeCtrl {
    Seek(f64),
    Stop,
}

struct SharedRing {
    buf: Vec<f32>,
    write_pos: AtomicUsize,
    read_pos: AtomicUsize,
}

impl SharedRing {
    fn new() -> Self {
        Self {
            buf: vec![0.0; RING_CAP],
            write_pos: AtomicUsize::new(0),
            read_pos: AtomicUsize::new(0),
        }
    }

    fn clear(&self) {
        let w = self.write_pos.load(Ordering::Acquire);
        self.read_pos.store(w, Ordering::Release);
    }

    fn len_avail(&self) -> usize {
        let w = self.write_pos.load(Ordering::Acquire);
        let r = self.read_pos.load(Ordering::Acquire);
        w.wrapping_sub(r)
    }

    fn free_space(&self) -> usize {
        (RING_CAP - 2).saturating_sub(self.len_avail())
    }

    fn push_slice(&self, src: &[f32]) -> usize {
        let avail = self.free_space() & !1;
        let n = src.len().min(avail);
        if n == 0 {
            return 0;
        }
        let w = self.write_pos.load(Ordering::Acquire);
        // SAFETY: SPSC queue — only the decode worker writes to `[w..w+n] % RING_CAP`
        // while `free_space()` guarantees the reader has moved past those indices.
        let ptr = self.buf.as_ptr() as *mut f32;
        for (i, &val) in src[..n].iter().enumerate() {
            let idx = (w + i) % RING_CAP;
            unsafe {
                ptr.add(idx).write(val);
            }
        }
        self.write_pos.store(w.wrapping_add(n), Ordering::Release);
        n
    }

    fn pop_slice(&self, dst: &mut [f32]) -> usize {
        let avail = self.len_avail();
        let n = dst.len().min(avail);
        let r = self.read_pos.load(Ordering::Acquire);
        for (i, slot) in dst[..n].iter_mut().enumerate() {
            *slot = self.buf[(r + i) % RING_CAP];
        }
        self.read_pos.store(r.wrapping_add(n), Ordering::Release);
        n
    }
}

unsafe impl Send for SharedRing {}
unsafe impl Sync for SharedRing {}

struct SharedEngineState {
    ring: SharedRing,
    playing: AtomicBool,
    muted: AtomicBool,
    volume_bits: AtomicU32,
    speed_bits: AtomicU32,
    eq_state: Mutex<EqSettings>,
    eq_gen: AtomicU64,
    track_gen: AtomicU64,
    ended_gen: AtomicU64,
    eof_reached: AtomicBool,
    position_ms: AtomicU64,
    duration_ms: AtomicU64,
    telemetry: Mutex<AudioTelemetry>,
    last_error: Mutex<Option<String>>,
    waker: Mutex<Option<rune::Waker>>,
}

impl SharedEngineState {
    fn wake_ui(&self) {
        if let Ok(guard) = self.waker.try_lock() {
            if let Some(w) = guard.as_ref() {
                (w)();
            }
        }
    }

    fn set_error(&self, msg: String) {
        if let Ok(mut err) = self.last_error.lock() {
            *err = Some(msg);
        }
        self.wake_ui();
    }
}

pub struct AudioEngine {
    shared: Arc<SharedEngineState>,
    stream: Option<Stream>,
    active_device_id: String,
    active_buffer: BufferSizePreset,
    output_sample_rate: u32,
    decode_ctrl: Option<mpsc::Sender<DecodeCtrl>>,
    active_cancel: Option<Arc<AtomicBool>>,
    active_source: Option<PlaybackSource>,
}

impl AudioEngine {
    pub fn new(eq: &EqSettings, waker: Option<rune::Waker>) -> Self {
        let shared = Arc::new(SharedEngineState {
            ring: SharedRing::new(),
            playing: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            volume_bits: AtomicU32::new(0.8_f32.to_bits()),
            speed_bits: AtomicU32::new(eq.playback_speed.clamp(0.5, 2.0).to_bits()),
            eq_state: Mutex::new(eq.clone()),
            eq_gen: AtomicU64::new(1),
            track_gen: AtomicU64::new(0),
            ended_gen: AtomicU64::new(0),
            eof_reached: AtomicBool::new(false),
            position_ms: AtomicU64::new(0),
            duration_ms: AtomicU64::new(0),
            telemetry: Mutex::new(AudioTelemetry::default()),
            last_error: Mutex::new(None),
            waker: Mutex::new(waker),
        });

        let mut engine = Self {
            shared,
            stream: None,
            active_device_id: String::new(),
            active_buffer: BufferSizePreset::Auto,
            output_sample_rate: 48000,
            decode_ctrl: None,
            active_cancel: None,
            active_source: None,
        };
        let _ = engine.configure_output("", BufferSizePreset::Auto);
        engine
    }

    pub fn set_waker(&self, waker: rune::Waker) {
        if let Ok(mut g) = self.shared.waker.lock() {
            *g = Some(waker);
        }
    }

    pub fn enumerate_devices() -> Vec<AudioDeviceInfo> {
        let mut out = vec![AudioDeviceInfo {
            id: String::new(),
            name: "System Default".to_string(),
            is_default: true,
            default_rate: 48000,
        }];
        let host = cpal::default_host();
        let default_name = host
            .default_output_device()
            .and_then(|d| d.name().ok())
            .unwrap_or_default();
        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                if let Ok(name) = dev.name() {
                    let rate = dev
                        .default_output_config()
                        .map(|c| c.sample_rate().0)
                        .unwrap_or(48000);
                    out.push(AudioDeviceInfo {
                        id: name.clone(),
                        is_default: name == default_name,
                        name,
                        default_rate: rate,
                    });
                }
            }
        }
        out
    }

    pub fn configure_output(
        &mut self,
        device_id: &str,
        buffer_preset: BufferSizePreset,
    ) -> Result<(), String> {
        self.active_device_id = device_id.to_string();
        self.active_buffer = buffer_preset;
        self.stream = None;

        let host = cpal::default_host();
        let device = if device_id.is_empty() {
            host.default_output_device()
                .ok_or_else(|| "No default WASAPI audio output device found".to_string())?
        } else {
            host.output_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.name().ok().as_deref() == Some(device_id))
                .or_else(|| host.default_output_device())
                .ok_or_else(|| "Selected audio output device unavailable".to_string())?
        };

        let dev_name = device
            .name()
            .unwrap_or_else(|_| "Audio Output".to_string());
        let default_cfg = device
            .default_output_config()
            .map_err(|e| format!("Audio config failed: {e}"))?;

        let sample_format = default_cfg.sample_format();
        let channels = default_cfg.channels().max(2).min(2);
        let sample_rate = default_cfg.sample_rate();
        let chosen_buf = match buffer_preset.frames() {
            Some(frames) => match device.supported_output_configs() {
                Ok(mut cfgs) => {
                    let supports_fixed = cfgs.any(|r| {
                        r.channels() >= channels
                            && match r.buffer_size() {
                                cpal::SupportedBufferSize::Range { min, max } => {
                                    frames >= *min && frames <= *max
                                }
                                cpal::SupportedBufferSize::Unknown => false,
                            }
                    });
                    if supports_fixed {
                        BufferSize::Fixed(frames)
                    } else {
                        BufferSize::Default
                    }
                }
                Err(_) => BufferSize::Default,
            },
            None => BufferSize::Default,
        };

        let config = StreamConfig {
            channels,
            sample_rate,
            buffer_size: chosen_buf,
        };
        let actual_frames = match chosen_buf {
            BufferSize::Fixed(f) => f,
            BufferSize::Default => 512,
        };
        self.output_sample_rate = sample_rate.0;

        {
            let mut tel = self.shared.telemetry.lock().unwrap();
            tel.device_name = dev_name;
            tel.sample_rate = sample_rate.0;
            tel.channels = channels;
            tel.sample_format = match sample_format {
                SampleFormat::F32 => "f32le".to_string(),
                SampleFormat::I16 => "i16".to_string(),
                SampleFormat::U16 => "u16".to_string(),
                _ => "pcm".to_string(),
            };
            tel.buffer_frames = actual_frames;
            tel.latency_ms = (actual_frames as f32 / sample_rate.0.max(1) as f32) * 1000.0;
        }

        let shared = Arc::clone(&self.shared);
        let initial_eq = shared.eq_state.lock().unwrap().clone();
        let mut dsp = DspProcessor::new(sample_rate.0, &initial_eq);
        let mut local_eq_gen = shared.eq_gen.load(Ordering::Relaxed);
        let mut scratch = vec![0.0_f32; 4096];
        let mut callback_count = 0u64;

        let err_shared = Arc::clone(&self.shared);
        let err_cb = move |err: cpal::StreamError| {
            err_shared.set_error(format!("Audio stream error: {err}"));
        };

        let mut i16_scratch = vec![0.0_f32; 4096];
        let sr_f64 = sample_rate.0.max(1) as f64;
        let stream = match sample_format {
            SampleFormat::F32 => device.build_output_stream(
                &config,
                move |data: &mut [f32], _| {
                    run_callback(
                        data,
                        channels as usize,
                        sr_f64,
                        &shared,
                        &mut dsp,
                        &mut local_eq_gen,
                        &mut scratch,
                        &mut callback_count,
                    );
                },
                err_cb,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                &config,
                move |data: &mut [i16], _| {
                    let len = data.len();
                    if i16_scratch.len() < len {
                        i16_scratch.resize(len, 0.0);
                    }
                    let tmp = &mut i16_scratch[..len];
                    run_callback(
                        tmp,
                        channels as usize,
                        sr_f64,
                        &shared,
                        &mut dsp,
                        &mut local_eq_gen,
                        &mut scratch,
                        &mut callback_count,
                    );
                    for (dst, &src) in data.iter_mut().zip(tmp.iter()) {
                        *dst = (src.clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                },
                err_cb,
                None,
            ),
            _ => return Err("Unsupported output sample format".to_string()),
        }
        .map_err(|e| format!("Failed opening output stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("Failed starting output stream: {e}"))?;
        self.stream = Some(stream);
        Ok(())
    }

    pub fn load_and_play(
        &mut self,
        source: PlaybackSource,
        seek_secs: f64,
        known_duration_secs: f64,
    ) -> u64 {
        self.stop_decode();
        let track_gen = self.shared.track_gen.fetch_add(1, Ordering::SeqCst) + 1;
        self.shared.ring.clear();
        self.shared.eof_reached.store(false, Ordering::Release);
        self.shared.playing.store(true, Ordering::Release);
        self.shared
            .position_ms
            .store((seek_secs.max(0.0) * 1000.0) as u64, Ordering::Release);
        self.shared
            .duration_ms
            .store((known_duration_secs.max(0.0) * 1000.0) as u64, Ordering::Release);
        if let Ok(mut e) = self.shared.last_error.lock() {
            *e = None;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        let (ctrl_tx, ctrl_rx) = mpsc::channel();
        self.active_cancel = Some(Arc::clone(&cancel));
        self.decode_ctrl = Some(ctrl_tx);
        self.active_source = Some(source.clone());

        let shared = Arc::clone(&self.shared);
        let dst_rate = self.output_sample_rate.max(8000);
        std::thread::Builder::new()
            .name("sonara-audio-decode".into())
            .spawn(move || {
                decode_worker(source, seek_secs, track_gen, dst_rate, shared, cancel, ctrl_rx);
            })
            .ok();
        track_gen
    }

    pub fn stop_decode(&mut self) {
        if let Some(tx) = self.decode_ctrl.take() {
            let _ = tx.send(DecodeCtrl::Stop);
        }
        if let Some(cancel) = self.active_cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        self.shared.playing.store(false, Ordering::Release);
        self.shared.ring.clear();
    }

    pub fn set_playing(&self, playing: bool) {
        self.shared.playing.store(playing, Ordering::Release);
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Acquire)
    }

    pub fn set_volume(&self, volume: f32) {
        self.shared
            .volume_bits
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }

    pub fn apply_eq(&self, eq: &EqSettings) {
        self.shared
            .speed_bits
            .store(eq.playback_speed.clamp(0.5, 2.0).to_bits(), Ordering::Relaxed);
        if let Ok(mut g) = self.shared.eq_state.lock() {
            *g = eq.clone();
        }
        self.shared.eq_gen.fetch_add(1, Ordering::Release);
    }

    pub fn seek(&mut self, secs: f64) {
        let clamped = secs.max(0.0);
        self.shared
            .position_ms
            .store((clamped * 1000.0) as u64, Ordering::Release);
        self.shared.ring.clear();
        if let Some(tx) = &self.decode_ctrl {
            if tx.send(DecodeCtrl::Seek(clamped)).is_ok() {
                return;
            }
        }
        if let Some(src) = self.active_source.clone() {
            let dur = self.duration_secs();
            self.load_and_play(src, clamped, dur);
        }
    }

    pub fn position_secs(&self) -> f64 {
        self.shared.position_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    pub fn duration_secs(&self) -> f64 {
        self.shared.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    /// Returns `Some(track_gen)` once when a track naturally drains cleanly at EOF.
    pub fn take_ended_generation(&self) -> Option<u64> {
        let ended = self.shared.ended_gen.swap(0, Ordering::AcqRel);
        if ended > 0 && ended == self.shared.track_gen.load(Ordering::Acquire) {
            Some(ended)
        } else {
            None
        }
    }

    pub fn take_error(&self) -> Option<String> {
        self.shared.last_error.lock().ok()?.take()
    }

    pub fn telemetry(&self) -> AudioTelemetry {
        self.shared
            .telemetry
            .lock()
            .map(|t| t.clone())
            .unwrap_or_default()
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop_decode();
    }
}

#[allow(clippy::too_many_arguments)]
fn run_callback(
    data: &mut [f32],
    channels: usize,
    sample_rate_f64: f64,
    shared: &SharedEngineState,
    dsp: &mut DspProcessor,
    local_eq_gen: &mut u64,
    scratch: &mut Vec<f32>,
    callback_count: &mut u64,
) {
    let cur_gen = shared.eq_gen.load(Ordering::Acquire);
    if cur_gen != *local_eq_gen {
        if let Ok(guard) = shared.eq_state.try_lock() {
            dsp.update_eq(&guard);
            *local_eq_gen = cur_gen;
        }
    }

    if !shared.playing.load(Ordering::Acquire) {
        data.fill(0.0);
        return;
    }

    let frames = data.len() / channels.max(1);
    let stereo_len = frames * 2;
    if scratch.len() < stereo_len {
        scratch.resize(stereo_len, 0.0);
    }
    let slice = &mut scratch[..stereo_len];
    let popped = shared.ring.pop_slice(slice);
    if popped < stereo_len {
        slice[popped..].fill(0.0);
    }

    let muted = shared.muted.load(Ordering::Relaxed);
    let vol = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed));
    let gain = if muted { 0.0 } else { vol * vol };

    dsp.process_buffer(slice, gain);

    if channels == 2 {
        data[..stereo_len].copy_from_slice(slice);
    } else {
        for f in 0..frames {
            let l = slice[f * 2];
            let r = slice[f * 2 + 1];
            for ch in 0..channels {
                data[f * channels + ch] = if ch % 2 == 0 { l } else { r };
            }
        }
    }

    let popped_frames = popped / 2;
    if popped_frames > 0 {
        let speed = f32::from_bits(shared.speed_bits.load(Ordering::Relaxed)).clamp(0.5, 2.0) as f64;
        let advance_ms = ((popped_frames as f64 / sample_rate_f64) * speed * 1000.0).round() as u64;
        shared.position_ms.fetch_add(advance_ms, Ordering::Relaxed);
    }

    if shared.eof_reached.load(Ordering::Acquire) && shared.ring.len_avail() == 0 && popped == 0 {
        let tgen = shared.track_gen.load(Ordering::Acquire);
        if shared.ended_gen.load(Ordering::Acquire) != tgen {
            shared.playing.store(false, Ordering::Release);
            shared.ended_gen.store(tgen, Ordering::Release);
            shared.wake_ui();
        }
    }

    *callback_count += 1;
    if (*callback_count).is_multiple_of(2) {
        if let Ok(mut tel) = shared.telemetry.try_lock() {
            tel.rms_db = dsp.rms_db();
            tel.peak_db = dsp.peak_db();
            tel.spectrum = dsp.spectrum;
            tel.waveform = dsp.ordered_waveform();
        }
        shared.wake_ui();
    }
}

fn decode_worker(
    source: PlaybackSource,
    initial_seek: f64,
    track_gen: u64,
    dst_rate: u32,
    shared: Arc<SharedEngineState>,
    cancel: Arc<AtomicBool>,
    ctrl_rx: mpsc::Receiver<DecodeCtrl>,
) {
    let hint_str = match &source {
        PlaybackSource::Local(p) => p.extension().and_then(|e| e.to_str()).unwrap_or("").to_string(),
        PlaybackSource::Url { codec_hint, .. } => codec_hint.clone().unwrap_or_default(),
    };
    let prefer_ffmpeg = hint_str.eq_ignore_ascii_case("opus")
        || hint_str.eq_ignore_ascii_case("webm")
        || hint_str.eq_ignore_ascii_case("wma");

    if !prefer_ffmpeg {
        match run_symphonia_decode(&source, initial_seek, track_gen, dst_rate, &shared, &cancel, &ctrl_rx) {
            Ok(()) => return,
            Err(SymphoniaFallback::Cancelled) => return,
            Err(SymphoniaFallback::NeedFfmpeg(reason)) => {
                if cancel.load(Ordering::Relaxed) || shared.track_gen.load(Ordering::Acquire) != track_gen {
                    return;
                }
                let seek_now = shared.position_ms.load(Ordering::Relaxed) as f64 / 1000.0;
                if let Err(err) = run_ffmpeg_decode(
                    &source,
                    seek_now.max(initial_seek),
                    track_gen,
                    dst_rate,
                    &shared,
                    &cancel,
                    &ctrl_rx,
                ) {
                    if !cancel.load(Ordering::Relaxed) {
                        shared.set_error(format!("{reason}; ffmpeg fallback failed: {err}"));
                    }
                }
                return;
            }
        }
    }

    if let Err(err) = run_ffmpeg_decode(&source, initial_seek, track_gen, dst_rate, &shared, &cancel, &ctrl_rx) {
        if !cancel.load(Ordering::Relaxed) {
            shared.set_error(err);
        }
    }
}

enum SymphoniaFallback {
    Cancelled,
    NeedFfmpeg(String),
}

fn run_symphonia_decode(
    source: &PlaybackSource,
    initial_seek: f64,
    track_gen: u64,
    dst_rate: u32,
    shared: &Arc<SharedEngineState>,
    cancel: &Arc<AtomicBool>,
    ctrl_rx: &mpsc::Receiver<DecodeCtrl>,
) -> Result<(), SymphoniaFallback> {
    let mut hint = Hint::new();
    let mss = match source {
        PlaybackSource::Local(path) => {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                hint.with_extension(ext);
            }
            let file = File::open(path)
                .map_err(|e| SymphoniaFallback::NeedFfmpeg(format!("Open error: {e}")))?;
            MediaSourceStream::new(Box::new(file), Default::default())
        }
        PlaybackSource::Url { url, codec_hint } => {
            if let Some(ch) = codec_hint {
                if ch.contains("mp4") || ch.contains("m4a") || ch.contains("aac") {
                    hint.with_extension("m4a");
                } else if ch.contains("mp3") || ch.contains("mpeg") {
                    hint.with_extension("mp3");
                }
            }
            let src = ProgressiveHttpSource::open(url.clone(), Arc::clone(cancel))
                .map_err(SymphoniaFallback::NeedFfmpeg)?;
            MediaSourceStream::new(Box::new(src), Default::default())
        }
    };

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions {
                enable_gapless: true,
                ..Default::default()
            },
            &MetadataOptions::default(),
        )
        .map_err(|e| SymphoniaFallback::NeedFfmpeg(format!("Probe unsupported: {e}")))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| SymphoniaFallback::NeedFfmpeg("No audio track found".into()))?
        .clone();

    let track_id = track.id;
    let codec_params = &track.codec_params;
    if let (Some(n_frames), Some(tb)) = (codec_params.n_frames, codec_params.time_base) {
        let time = tb.calc_time(n_frames);
        let dur_ms = (time.seconds * 1000) + ((time.frac * 1000.0) as u64);
        if dur_ms > 0 {
            shared.duration_ms.store(dur_ms, Ordering::Release);
        }
    }

    let mut decoder = symphonia::default::get_codecs()
        .make(codec_params, &DecoderOptions::default())
        .map_err(|e| SymphoniaFallback::NeedFfmpeg(format!("Codec init failed: {e}")))?;

    let codec_name = format!("{:?}", codec_params.codec);
    if let Ok(mut tel) = shared.telemetry.lock() {
        tel.codec = codec_name;
        tel.using_ffmpeg_pipe = false;
    }

    if initial_seek > 0.25 {
        let secs = initial_seek.trunc() as u64;
        let frac = initial_seek.fract();
        let _ = format.seek(
            SeekMode::Coarse,
            SeekTo::Time {
                time: Time::new(secs, frac),
                track_id: Some(track_id),
            },
        );
    }

    let mut resampler = LinearResampler::default();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    'decode_loop: loop {
        loop {
            if cancel.load(Ordering::Relaxed) || shared.track_gen.load(Ordering::Acquire) != track_gen {
                return Err(SymphoniaFallback::Cancelled);
            }

            while let Ok(cmd) = ctrl_rx.try_recv() {
                match cmd {
                    DecodeCtrl::Stop => return Err(SymphoniaFallback::Cancelled),
                    DecodeCtrl::Seek(target_secs) => {
                        let secs = target_secs.trunc() as u64;
                        let frac = target_secs.fract();
                        if format
                            .seek(
                                SeekMode::Coarse,
                                SeekTo::Time {
                                    time: Time::new(secs, frac),
                                    track_id: Some(track_id),
                                },
                            )
                            .is_err()
                        {
                            return Err(SymphoniaFallback::NeedFfmpeg(
                                "In-stream seek requires ffmpeg reopen".into(),
                            ));
                        }
                        decoder.reset();
                        resampler.reset();
                        shared.ring.clear();
                        shared
                            .position_ms
                            .store((target_secs * 1000.0) as u64, Ordering::Release);
                        shared.eof_reached.store(false, Ordering::Release);
                    }
                }
            }

            let packet = match format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    shared.eof_reached.store(true, Ordering::Release);
                    break;
                }
                Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::Interrupted => {
                    return Err(SymphoniaFallback::Cancelled);
                }
                Err(SymphoniaError::ResetRequired) => {
                    decoder.reset();
                    continue;
                }
                Err(_) => {
                    shared.eof_reached.store(true, Ordering::Release);
                    break;
                }
            };

            if packet.track_id() != track_id {
                continue;
            }

            let decoded = match decoder.decode(&packet) {
                Ok(d) => d,
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(e) => return Err(SymphoniaFallback::NeedFfmpeg(format!("Decode failed: {e}"))),
            };

            let spec = *decoded.spec();
            let src_rate = spec.rate.max(8000);
            let src_channels = spec.channels.count().max(1);
            let cap = decoded.capacity() as u64;
            let sb = sample_buf.get_or_insert_with(|| SampleBuffer::<f32>::new(cap, spec));
            if sb.capacity() < decoded.frames() * src_channels {
                *sb = SampleBuffer::<f32>::new(cap, spec);
            }
            sb.copy_interleaved_ref(decoded);
            let src_samples = sb.samples();
            let speed = f32::from_bits(shared.speed_bits.load(Ordering::Relaxed)).clamp(0.5, 2.0) as f64;
            let out_stereo = resampler.resample(src_samples, src_channels, src_rate, dst_rate, speed);
            push_all_blocking(&out_stereo, shared, cancel, track_gen);
        }

        while !cancel.load(Ordering::Relaxed) && shared.track_gen.load(Ordering::Acquire) == track_gen {
            match ctrl_rx.try_recv() {
                Ok(DecodeCtrl::Stop) => return Err(SymphoniaFallback::Cancelled),
                Ok(DecodeCtrl::Seek(target_secs)) => {
                    let secs = target_secs.trunc() as u64;
                    let frac = target_secs.fract();
                    if format
                        .seek(
                            SeekMode::Coarse,
                            SeekTo::Time {
                                time: Time::new(secs, frac),
                                track_id: Some(track_id),
                            },
                        )
                        .is_ok()
                    {
                        decoder.reset();
                        resampler.reset();
                        shared.ring.clear();
                        shared
                            .position_ms
                            .store((target_secs * 1000.0) as u64, Ordering::Release);
                        shared.eof_reached.store(false, Ordering::Release);
                        continue 'decode_loop;
                    }
                }
                Err(_) => {}
            }
            if shared.ring.len_avail() == 0 {
                break 'decode_loop;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        break 'decode_loop;
    }

    Ok(())
}

fn run_ffmpeg_decode(
    source: &PlaybackSource,
    initial_seek: f64,
    track_gen: u64,
    dst_rate: u32,
    shared: &Arc<SharedEngineState>,
    cancel: &Arc<AtomicBool>,
    ctrl_rx: &mpsc::Receiver<DecodeCtrl>,
) -> Result<(), String> {
    let ffmpeg = locate_ffmpeg();
    let mut seek_cursor = initial_seek.max(0.0);

    loop {
        if cancel.load(Ordering::Relaxed) || shared.track_gen.load(Ordering::Acquire) != track_gen {
            return Ok(());
        }
        let mut cmd = Command::new(&ffmpeg);
        cmd.arg("-hide_banner").arg("-loglevel").arg("error");
        let input_arg = match source {
            PlaybackSource::Local(p) => p.to_string_lossy().into_owned(),
            PlaybackSource::Url { url, .. } => {
                cmd.args(["-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_delay_max", "2"]);
                url.clone()
            }
        };
        if seek_cursor > 0.25 {
            cmd.arg("-ss").arg(format!("{seek_cursor:.3}"));
        }
        cmd.arg("-i")
            .arg(input_arg)
            .args(["-vn", "-f", "f32le", "-ac", "2", "-ar"])
            .arg(dst_rate.to_string())
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd.spawn().map_err(|e| format!("Failed spawning ffmpeg: {e}"))?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or("Missing ffmpeg stdout")?);

        if let Ok(mut tel) = shared.telemetry.lock() {
            tel.codec = "FFmpeg PCM".to_string();
            tel.using_ffmpeg_pipe = true;
        }

        let mut raw = vec![0u8; 8192];
        let mut resampler = LinearResampler::default();
        let mut restarted_for_seek = false;

        loop {
            if cancel.load(Ordering::Relaxed) || shared.track_gen.load(Ordering::Acquire) != track_gen {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(());
            }
            if let Ok(cmd) = ctrl_rx.try_recv() {
                match cmd {
                    DecodeCtrl::Stop => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Ok(());
                    }
                    DecodeCtrl::Seek(new_pos) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        seek_cursor = new_pos.max(0.0);
                        shared.ring.clear();
                        shared
                            .position_ms
                            .store((seek_cursor * 1000.0) as u64, Ordering::Release);
                        shared.eof_reached.store(false, Ordering::Release);
                        restarted_for_seek = true;
                        break;
                    }
                }
            }

            match stdout.read(&mut raw) {
                Ok(0) => {
                    shared.eof_reached.store(true, Ordering::Release);
                    break;
                }
                Ok(n) => {
                    let aligned = n - (n % 8);
                    if aligned == 0 {
                        continue;
                    }
                    let mut samples = Vec::with_capacity(aligned / 4);
                    for chunk in raw[..aligned].chunks_exact(4) {
                        samples.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
                    }
                    let speed = f32::from_bits(shared.speed_bits.load(Ordering::Relaxed)).clamp(0.5, 2.0) as f64;
                    if (speed - 1.0).abs() < 0.005 {
                        push_all_blocking(&samples, shared, cancel, track_gen);
                    } else {
                        let out = resampler.resample(&samples, 2, dst_rate, dst_rate, speed);
                        push_all_blocking(&out, shared, cancel, track_gen);
                    }
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("ffmpeg read failed: {e}"));
                }
            }
        }
        let _ = child.wait();
        if !restarted_for_seek {
            return Ok(());
        }
    }
}

fn locate_ffmpeg() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for rel in ["ffmpeg.exe", "binaries/ffmpeg.exe", "../binaries/ffmpeg.exe"] {
                let p = dir.join(rel);
                if p.is_file() {
                    return p;
                }
            }
        }
    }
    Path::new("ffmpeg").to_path_buf()
}

fn push_all_blocking(
    mut samples: &[f32],
    shared: &Arc<SharedEngineState>,
    cancel: &Arc<AtomicBool>,
    track_gen: u64,
) {
    while !samples.is_empty() {
        if cancel.load(Ordering::Relaxed) || shared.track_gen.load(Ordering::Acquire) != track_gen {
            return;
        }
        let pushed = shared.ring.push_slice(samples);
        samples = &samples[pushed..];
        if !samples.is_empty() {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
}

#[derive(Default)]
struct LinearResampler {
    phase: f64,
    prev_l: f32,
    prev_r: f32,
    has_prev: bool,
}

impl LinearResampler {
    fn reset(&mut self) {
        self.phase = 0.0;
        self.prev_l = 0.0;
        self.prev_r = 0.0;
        self.has_prev = false;
    }

    fn resample(
        &mut self,
        interleaved: &[f32],
        channels: usize,
        src_rate: u32,
        dst_rate: u32,
        speed: f64,
    ) -> Vec<f32> {
        let frames = interleaved.len() / channels.max(1);
        if frames == 0 {
            return Vec::new();
        }
        if src_rate == dst_rate && channels == 2 && (speed - 1.0).abs() < 0.004 {
            return interleaved.to_vec();
        }

        let step = (src_rate as f64 * speed) / dst_rate.max(1) as f64;
        let estimated = ((frames as f64 / step).ceil() as usize + 4) * 2;
        let mut out = Vec::with_capacity(estimated);

        let frame_lr = |idx: usize| -> (f32, f32) {
            let base = idx * channels;
            let l = interleaved[base];
            let r = if channels >= 2 { interleaved[base + 1] } else { l };
            (l, r)
        };

        if !self.has_prev {
            let (l0, r0) = frame_lr(0);
            self.prev_l = l0;
            self.prev_r = r0;
            self.has_prev = true;
        }

        while self.phase < frames as f64 {
            let idx = self.phase.floor() as isize;
            let frac = (self.phase - idx as f64) as f32;
            let (l0, r0) = if idx <= 0 {
                (self.prev_l, self.prev_r)
            } else {
                frame_lr((idx as usize).min(frames - 1))
            };
            let next_idx = ((idx + 1).max(0) as usize).min(frames - 1);
            let (l1, r1) = frame_lr(next_idx);
            out.push(l0 + (l1 - l0) * frac);
            out.push(r0 + (r1 - r0) * frac);
            self.phase += step;
        }
        self.phase -= frames as f64;
        let (last_l, last_r) = frame_lr(frames - 1);
        self.prev_l = last_l;
        self.prev_r = last_r;
        out
    }
}
