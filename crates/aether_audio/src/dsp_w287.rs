//! Blender 5.2.2 LTS / Audaspace audio DSP parity:
//! - Constant-power stereo panning (`extern/audaspace/src/respec/ChannelMapperReader.cpp:164-177`,
//!   `extern/audaspace/src/devices/SoftwareDevice.cpp:254`)
//! - Linear resampling (`extern/audaspace/src/respec/LinearResampleReader.cpp:147-158`)
//! - Cubic (Catmull-Rom) and anti-aliased windowed-sinc resampling
//! - Multi-strip mixing with linear fade-in/fade-out envelopes (`extern/audaspace/src/fx/FaderReader.cpp`,
//!   `extern/audaspace/src/respec/Mixer.cpp`) and clipping control
//! - IEEE float32 WAV export & PCM16 roundtrip helpers.

use crate::pcm_w2::decode_wav;
use crate::AudioBuffer;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI};

/// Compute exact Audaspace `ChannelMapperReader` constant-power gains `(left, right)`
/// for a mono source panned in `[-1.0, 1.0]` (`-1` hard left, `0` center, `+1` hard right).
/// Matches `SoftwareDevice.cpp:254` (`mono_angle = pan * PI/2`) and `ChannelMapperReader.cpp:175-176`.
pub fn pan_mono_gains(pan: f32) -> (f32, f32) {
    let p = (pan.clamp(-1.0, 1.0)) as f64;
    let theta = p * FRAC_PI_2;
    let angle_left = -FRAC_PI_2 - theta;
    let angle_right = FRAC_PI_2 - theta;
    let angle = angle_right - angle_left; // PI
    let gl = (FRAC_PI_2 * angle_left / angle).cos() as f32;
    let gr = (FRAC_PI_2 * angle_right / angle).cos() as f32;
    (gl, gr)
}

/// Stereo balance gains `(left, right)` preserving unity `(1.0, 1.0)` at center (`pan == 0.0`).
/// Attenuates the opposite channel with sine-law taper (`[-1, 1]`).
pub fn pan_stereo_balance_gains(pan: f32) -> (f32, f32) {
    let p = (pan.clamp(-1.0, 1.0)) as f64;
    if p <= 0.0 {
        (1.0, ((1.0 + p) * FRAC_PI_2).sin() as f32)
    } else {
        (((1.0 - p) * FRAC_PI_2).sin() as f32, 1.0)
    }
}

/// Pan a mono or stereo [`AudioBuffer`] to a stereo output buffer using Audaspace constant-power
/// law for mono inputs and equal-power balance taper for stereo inputs.
pub fn pan_to_stereo(buf: &AudioBuffer, pan: f32) -> Result<AudioBuffer, String> {
    let ch = buf.channels as usize;
    if ch != 1 && ch != 2 {
        return Err("pan_to_stereo supports mono or stereo inputs only".into());
    }
    if buf.samples.len() % ch != 0 {
        return Err("Partial audio frame".into());
    }
    let frames = buf.samples.len() / ch;
    let mut out = Vec::with_capacity(frames * 2);
    if ch == 1 {
        let (gl, gr) = pan_mono_gains(pan);
        for &s in &buf.samples {
            out.push(s * gl);
            out.push(s * gr);
        }
    } else {
        let (gl, gr) = pan_stereo_balance_gains(pan);
        for frame in buf.samples.chunks_exact(2) {
            out.push(frame[0] * gl);
            out.push(frame[1] * gr);
        }
    }
    Ok(AudioBuffer {
        sample_rate: buf.sample_rate,
        channels: 2,
        samples: out,
    })
}

/// Resampling quality / kernel selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ResampleMode {
    Linear,
    Cubic,
    Sinc { half_taps: usize },
}

/// Resample an interleaved [`AudioBuffer`] to `target_rate`.
pub fn resample(buf: &AudioBuffer, target_rate: u32, mode: ResampleMode) -> Result<AudioBuffer, String> {
    if buf.sample_rate == 0 || target_rate == 0 || buf.channels == 0 {
        return Err("Sample rate and channel count must be positive".into());
    }
    let ch = buf.channels as usize;
    if buf.samples.len() % ch != 0 {
        return Err("Partial audio frame".into());
    }
    if buf.sample_rate == target_rate {
        return Ok(buf.clone());
    }
    let in_frames = buf.samples.len() / ch;
    if in_frames == 0 {
        return Ok(AudioBuffer {
            sample_rate: target_rate,
            channels: buf.channels,
            samples: Vec::new(),
        });
    }
    let factor = target_rate as f64 / buf.sample_rate as f64;
    let out_frames = (in_frames as f64 * factor).floor() as usize;
    let mut out = vec![0.0_f32; out_frames * ch];

    let sample_at = |idx: isize, c: usize| -> f64 {
        if idx < 0 || (idx as usize) >= in_frames {
            0.0
        } else {
            buf.samples[idx as usize * ch + c] as f64
        }
    };

    for i in 0..out_frames {
        let spos = (i as f64) / factor;
        match mode {
            ResampleMode::Linear => {
                // Exact interpolation kernel from Audaspace LinearResampleReader.cpp:153-156.
                let lo = spos.floor() as isize;
                let hi = spos.ceil() as isize;
                let frac = spos - lo as f64;
                for c in 0..ch {
                    let y0 = sample_at(lo, c);
                    let y1 = sample_at(hi, c);
                    out[i * ch + c] = (y0 + frac * (y1 - y0)) as f32;
                }
            }
            ResampleMode::Cubic => {
                // 4-point Catmull-Rom cubic interpolation.
                let idx = spos.floor() as isize;
                let t = spos - idx as f64;
                let t2 = t * t;
                let t3 = t2 * t;
                for c in 0..ch {
                    let p0 = sample_at(idx - 1, c);
                    let p1 = sample_at(idx, c);
                    let p2 = sample_at(idx + 1, c);
                    let p3 = sample_at(idx + 2, c);
                    let v = 0.5
                        * ((2.0 * p1)
                            + (-p0 + p2) * t
                            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                            + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
                    out[i * ch + c] = v as f32;
                }
            }
            ResampleMode::Sinc { half_taps } => {
                let taps = half_taps.clamp(2, 64);
                let cutoff = factor.min(1.0);
                let center = spos.floor() as isize;
                let radius = (taps as f64 / cutoff).ceil() as isize;
                for c in 0..ch {
                    let mut sum = 0.0_f64;
                    let mut wsum = 0.0_f64;
                    for k in (center - radius)..=(center + radius) {
                        let d = spos - k as f64;
                        let u = d / (taps as f64 / cutoff);
                        if u.abs() >= 1.0 {
                            continue;
                        }
                        // Hann-windowed sinc lowpass kernel.
                        let x = d * cutoff;
                        let sinc = if x.abs() < 1e-12 {
                            1.0
                        } else {
                            let px = PI * x;
                            px.sin() / px
                        };
                        let win = 0.5 * (1.0 + (PI * u).cos());
                        let w = sinc * win * cutoff;
                        sum += sample_at(k, c) * w;
                        wsum += w;
                    }
                    out[i * ch + c] = if wsum.abs() > 1e-12 { (sum / wsum) as f32 } else { 0.0 };
                }
            }
        }
    }

    Ok(AudioBuffer {
        sample_rate: target_rate,
        channels: buf.channels,
        samples: out,
    })
}

/// Output clipping policy for multi-strip mixing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ClipMode {
    #[default]
    Clamp,
    SoftTanh,
    None,
}

/// Audio strip placed on a sample timeline for mixing.
#[derive(Debug, Clone)]
pub struct AudioStrip {
    pub buffer: AudioBuffer,
    pub start_frame: usize,
    pub gain: f32,
    /// Pan in `[-1.0, 1.0]` applied with Audaspace constant-power (mono) or balance taper (stereo).
    pub pan: f32,
    /// Linear fade-in length in output frames (`FaderReader.cpp`).
    pub fade_in_frames: usize,
    /// Linear fade-out length in output frames (`FaderReader.cpp`).
    pub fade_out_frames: usize,
    pub muted: bool,
}

/// Evaluate linear fade envelope matching Audaspace `FaderReader.cpp:61-71`.
pub fn fade_envelope(frame_in_strip: usize, strip_frames: usize, fade_in: usize, fade_out: usize) -> f32 {
    let mut env = 1.0_f32;
    if fade_in > 0 && frame_in_strip < fade_in {
        env = env.min((frame_in_strip as f32) / (fade_in as f32));
    }
    if fade_out > 0 && strip_frames > 0 {
        let fade_start = strip_frames.saturating_sub(fade_out);
        if frame_in_strip >= fade_start {
            let t = ((frame_in_strip - fade_start) as f32) / (fade_out as f32);
            env = env.min((1.0 - t).clamp(0.0, 1.0));
        }
    }
    env.clamp(0.0, 1.0)
}

/// Mix multiple audio strips to a stereo output buffer matching Audaspace `Mixer::mix` + `FaderReader`.
pub fn mix_strips_stereo(
    strips: &[AudioStrip],
    target_rate: u32,
    total_frames: usize,
    master_gain: f32,
    clip_mode: ClipMode,
    resample_mode: ResampleMode,
) -> Result<AudioBuffer, String> {
    if target_rate == 0 {
        return Err("target_rate must be positive".into());
    }
    let mut acc = vec![0.0_f64; total_frames * 2];
    for strip in strips {
        if strip.muted || strip.start_frame >= total_frames {
            continue;
        }
        let rs = resample(&strip.buffer, target_rate, resample_mode)?;
        let st = pan_to_stereo(&rs, strip.pan)?;
        let strip_frames = st.samples.len() / 2;
        let max_copy = strip_frames.min(total_frames - strip.start_frame);
        for i in 0..max_copy {
            let env = fade_envelope(i, strip_frames, strip.fade_in_frames, strip.fade_out_frames);
            let g = (strip.gain * env) as f64;
            let dst_i = (strip.start_frame + i) * 2;
            acc[dst_i] += st.samples[i * 2] as f64 * g;
            acc[dst_i + 1] += st.samples[i * 2 + 1] as f64 * g;
        }
    }
    let mg = master_gain as f64;
    let samples = acc
        .into_iter()
        .map(|v| {
            let x = v * mg;
            let y = match clip_mode {
                ClipMode::Clamp => x.clamp(-1.0, 1.0),
                ClipMode::SoftTanh => x.tanh(),
                ClipMode::None => x,
            };
            y as f32
        })
        .collect();
    Ok(AudioBuffer {
        sample_rate: target_rate,
        channels: 2,
        samples,
    })
}

/// Encode an [`AudioBuffer`] as a standard IEEE float32 RIFF/WAVE file (`audio_format = 3`).
pub fn to_wav_f32(buf: &AudioBuffer) -> Vec<u8> {
    let data_bytes = (buf.samples.len() * 4) as u32;
    let byte_rate = buf.sample_rate * buf.channels as u32 * 4;
    let block_align = buf.channels * 4;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    out.extend_from_slice(&buf.channels.to_le_bytes());
    out.extend_from_slice(&buf.sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in &buf.samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Roundtrip an [`AudioBuffer`] through PCM16 WAV encode + decode and return `(decoded, max_abs_err)`.
pub fn wav_pcm16_roundtrip(buf: &AudioBuffer) -> Result<(AudioBuffer, f32), String> {
    let wav = buf.to_wav_pcm16();
    let decoded = decode_wav(&wav, buf.samples.len().max(1))?;
    if decoded.samples.len() != buf.samples.len() {
        return Err("PCM16 roundtrip sample count mismatch".into());
    }
    let max_err = buf
        .samples
        .iter()
        .zip(&decoded.samples)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    Ok((decoded, max_err))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_power_pan_conserves_energy() {
        for p in [-1.0_f32, -0.5, 0.0, 0.35, 1.0] {
            let (l, r) = pan_mono_gains(p);
            assert!(((l * l + r * r) - 1.0).abs() < 1e-6, "p={p} l={l} r={r}");
        }
        assert!((pan_mono_gains(-1.0).0 - 1.0).abs() < 1e-6);
        assert!(pan_mono_gains(-1.0).1.abs() < 1e-6);
        assert!(pan_mono_gains(1.0).0.abs() < 1e-6);
        assert!((pan_mono_gains(1.0).1 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn resample_mix_and_wav_roundtrips() {
        let s1 = AudioBuffer::sine_wave(24000, 440.0, 0.1, 0.6);
        let rs_lin = resample(&s1, 48000, ResampleMode::Linear).unwrap();
        let rs_cub = resample(&s1, 48000, ResampleMode::Cubic).unwrap();
        let rs_sinc = resample(&s1, 48000, ResampleMode::Sinc { half_taps: 12 }).unwrap();
        assert_eq!(rs_lin.samples.len(), 4800);
        assert_eq!(rs_cub.samples.len(), 4800);
        assert_eq!(rs_sinc.samples.len(), 4800);

        let mixed = mix_strips_stereo(
            &[
                AudioStrip {
                    buffer: s1,
                    start_frame: 0,
                    gain: 0.9,
                    pan: -0.5,
                    fade_in_frames: 480,
                    fade_out_frames: 480,
                    muted: false,
                },
                AudioStrip {
                    buffer: AudioBuffer::sine_wave(48000, 660.0, 0.1, 0.9),
                    start_frame: 1200,
                    gain: 0.9,
                    pan: 0.5,
                    fade_in_frames: 0,
                    fade_out_frames: 0,
                    muted: false,
                },
            ],
            48000,
            6000,
            1.0,
            ClipMode::Clamp,
            ResampleMode::Linear,
        )
        .unwrap();
        assert_eq!(mixed.samples.len(), 12000);
        let (_, err16) = wav_pcm16_roundtrip(&mixed).unwrap();
        // `to_wav_pcm16` scales by 32767 while `pcm_w2::decode_wav` divides by 32768:
        // worst-case bound at full-scale +/-1.0 is 1/32768 (scale) + 0.5/32768 (round) = 1.5/32768.
        assert!(err16 <= 1.5 / 32768.0 + 1e-6, "err16={err16}");
        let f32_wav = to_wav_f32(&mixed);
        let dec_f32 = decode_wav(&f32_wav, 20000).unwrap();
        assert_eq!(dec_f32.samples, mixed.samples);
    }
}
