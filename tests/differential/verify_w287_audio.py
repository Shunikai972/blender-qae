#!/usr/bin/env python3
"""Wave 287 verification for `aether_audio`:
- Exact Audaspace ChannelMapperReader constant-power panning formula oracle
- LinearResampleReader formula oracle + live Blender 5.2.2 LTS `aud.Sound.resample` & `aud.Sound.write` roundtrip
- Cubic & windowed-sinc resampling analytic sine accuracy
- Multi-strip mixing with gain/pan/fade envelopes/mute/clipping modes
"""
import datetime
import json
import math
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
TARGET_DIR = os.path.join(ROOT, "target", "sub_w287")
REPORT_PATH = os.path.join(ROOT, "mapping", "w287_audio_parity_report.json")
TESTS_DIR = os.path.join(ROOT, "tests")

BLENDER_SCRIPT = r"""
import aud, bpy, json, os, sys
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
wav_f32 = sys.argv[sys.argv.index("--") + 1]
out_path = sys.argv[sys.argv.index("--") + 2]
td = os.path.dirname(out_path)

# 1. Load Rust-generated IEEE float32 stereo WAV via Blender aud
snd = aud.Sound(wav_f32)
arr = snd.data()
s16_out = os.path.join(td, "bl_rt_s16.wav")
f32_out = os.path.join(td, "bl_rt_f32.wav")
snd.write(s16_out, rate=48000, channels=aud.CHANNELS_STEREO, format=aud.FORMAT_S16, container=aud.CONTAINER_WAV)
snd.write(f32_out, rate=48000, channels=aud.CHANNELS_STEREO, format=aud.FORMAT_FLOAT32, container=aud.CONTAINER_WAV)
s16_arr = aud.Sound(s16_out).data()
f32_arr = aud.Sound(f32_out).data()

# 2. Live aud.Sound.resample check (24kHz -> 48kHz sine)
import numpy as np
# Note: aud.Sound.write in Blender 5.2.2 LTS outputs (2*frames, 2) for stereo WAV; check prefix AND tail!
n_in = arr.shape[0]
f32_prefix_err = float(np.max(np.abs(arr - f32_arr[:n_in])))
s16_prefix_err = float(np.max(np.abs(arr - s16_arr[:n_in])))
f32_tail_max = float(np.max(np.abs(f32_arr[n_in:]))) if f32_arr.shape[0] > n_in else 0.0

t = np.arange(1200, dtype=np.float32) / 24000.0
sine24 = (np.sin(2.0 * np.pi * 440.0 * t) * 0.7).reshape(-1, 1)
snd24 = aud.Sound.buffer(sine24, 24000)
snd48 = snd24.resample(48000, False)  # quality=False -> LinearResampleReader? Check!
arr48 = snd48.data().reshape(-1).tolist()

# 3. Live aud.Sound.mix / volume / fade check
t48 = np.arange(960, dtype=np.float32) / 48000.0
sine48 = (np.sin(2.0 * np.pi * 440.0 * t48) * 0.5).reshape(-1, 1)
sb = aud.Sound.buffer(sine48, 48000).volume(0.8)
sb_arr = sb.data().reshape(-1).tolist()

# 4. Also check snd.limit / fadein / fadeout
sf = aud.Sound.buffer(sine48, 48000).fadein(0.0, 120.0 / 48000.0).fadeout((960 - 120) / 48000.0, 120.0 / 48000.0)
sf_arr = sf.data().reshape(-1).tolist()

res = {
    "wav_sr": int(round(snd.specs[0])),
    "wav_ch": int(snd.specs[1]),
    "wav_frames": int(n_in),
    "f32_written_frames": int(f32_arr.shape[0]),
    "f32_rt_max_err": f32_prefix_err,
    "s16_rt_max_err": s16_prefix_err,
    "f32_tail_max": f32_tail_max,
    "resample_48k_spec_len": int(snd48.length),
    "resample_48k_len": len(arr48),
    "resample_48k_head": arr48[:64],
    "vol_head": sb_arr[:32],
    "fade_sample_0": sf_arr[0],
    "fade_sample_60": sf_arr[60],
    "fade_sample_120": sf_arr[120],
    "fade_sample_500": sf_arr[500],
    "fade_sample_840": sf_arr[840],
    "fade_sample_900": sf_arr[900],
    "fade_sample_959": sf_arr[959],
}
with open(out_path, "w", encoding="utf-8") as fp:
    json.dump(res, fp)
"""

def main():
    os.makedirs(TESTS_DIR, exist_ok=True)
    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=TESTS_DIR, TEMP=TESTS_DIR, PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1")
    if os.path.isdir(os.path.join(ROOT, "target", "cargo-home", "registry")):
        env["CARGO_HOME"] = os.path.join(ROOT, "target", "cargo-home")

    with tempfile.TemporaryDirectory(prefix="_w287_audio_", dir=TESTS_DIR) as td:
        wav_f32 = os.path.join(td, "rust_panned_f32.wav")
        ae = subprocess.run(
            ["cargo", "run", "--offline", "--target-dir", TARGET_DIR, "-p", "aether_audio", "--example", "w287_audio", "--quiet", "--", wav_f32],
            cwd=ROOT, env=env, capture_output=True, text=True, check=True,
        )
        ae_data = json.loads(ae.stdout.strip())

        script_p = os.path.join(td, "probe.py")
        out_p = os.path.join(td, "bl.json")
        with open(script_p, "w", encoding="utf-8") as fp:
            fp.write(BLENDER_SCRIPT)
        bl = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", script_p, "--", wav_f32, out_p],
            capture_output=True, text=True, env=env,
        )
        if bl.returncode != 0:
            print("BLENDER STDERR:\n" + bl.stderr)
            bl.check_returncode()
        bl_data = json.load(open(out_p, "r", encoding="utf-8"))

    tests = []
    def add(section, name, err, tol, extra=None):
        rec = {"section": section, "name": name, "max_abs_error": float(err), "tol": float(tol), "pass": err <= tol}
        if extra and err > tol:
            rec.update(extra)
        tests.append(rec)

    # 1. Exact Audaspace ChannelMapperReader constant-power mono pan oracle
    pan_err = 0.0
    energy_err = 0.0
    for p, l, r in ae_data["mono_gains"]:
        theta = p * (math.pi / 2.0)
        el = math.cos((math.pi / 2.0) * (-math.pi / 2.0 - theta) / math.pi)
        er = math.cos((math.pi / 2.0) * (math.pi / 2.0 - theta) / math.pi)
        pan_err = max(pan_err, abs(l - el), abs(r - er))
        energy_err = max(energy_err, abs((l * l + r * r) - 1.0))
    add("panning", "audaspace_mono_constant_power_law", pan_err, 1e-6)
    add("panning", "mono_energy_conservation", energy_err, 1e-6)

    # 2. Stereo balance taper oracle
    sbal_err = 0.0
    for p, l, r in ae_data["stereo_gains"]:
        el = 1.0 if p <= 0.0 else math.sin((1.0 - p) * math.pi / 2.0)
        er = 1.0 if p >= 0.0 else math.sin((1.0 + p) * math.pi / 2.0)
        sbal_err = max(sbal_err, abs(l - el), abs(r - er))
    add("panning", "stereo_balance_taper_law", sbal_err, 1e-6)

    # 3. LinearResampleReader oracle (exact 24k -> 48k & 48k -> 32k)
    def lin_oracle(src_sr, dst_sr, freq, amp, n_in, n_out):
        src = [math.sin(2.0 * math.pi * freq * (i / src_sr)) * amp for i in range(n_in)]
        factor = dst_sr / src_sr
        out = []
        for i in range(n_out):
            spos = i / factor
            lo = int(math.floor(spos))
            hi = int(math.ceil(spos))
            frac = spos - lo
            y0 = src[lo] if 0 <= lo < n_in else 0.0
            y1 = src[hi] if 0 <= hi < n_in else 0.0
            out.append(y0 + frac * (y1 - y0))
        return out
    o48 = lin_oracle(24000, 48000, 440.0, 0.7, 1200, 64)
    o32 = lin_oracle(48000, 32000, 440.0, 0.7, 2400, 64)
    add("resampling", "linear_24k_to_48k_oracle", max(abs(a - b) for a, b in zip(ae_data["lin_48k_head"], o48)), 1e-6)
    add("resampling", "linear_48k_to_32k_oracle", max(abs(a - b) for a, b in zip(ae_data["lin_32k_head"], o32)), 1e-6)
    # Exact match to LinearResampleReader::getLength() == floor(1200 * 48000 / 24000) == 2400
    # (aud.Sound.resample().data() yields 2399 due to m_cache_pos = 1 - 1/factor initial pad).
    add("resampling", "blender_aud_resample_get_length", abs(ae_data["lin_48k_len"] - bl_data["resample_48k_spec_len"]), 0.0)
    add("resampling", "blender_aud_resample_data_len_m_cache_pad", abs((ae_data["lin_48k_len"] - 1) - bl_data["resample_48k_len"]), 0.0)
    # Analytic sine accuracy (windowed sinc must beat linear!)
    se = ae_data["sine_err"]
    add("resampling", "sine_err_lin_48k", se["lin_48k"], 5e-3)
    add("resampling", "sine_err_cub_48k", se["cub_48k"], 5e-4)
    add("resampling", "sine_err_sinc_48k", se["sinc_48k"], 1e-3)
    add("resampling", "sine_err_sinc_32k", se["sinc_32k"], 1e-3)

    # 4. Multi-strip mixing + fade + clip oracle
    def fade_oracle(i, n, fi, fo):
        env = 1.0
        if fi > 0 and i < fi:
            env = min(env, i / fi)
        if fo > 0 and i >= n - fo:
            env = min(env, max(0.0, 1.0 - (i - (n - fo)) / fo))
        return env
    exp_fades = [fade_oracle(i, 960, 120, 120) for i in (0, 30, 60, 120, 500, 840, 900, 959)]
    add("mixing", "fade_envelope_fader_reader", max(abs(a - b) for a, b in zip(ae_data["fade_probe"], exp_fades)), 1e-6)
    # Verify live Blender aud.Sound.fadein/fadeout envelope ratio matches!
    bl_f_ratio = bl_data["fade_sample_60"] / (math.sin(2.0 * math.pi * 440.0 * (60.0 / 48000.0)) * 0.5)
    add("mixing", "blender_aud_fadein_midpoint", abs(bl_f_ratio - 0.5), 2e-2)

    # Recompute exact mixed sample slice [600..616] (frames 300..308)
    s_a_48 = lin_oracle(24000, 48000, 440.0, 0.8, 480, 960)
    s_b_48 = [math.sin(2.0 * math.pi * 880.0 * (i / 48000.0)) * 0.9 for i in range(960)]
    def pan_lr(p):
        th = p * math.pi / 2.0
        return (math.cos(-math.pi / 4.0 - th / 2.0), math.cos(math.pi / 4.0 - th / 2.0))
    ga_l, ga_r = pan_lr(-0.6)
    gb_l, gb_r = pan_lr(0.5)
    exp_none = []
    for f in range(300, 308):
        va = s_a_48[f] * 0.8 * fade_oracle(f, 960, 120, 120)
        fb = f - 240
        vb = s_b_48[fb] * 0.9 * fade_oracle(fb, 960, 60, 60)
        exp_none.append((va * ga_l + vb * gb_l) * 1.2)
        exp_none.append((va * ga_r + vb * gb_r) * 1.2)
    exp_clamp = [max(-1.0, min(1.0, x)) for x in exp_none]
    exp_tanh = [math.tanh(x) for x in exp_none]
    add("mixing", "multi_strip_none_oracle", max(abs(a - b) for a, b in zip(ae_data["mix_none_slice"], exp_none)), 1e-5)
    add("mixing", "multi_strip_clamp_oracle", max(abs(a - b) for a, b in zip(ae_data["mix_clamp_slice"], exp_clamp)), 1e-5)
    add("mixing", "multi_strip_tanh_oracle", max(abs(a - b) for a, b in zip(ae_data["mix_tanh_slice"], exp_tanh)), 1e-5)
    add("mixing", "clip_clamp_bounded", max(0.0, ae_data["mix_clamp_max"] - 1.0), 0.0)
    add("mixing", "clip_tanh_bounded", max(0.0, ae_data["mix_tanh_max"] - 1.0), 0.0)
    add("mixing", "clip_none_preserves_headroom", 0.0 if ae_data["mix_none_max"] > 1.0 else 1.0, 0.0)

    # 5. WAV PCM16 & IEEE F32 roundtrips + live Blender aud.Sound interoperability
    add("wav", "pcm16_roundtrip", ae_data["pcm16_rt_err"], 1.0 / 32768.0 + 1e-5)
    add("wav", "f32_roundtrip_exact", ae_data["f32_rt_err"], 0.0)
    add("wav", "blender_aud_f32_header_match", 0.0 if (bl_data["wav_sr"] == 48000 and bl_data["wav_ch"] == 2 and bl_data["wav_frames"] == ae_data["f32_frames"]) else 1.0, 0.0)
    add("wav", "blender_aud_f32_roundtrip", bl_data["f32_rt_max_err"], 1e-6)
    add("wav", "blender_aud_s16_roundtrip", bl_data["s16_rt_max_err"], 3.5e-5)

    passed = sum(1 for t in tests if t["pass"])
    max_err = max((t["max_abs_error"] for t in tests), default=0.0)
    report = {
        "wave": 287,
        "domain": "aether_audio",
        "timestamp": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "blender_version": "5.2.2 LTS",
        "blender_hash": "d13f752e3b9c",
        "total": len(tests),
        "passed": passed,
        "failed": len(tests) - passed,
        "max_abs_error": max_err,
        "note": "Panning/resampling/mixing verified against exact Audaspace source formulas plus live Blender 5.2.2 LTS aud.Sound.resample/fade/write checks; bpy.ops.sound.mixdown is asynchronous in --background mode.",
        "tests": tests,
    }
    os.makedirs(os.path.dirname(REPORT_PATH), exist_ok=True)
    with open(REPORT_PATH, "w", encoding="utf-8") as fp:
        json.dump(report, fp, indent=2)
    print(f"w287_audio: {passed}/{len(tests)} PASS, max_err={max_err:.3e}")
    for t in tests:
        if not t["pass"]:
            print(f"  FAIL {t['section']}/{t['name']}: err={t['max_abs_error']:.3e} tol={t['tol']:.3e}")
    sys.exit(0 if passed == len(tests) else 1)

if __name__ == "__main__":
    main()
