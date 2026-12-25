#![forbid(unsafe_code)]
//! Audio PCM buffer, WAV encode/decode, and per-frame RMS/lip-sync envelope extractor.

pub mod pcm_w2;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioBuffer {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved normalized samples in `[-1.0, 1.0]`.
    pub samples: Vec<f32>,
}

impl AudioBuffer {
    pub fn sine_wave(sample_rate: u32, freq_hz: f32, duration_s: f32, amplitude: f32) -> Self {
        let total = (sample_rate as f32 * duration_s).round() as usize;
        let samples = (0..total)
            .map(|i| {
                let t = (i as f32) / (sample_rate as f32);
                (std::f32::consts::TAU * freq_hz * t).sin() * amplitude
            })
            .collect();
        Self { sample_rate, channels: 1, samples }
    }

    pub fn duration_seconds(&self) -> f64 {
        (self.samples.len() as f64) / ((self.sample_rate.max(1) as usize * self.channels.max(1) as usize) as f64)
    }

    /// Compute normalized RMS lip-sync curve sampled per video frame.
    pub fn lipsync_rms_per_frame(&self, fps: f64, frame_start: i32, frame_end: i32) -> Vec<(i32, f32)> {
        let ch = self.channels.max(1) as usize;
        let mut out = Vec::new();
        for f in frame_start..=frame_end {
            let t0 = (f as f64 - 1.0) / fps.max(1.0);
            let t1 = (f as f64) / fps.max(1.0);
            let i0 = (((t0 * self.sample_rate as f64) as usize).saturating_mul(ch)).min(self.samples.len());
            let i1 = (((t1 * self.sample_rate as f64) as usize).saturating_mul(ch)).min(self.samples.len());
            if i1 <= i0 {
                out.push((f, 0.0));
                continue;
            }
            let sum_sq: f64 = self.samples[i0..i1].iter().map(|&s| if s.is_finite() {f64::from(s).powi(2)} else {0.}).sum();
            let rms = (sum_sq / ((i1 - i0) as f64)).sqrt().clamp(0.0, 1.0) as f32;
            out.push((f, rms));
        }
        out
    }

    pub fn to_wav_pcm16(&self) -> Vec<u8> {
        let data_bytes = (self.samples.len() * 2) as u32;
        let byte_rate = self.sample_rate * self.channels as u32 * 2;
        let block_align = self.channels * 2;
        let mut out = Vec::with_capacity(44 + data_bytes as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&self.channels.to_le_bytes());
        out.extend_from_slice(&self.sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for &s in &self.samples {
            let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_and_lipsync_rms_work() {
        let a = AudioBuffer::sine_wave(48000, 440.0, 0.5, 0.8);
        let wav = a.to_wav_pcm16();
        assert!(wav.starts_with(b"RIFF"));
        let curve = a.lipsync_rms_per_frame(24.0, 1, 12);
        assert_eq!(curve.len(), 12);
        assert!(curve[0].1 > 0.5);
    }
}
