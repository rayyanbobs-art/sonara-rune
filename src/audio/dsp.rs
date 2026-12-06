use std::f64::consts::PI;
use std::sync::Arc;

use rustfft::{Fft, FftPlanner, num_complex::Complex};

use crate::model::{EQ_FREQUENCIES, EqSettings, SpatialMode};

/// Stereo Transposed Direct Form II biquad filter using `f64` coefficients and states
/// so 31 Hz low-frequency shelving remains accurate without coefficient quantization noise.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1_l: f64,
    z2_l: f64,
    z1_r: f64,
    z2_r: f64,
}

impl Default for Biquad {
    fn default() -> Self {
        Self::identity()
    }
}

impl Biquad {
    pub fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn peaking(sample_rate: f64, freq: f64, gain_db: f64, q: f64) -> Self {
        if gain_db.abs() < 0.05 || freq >= sample_rate * 0.49 {
            return Self::identity();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let alpha = w0.sin() / (2.0 * q);
        let cos_w0 = w0.cos();

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn low_shelf(sample_rate: f64, freq: f64, gain_db: f64, q: f64) -> Self {
        if gain_db.abs() < 0.05 || freq >= sample_rate * 0.49 {
            return Self::identity();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn high_shelf(sample_rate: f64, freq: f64, gain_db: f64, q: f64) -> Self {
        if gain_db.abs() < 0.05 || freq >= sample_rate * 0.49 {
            return Self::identity();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    #[inline]
    pub fn set_coeffs(&mut self, other: &Self) {
        self.b0 = other.b0;
        self.b1 = other.b1;
        self.b2 = other.b2;
        self.a1 = other.a1;
        self.a2 = other.a2;
    }

    #[allow(dead_code)]
    #[inline]
    pub fn reset(&mut self) {
        self.z1_l = 0.0;
        self.z2_l = 0.0;
        self.z1_r = 0.0;
        self.z2_r = 0.0;
    }

    #[inline]
    pub fn process_stereo(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = in_l as f64;
        let yl = self.b0 * xl + self.z1_l;
        self.z1_l = self.b1 * xl - self.a1 * yl + self.z2_l;
        self.z2_l = self.b2 * xl - self.a2 * yl;

        let xr = in_r as f64;
        let yr = self.b0 * xr + self.z1_r;
        self.z1_r = self.b1 * xr - self.a1 * yr + self.z2_r;
        self.z2_r = self.b2 * xr - self.a2 * yr;

        (yl as f32, yr as f32)
    }

    pub fn magnitude_db(&self, sample_rate: f64, freq: f64) -> f64 {
        let w = 2.0 * PI * freq / sample_rate;
        let cos_w = w.cos();
        let cos_2w = (2.0 * w).cos();
        let sin_w = w.sin();
        let sin_2w = (2.0 * w).sin();

        let num_re = self.b0 + self.b1 * cos_w + self.b2 * cos_2w;
        let num_im = -self.b1 * sin_w - self.b2 * sin_2w;
        let den_re = 1.0 + self.a1 * cos_w + self.a2 * cos_2w;
        let den_im = -self.a1 * sin_w - self.a2 * sin_2w;

        let num_sq = num_re * num_re + num_im * num_im;
        let den_sq = (den_re * den_re + den_im * den_im).max(1e-18);
        10.0 * (num_sq / den_sq).max(1e-12).log10()
    }
}

/// Evaluates the exact cumulative dB magnitude curve of `eq` at `freq` for GPU UI plotting.
pub fn eq_curve_db(eq: &EqSettings, sample_rate: f64, freq: f64) -> f32 {
    if !eq.enabled {
        return 0.0;
    }
    let mut total_db = 0.0;
    for (idx, &band_freq) in EQ_FREQUENCIES.iter().enumerate() {
        let gain = eq.bands[idx] as f64;
        let bq = match idx {
            0 => Biquad::low_shelf(sample_rate, band_freq as f64, gain, 0.707),
            9 => Biquad::high_shelf(sample_rate, band_freq as f64, gain, 0.707),
            _ => Biquad::peaking(sample_rate, band_freq as f64, gain, 1.41),
        };
        total_db += bq.magnitude_db(sample_rate, freq);
    }
    if eq.bass_boost_db.abs() >= 0.05 {
        total_db += Biquad::low_shelf(sample_rate, 85.0, eq.bass_boost_db as f64, 0.707)
            .magnitude_db(sample_rate, freq);
    }
    if eq.treble_boost_db.abs() >= 0.05 {
        total_db += Biquad::high_shelf(sample_rate, 10000.0, eq.treble_boost_db as f64, 0.707)
            .magnitude_db(sample_rate, freq);
    }
    total_db.clamp(-18.0, 18.0) as f32
}

const FFT_LEN: usize = 1024;
const DELAY_CAP: usize = 4096;

pub struct DspProcessor {
    sample_rate: f64,
    eq_enabled: bool,
    spatial: SpatialMode,
    loudness_norm: bool,
    bands: [Biquad; 10],
    bass_shelf: Biquad,
    treble_shelf: Biquad,
    club_warmth: Biquad,
    hall_damping: Biquad,
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    delay_idx: usize,
    rms_env: f64,
    fft: Arc<dyn Fft<f32>>,
    hann: Vec<f32>,
    ring: [f32; FFT_LEN],
    ring_pos: usize,
    samples_since_fft: usize,
    pub spectrum: [f32; 32],
    pub waveform: [f32; 48],
    wave_pos: usize,
    wave_decimate: usize,
    peak_hold: f32,
    rms_db: f32,
    peak_db: f32,
}

impl DspProcessor {
    pub fn new(sample_rate: u32, eq: &EqSettings) -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_LEN);
        let hann: Vec<f32> = (0..FFT_LEN)
            .map(|i| {
                let phase = 2.0 * std::f32::consts::PI * i as f32 / (FFT_LEN - 1) as f32;
                0.5 * (1.0 - phase.cos())
            })
            .collect();
        let mut proc = Self {
            sample_rate: sample_rate.max(8000) as f64,
            eq_enabled: eq.enabled,
            spatial: eq.spatial,
            loudness_norm: eq.loudness_norm,
            bands: [Biquad::identity(); 10],
            bass_shelf: Biquad::identity(),
            treble_shelf: Biquad::identity(),
            club_warmth: Biquad::identity(),
            hall_damping: Biquad::identity(),
            delay_l: vec![0.0; DELAY_CAP],
            delay_r: vec![0.0; DELAY_CAP],
            delay_idx: 0,
            rms_env: 0.12,
            fft,
            hann,
            ring: [0.0; FFT_LEN],
            ring_pos: 0,
            samples_since_fft: 0,
            spectrum: [0.0; 32],
            waveform: [0.0; 48],
            wave_pos: 0,
            wave_decimate: 0,
            peak_hold: 0.0,
            rms_db: -96.0,
            peak_db: -96.0,
        };
        proc.update_eq(eq);
        proc
    }

    #[allow(dead_code)]
    pub fn set_sample_rate(&mut self, sample_rate: u32, eq: &EqSettings) {
        self.sample_rate = sample_rate.max(8000) as f64;
        self.reset_states();
        self.update_eq(eq);
    }

    #[allow(dead_code)]
    pub fn reset_states(&mut self) {
        for b in &mut self.bands {
            b.reset();
        }
        self.bass_shelf.reset();
        self.treble_shelf.reset();
        self.club_warmth.reset();
        self.hall_damping.reset();
        self.delay_l.fill(0.0);
        self.delay_r.fill(0.0);
        self.delay_idx = 0;
        self.rms_env = 0.12;
        self.spectrum.fill(0.0);
        self.waveform.fill(0.0);
        self.rms_db = -96.0;
        self.peak_db = -96.0;
    }

    pub fn update_eq(&mut self, eq: &EqSettings) {
        self.eq_enabled = eq.enabled;
        self.spatial = eq.spatial;
        self.loudness_norm = eq.loudness_norm;
        let sr = self.sample_rate;
        for (idx, &freq) in EQ_FREQUENCIES.iter().enumerate() {
            let gain = eq.bands[idx] as f64;
            let next = match idx {
                0 => Biquad::low_shelf(sr, freq as f64, gain, 0.707),
                9 => Biquad::high_shelf(sr, freq as f64, gain, 0.707),
                _ => Biquad::peaking(sr, freq as f64, gain, 1.41),
            };
            self.bands[idx].set_coeffs(&next);
        }
        self.bass_shelf
            .set_coeffs(&Biquad::low_shelf(sr, 85.0, eq.bass_boost_db as f64, 0.707));
        self.treble_shelf
            .set_coeffs(&Biquad::high_shelf(sr, 10000.0, eq.treble_boost_db as f64, 0.707));
        self.club_warmth
            .set_coeffs(&Biquad::low_shelf(sr, 75.0, 3.2, 0.75));
        self.hall_damping
            .set_coeffs(&Biquad::high_shelf(sr, 6500.0, -2.5, 0.707));
    }

    pub fn process_buffer(&mut self, interleaved: &mut [f32], gain: f32) {
        let frames = interleaved.len() / 2;
        if frames == 0 {
            return;
        }
        let tap_l = ((self.sample_rate * 0.017) as usize).clamp(64, DELAY_CAP - 1);
        let tap_r = ((self.sample_rate * 0.024) as usize).clamp(64, DELAY_CAP - 1);
        let mut block_peak = 0.0_f32;
        let mut block_sq_sum = 0.0_f64;

        for frame in interleaved.chunks_exact_mut(2) {
            let mut l = frame[0];
            let mut r = frame[1];

            if self.eq_enabled {
                for b in &mut self.bands {
                    (l, r) = b.process_stereo(l, r);
                }
                (l, r) = self.bass_shelf.process_stereo(l, r);
                (l, r) = self.treble_shelf.process_stereo(l, r);
            }

            match self.spatial {
                SpatialMode::Studio => {}
                SpatialMode::Wide => {
                    let mid = (l + r) * 0.5;
                    let side = (l - r) * 0.5;
                    l = mid * 0.94 + side * 1.38;
                    r = mid * 0.94 - side * 1.38;
                }
                SpatialMode::Club => {
                    (l, r) = self.club_warmth.process_stereo(l, r);
                    let mid = (l + r) * 0.5;
                    let side = (l - r) * 0.5;
                    l = mid + side * 1.18;
                    r = mid - side * 1.18;
                }
                SpatialMode::Concert => {
                    let delayed_r = self.delay_r[(self.delay_idx + DELAY_CAP - tap_l) % DELAY_CAP];
                    let delayed_l = self.delay_l[(self.delay_idx + DELAY_CAP - tap_r) % DELAY_CAP];
                    let (wet_l, wet_r) = self.hall_damping.process_stereo(delayed_r, -delayed_l);
                    self.delay_l[self.delay_idx] = l;
                    self.delay_r[self.delay_idx] = r;
                    self.delay_idx = (self.delay_idx + 1) % DELAY_CAP;

                    let mid = (l + r) * 0.5;
                    let side = (l - r) * 0.5;
                    l = mid * 0.92 + side * 1.24 + wet_l * 0.16;
                    r = mid * 0.92 - side * 1.24 + wet_r * 0.16;
                }
            }

            if self.loudness_norm {
                let mono_sq = 0.5 * ((l as f64) * (l as f64) + (r as f64) * (r as f64));
                let coeff = if mono_sq > self.rms_env { 0.002 } else { 0.00018 };
                self.rms_env = self.rms_env * (1.0 - coeff) + mono_sq * coeff;
                let rms = self.rms_env.sqrt();
                if rms > 0.0025 {
                    // Target -14 dBFS RMS (~0.20 linear) with bounded correction + soft peak ceiling.
                    let auto_gain = (0.20 / rms).clamp(0.45, 2.6) as f32;
                    l *= auto_gain;
                    r *= auto_gain;
                }
            }

            l = soft_limit(l * gain);
            r = soft_limit(r * gain);
            frame[0] = l;
            frame[1] = r;

            let mono = (l + r) * 0.5;
            self.ring[self.ring_pos] = mono;
            self.ring_pos = (self.ring_pos + 1) % FFT_LEN;
            self.samples_since_fft += 1;

            self.wave_decimate += 1;
            if self.wave_decimate >= 8 {
                self.wave_decimate = 0;
                self.waveform[self.wave_pos] = mono;
                self.wave_pos = (self.wave_pos + 1) % self.waveform.len();
            }

            let abs_peak = l.abs().max(r.abs());
            if abs_peak > block_peak {
                block_peak = abs_peak;
            }
            block_sq_sum += 0.5 * ((l as f64) * (l as f64) + (r as f64) * (r as f64));

            if self.samples_since_fft >= 512 {
                self.samples_since_fft = 0;
                self.compute_fft();
            }
        }

        let block_rms = (block_sq_sum / frames as f64).sqrt() as f32;
        self.rms_db = if block_rms > 1e-6 {
            (20.0 * block_rms.log10()).max(-96.0)
        } else {
            -96.0
        };
        self.peak_hold = (self.peak_hold * 0.88).max(block_peak);
        self.peak_db = if self.peak_hold > 1e-6 {
            (20.0 * self.peak_hold.log10()).max(-96.0)
        } else {
            -96.0
        };
    }

    pub fn rms_db(&self) -> f32 {
        self.rms_db
    }

    pub fn peak_db(&self) -> f32 {
        self.peak_db
    }

    pub fn ordered_waveform(&self) -> [f32; 48] {
        let mut out = [0.0; 48];
        let n = out.len();
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.waveform[(self.wave_pos + i) % n];
        }
        out
    }

    fn compute_fft(&mut self) {
        let mut buf = [Complex::new(0.0_f32, 0.0); FFT_LEN];
        for (i, slot) in buf.iter_mut().enumerate() {
            let sample = self.ring[(self.ring_pos + i) % FFT_LEN];
            slot.re = sample * self.hann[i];
        }
        self.fft.process(&mut buf);

        let nyquist_bins = FFT_LEN / 2;
        let min_freq = 32.0_f64;
        let max_freq = (self.sample_rate * 0.45).min(16500.0).max(4000.0);
        let log_ratio = (max_freq / min_freq).ln();
        let norm_scale = 2.0 / (FFT_LEN as f32 * 0.5);

        for (band, slot) in self.spectrum.iter_mut().enumerate() {
            let f0 = min_freq * (log_ratio * (band as f64) / 32.0).exp();
            let f1 = min_freq * (log_ratio * ((band + 1) as f64) / 32.0).exp();
            let b0 = ((f0 * FFT_LEN as f64 / self.sample_rate).floor() as usize).clamp(1, nyquist_bins - 1);
            let b1 = ((f1 * FFT_LEN as f64 / self.sample_rate).ceil() as usize).clamp(b0 + 1, nyquist_bins);

            let mut max_mag = 0.0_f32;
            for bin in b0..b1 {
                let mag = buf[bin].norm() * norm_scale;
                if mag > max_mag {
                    max_mag = mag;
                }
            }
            let db = if max_mag > 1e-6 { 20.0 * max_mag.log10() } else { -72.0 };
            let level = ((db + 64.0) / 58.0).clamp(0.0, 1.0);
            let target = level.powf(0.85);
            *slot = if target > *slot {
                *slot * 0.35 + target * 0.65
            } else {
                *slot * 0.84 + target * 0.16
            };
        }
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    let ax = x.abs();
    if ax <= 0.88 {
        x
    } else {
        let excess = (ax - 0.88) / 0.12;
        let shaped = 0.88 + 0.115 * excess.tanh();
        x.signum() * shaped.min(0.995)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_wave(freq: f64, sr: f64, len: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(len * 2);
        for i in 0..len {
            let s = (2.0 * PI * freq * i as f64 / sr).sin() as f32 * 0.25;
            out.push(s);
            out.push(s);
        }
        out
    }

    fn rms_energy(buf: &[f32]) -> f32 {
        let skip = buf.len() / 3;
        let tail = &buf[skip..];
        let sq: f32 = tail.iter().map(|s| s * s).sum::<f32>() / tail.len() as f32;
        sq.sqrt()
    }

    #[test]
    fn flat_eq_preserves_unity_gain() {
        let eq = EqSettings::default();
        let mut dsp = DspProcessor::new(48000, &eq);
        let original = sine_wave(1000.0, 48000.0, 4096);
        let mut processed = original.clone();
        dsp.process_buffer(&mut processed, 1.0);
        let ratio = rms_energy(&processed) / rms_energy(&original);
        assert!((ratio - 1.0).abs() < 0.02, "expected unity gain, got {ratio}");
    }

    #[test]
    fn eq_boost_at_1khz_amplifies_1khz_without_affecting_bass() {
        let mut eq = EqSettings::default();
        eq.bands[5] = 6.0; // 1000 Hz +6 dB
        let mut dsp_mid = DspProcessor::new(48000, &eq);
        let orig_1k = sine_wave(1000.0, 48000.0, 8192);
        let mut proc_1k = orig_1k.clone();
        dsp_mid.process_buffer(&mut proc_1k, 1.0);
        let boost_ratio = rms_energy(&proc_1k) / rms_energy(&orig_1k);
        assert!(boost_ratio > 1.85 && boost_ratio < 2.15, "expected ~2.0x boost, got {boost_ratio}");

        let mut dsp_low = DspProcessor::new(48000, &eq);
        let orig_60 = sine_wave(60.0, 48000.0, 8192);
        let mut proc_60 = orig_60.clone();
        dsp_low.process_buffer(&mut proc_60, 1.0);
        let low_ratio = rms_energy(&proc_60) / rms_energy(&orig_60);
        assert!((low_ratio - 1.0).abs() < 0.05, "60 Hz shouldn't change much, got {low_ratio}");
    }

    #[test]
    fn fft_detects_active_frequency_band() {
        let eq = EqSettings::default();
        let mut dsp = DspProcessor::new(48000, &eq);
        let mut tone = sine_wave(1000.0, 48000.0, 4096);
        dsp.process_buffer(&mut tone, 1.0);
        let (peak_band, &peak_val) = dsp
            .spectrum
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap();
        assert!(peak_val > 0.4, "FFT peak too small: {peak_val}");
        assert!((14..=20).contains(&peak_band), "expected ~1kHz band, got {peak_band}");
    }
}
