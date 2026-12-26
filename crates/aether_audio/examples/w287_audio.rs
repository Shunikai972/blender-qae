use aether_audio::dsp_w287::{
    fade_envelope, mix_strips_stereo, pan_mono_gains, pan_stereo_balance_gains, pan_to_stereo,
    resample, to_wav_f32, wav_pcm16_roundtrip, AudioStrip, ClipMode, ResampleMode,
};
use aether_audio::pcm_w2::decode_wav;
use aether_audio::AudioBuffer;
use std::fs;

fn fmt_f32s(xs: &[f32]) -> String {
    format!(
        "[{}]",
        xs.iter().map(|v| format!("{v:.9}")).collect::<Vec<_>>().join(",")
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out_wav_f32 = args.first().map(String::as_str);

    // 1. Constant-power mono pan gains (ChannelMapperReader.cpp:175-176 + SoftwareDevice.cpp:254)
    let pans = [-1.0_f32, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 1.0];
    let mono_gains: Vec<String> = pans
        .iter()
        .map(|&p| {
            let (l, r) = pan_mono_gains(p);
            format!("[{p:.2},{l:.9},{r:.9}]")
        })
        .collect();
    let stereo_gains: Vec<String> = pans
        .iter()
        .map(|&p| {
            let (l, r) = pan_stereo_balance_gains(p);
            format!("[{p:.2},{l:.9},{r:.9}]")
        })
        .collect();

    // 2. Resampling linear / cubic / sinc
    let src_24k = AudioBuffer::sine_wave(24000, 440.0, 0.05, 0.7);
    let lin_48k = resample(&src_24k, 48000, ResampleMode::Linear).unwrap();
    let cub_48k = resample(&src_24k, 48000, ResampleMode::Cubic).unwrap();
    let sinc_48k = resample(&src_24k, 48000, ResampleMode::Sinc { half_taps: 16 }).unwrap();

    let src_48k = AudioBuffer::sine_wave(48000, 440.0, 0.05, 0.7);
    let lin_32k = resample(&src_48k, 32000, ResampleMode::Linear).unwrap();
    let sinc_32k = resample(&src_48k, 32000, ResampleMode::Sinc { half_taps: 16 }).unwrap();

    // Analytic sine errors on interior samples (excluding filter edge)
    let sine_err = |buf: &AudioBuffer, freq: f64, amp: f64, margin: usize| -> f64 {
        let mut mx = 0.0_f64;
        for i in margin..(buf.samples.len().saturating_sub(margin)) {
            let t = i as f64 / buf.sample_rate as f64;
            let expected = (std::f64::consts::TAU * freq * t).sin() * amp;
            mx = mx.max((buf.samples[i] as f64 - expected).abs());
        }
        mx
    };

    // 3. Multi-strip mix with pan, gain, fade-in/out, mute, clip
    let s_a = AudioBuffer::sine_wave(24000, 440.0, 0.02, 0.8);
    let s_b = AudioBuffer::sine_wave(48000, 880.0, 0.02, 0.9);
    let s_mute = AudioBuffer::sine_wave(48000, 220.0, 0.02, 1.0);
    let strips = vec![
        AudioStrip {
            buffer: s_a.clone(),
            start_frame: 0,
            gain: 0.8,
            pan: -0.6,
            fade_in_frames: 120,
            fade_out_frames: 120,
            muted: false,
        },
        AudioStrip {
            buffer: s_b.clone(),
            start_frame: 240,
            gain: 0.9,
            pan: 0.5,
            fade_in_frames: 60,
            fade_out_frames: 60,
            muted: false,
        },
        AudioStrip {
            buffer: s_mute,
            start_frame: 0,
            gain: 1.0,
            pan: 0.0,
            fade_in_frames: 0,
            fade_out_frames: 0,
            muted: true,
        },
    ];
    let mixed_clamp = mix_strips_stereo(&strips, 48000, 1200, 1.2, ClipMode::Clamp, ResampleMode::Linear).unwrap();
    let mixed_tanh = mix_strips_stereo(&strips, 48000, 1200, 1.2, ClipMode::SoftTanh, ResampleMode::Linear).unwrap();
    let mixed_none = mix_strips_stereo(&strips, 48000, 1200, 1.2, ClipMode::None, ResampleMode::Linear).unwrap();

    // 4. PCM16 and IEEE F32 WAV roundtrip
    let panned_mono = pan_to_stereo(&AudioBuffer::sine_wave(48000, 500.0, 0.02, 0.6), 0.3).unwrap();
    let (_, pcm16_rt_err) = wav_pcm16_roundtrip(&panned_mono).unwrap();
    let wav_f32 = to_wav_f32(&panned_mono);
    if let Some(p) = out_wav_f32 {
        fs::write(p, &wav_f32).expect("write f32 wav");
    }
    let dec_f32 = decode_wav(&wav_f32, 100_000).unwrap();
    let f32_rt_err = panned_mono
        .samples
        .iter()
        .zip(&dec_f32.samples)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);

    let fade_probe: Vec<f32> = [0, 30, 60, 120, 500, 840, 900, 959]
        .iter()
        .map(|&i| fade_envelope(i, 960, 120, 120))
        .collect();

    println!(
        "{{\"mono_gains\":[{}],\"stereo_gains\":[{}],\"lin_48k_head\":{},\"lin_48k_len\":{},\"lin_32k_head\":{},\"lin_32k_len\":{},\"sine_err\":{{\"lin_48k\":{:.9},\"cub_48k\":{:.9},\"sinc_48k\":{:.9},\"lin_32k\":{:.9},\"sinc_32k\":{:.9}}},\"fade_probe\":{},\"mix_clamp_len\":{},\"mix_clamp_max\":{:.9},\"mix_tanh_max\":{:.9},\"mix_none_max\":{:.9},\"mix_clamp_slice\":{},\"mix_tanh_slice\":{},\"mix_none_slice\":{},\"pcm16_rt_err\":{:.9},\"f32_rt_err\":{:.9},\"f32_frames\":{}}}",
        mono_gains.join(","),
        stereo_gains.join(","),
        fmt_f32s(&lin_48k.samples[..64]),
        lin_48k.samples.len(),
        fmt_f32s(&lin_32k.samples[..64]),
        lin_32k.samples.len(),
        sine_err(&lin_48k, 440.0, 0.7, 8),
        sine_err(&cub_48k, 440.0, 0.7, 8),
        sine_err(&sinc_48k, 440.0, 0.7, 48),
        sine_err(&lin_32k, 440.0, 0.7, 8),
        sine_err(&sinc_32k, 440.0, 0.7, 48),
        fmt_f32s(&fade_probe),
        mixed_clamp.samples.len(),
        mixed_clamp.samples.iter().map(|v| v.abs()).fold(0.0_f32, f32::max),
        mixed_tanh.samples.iter().map(|v| v.abs()).fold(0.0_f32, f32::max),
        mixed_none.samples.iter().map(|v| v.abs()).fold(0.0_f32, f32::max),
        fmt_f32s(&mixed_clamp.samples[600..616]),
        fmt_f32s(&mixed_tanh.samples[600..616]),
        fmt_f32s(&mixed_none.samples[600..616]),
        pcm16_rt_err,
        f32_rt_err,
        panned_mono.samples.len() / 2,
    );
}
