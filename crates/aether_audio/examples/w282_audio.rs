use aether_audio::pcm_w2::{decode_wav, validate};
use aether_audio::AudioBuffer;
use std::fs;

fn fmt_f32_slice(xs: &[f32]) -> String {
    let inner: Vec<String> = xs.iter().map(|v| format!("{v:.9}")).collect();
    format!("[{}]", inner.join(","))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Modes:
    //   decode <wav1> <wav2> ...
    //   encode_sine <out_wav>
    if args.first().map(String::as_str) == Some("encode_sine") {
        let out_path = &args[1];
        let buf = AudioBuffer::sine_wave(48000, 440.0, 0.1, 0.5);
        let wav = buf.to_wav_pcm16();
        fs::write(out_path, &wav).expect("write sine wav");
        let rt = decode_wav(&wav, 100_000).expect("round-trip decode");
        let frames = validate(&rt, 100_000).expect("validate round-trip");
        let max_rt_err = buf
            .samples
            .iter()
            .zip(&rt.samples)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        let rms_curve = buf.lipsync_rms_per_frame(24.0, 1, 4);
        let rms_json: Vec<String> = rms_curve
            .iter()
            .map(|(f, v)| format!("[{f},{v:.9}]"))
            .collect();
        // Analytic stereo RMS invariant
        let mono_len = 4800usize;
        let mut stereo_samples = Vec::with_capacity(mono_len * 2);
        for i in 0..mono_len {
            let s = (std::f32::consts::TAU * 480.0 * (i as f32) / 48000.0).sin() * 0.6;
            stereo_samples.push(s);
            stereo_samples.push(s);
        }
        let stereo = AudioBuffer {
            sample_rate: 48000,
            channels: 2,
            samples: stereo_samples,
        };
        let stereo_rms = stereo.lipsync_rms_per_frame(24.0, 1, 3);
        let stereo_json: Vec<String> = stereo_rms
            .iter()
            .map(|(f, v)| format!("[{f},{v:.9}]"))
            .collect();
        // Strict reject guards on sine wav
        let mut trunc_all_err = true;
        for cut in [0, 4, 12, 20, 40, 43, wav.len() - 1] {
            if decode_wav(&wav[..cut], 100_000).is_ok() {
                trunc_all_err = false;
            }
        }
        let budget_err = decode_wav(&wav, 10).is_err();
        let mut bad_align = wav.clone();
        bad_align[32] = 0;
        let align_err = decode_wav(&bad_align, 100_000).is_err();
        let mut bad_data_sz = wav.clone();
        bad_data_sz[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        let data_sz_err = decode_wav(&bad_data_sz, 100_000).is_err();
        let mut bad_partial = wav.clone();
        let odd_len = wav.len() - 1;
        bad_partial.truncate(odd_len);
        bad_partial[4..8].copy_from_slice(&((odd_len - 8) as u32).to_le_bytes());
        let cur_data_len = u32::from_le_bytes(bad_partial[40..44].try_into().unwrap());
        bad_partial[40..44].copy_from_slice(&(cur_data_len - 1).to_le_bytes());
        let partial_err = decode_wav(&bad_partial, 100_000).is_err();
        // Float32 NaN and >1.0 reject
        let mut fl = Vec::new();
        fl.extend_from_slice(b"RIFF");
        fl.extend_from_slice(&(36 + 4u32).to_le_bytes());
        fl.extend_from_slice(b"WAVEfmt ");
        fl.extend_from_slice(&16u32.to_le_bytes());
        fl.extend_from_slice(&3u16.to_le_bytes());
        fl.extend_from_slice(&1u16.to_le_bytes());
        fl.extend_from_slice(&48000u32.to_le_bytes());
        fl.extend_from_slice(&(48000u32 * 4).to_le_bytes());
        fl.extend_from_slice(&4u16.to_le_bytes());
        fl.extend_from_slice(&32u16.to_le_bytes());
        fl.extend_from_slice(b"data");
        fl.extend_from_slice(&4u32.to_le_bytes());
        let mut fl_nan = fl.clone();
        fl_nan.extend_from_slice(&f32::NAN.to_le_bytes());
        let mut fl_ovr = fl;
        fl_ovr.extend_from_slice(&1.25f32.to_le_bytes());
        let nan_err = decode_wav(&fl_nan, 16).is_err();
        let ovr_err = decode_wav(&fl_ovr, 16).is_err();

        println!(
            "{{\"sr\":{},\"ch\":{},\"samples\":{},\"frames\":{frames},\"dur_s\":{:.12},\"wav_bytes\":{},\"max_rt_err\":{max_rt_err:.9},\"rms\":[{}],\"stereo_rms\":[{}],\"guards\":{{\"trunc\":{trunc_all_err},\"budget\":{budget_err},\"align\":{align_err},\"data_sz\":{data_sz_err},\"partial\":{partial_err},\"nan\":{nan_err},\"ovr\":{ovr_err}}}}}",
            buf.sample_rate,
            buf.channels,
            buf.samples.len(),
            buf.duration_seconds(),
            wav.len(),
            rms_json.join(","),
            stereo_json.join(","),
        );
        return;
    }

    if args.first().map(String::as_str) == Some("decode") {
        let mut entries = Vec::new();
        for p in &args[1..] {
            let bytes = fs::read(p).expect("read wav");
            match decode_wav(&bytes, 1_000_000) {
                Ok(buf) => {
                    let frames = validate(&buf, 1_000_000).expect("validate decoded");
                    let head = &buf.samples[..buf.samples.len().min(16)];
                    let max_abs = buf.samples.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
                    let rms = if buf.samples.is_empty() {
                        0.0
                    } else {
                        (buf.samples.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>()
                            / buf.samples.len() as f64)
                            .sqrt()
                    };
                    entries.push(format!(
                        "{{\"path\":\"{}\",\"ok\":true,\"sr\":{},\"ch\":{},\"frames\":{frames},\"count\":{},\"dur_s\":{:.12},\"max_abs\":{max_abs:.9},\"rms\":{rms:.9},\"head\":{},\"samples\":{}}}",
                        p.replace('\\', "/"),
                        buf.sample_rate,
                        buf.channels,
                        buf.samples.len(),
                        buf.duration_seconds(),
                        fmt_f32_slice(head),
                        if buf.samples.len() <= 64 { fmt_f32_slice(&buf.samples) } else { format!("\"LEN:{}\"", buf.samples.len()) }
                    ));
                }
                Err(e) => {
                    entries.push(format!(
                        "{{\"path\":\"{}\",\"ok\":false,\"err\":\"{}\"}}",
                        p.replace('\\', "/"),
                        e.replace('"', "\\\"")
                    ));
                }
            }
        }
        println!("{{\"items\":[{}]}}", entries.join(","));
    }
}
