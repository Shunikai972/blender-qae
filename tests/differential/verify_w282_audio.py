#!/usr/bin/env python3
"""Wave 282 differential parity & analytic verification for `aether_audio` vs Blender 5.2.2 LTS."""
import datetime
import json
import math
import os
import shutil
import struct
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
TARGET_DIR = os.path.join(ROOT, "target", "sub_io_dna")
RUST_BIN = os.path.join(TARGET_DIR, "debug", "examples", "w282_audio.exe")
REPORT_PATH = os.path.join(ROOT, "mapping", "w282_audio_parity_report.json")
TESTS_DIR = os.path.join(ROOT, "tests")

def write_wav(path, enc, bits, ch, sr, raw, extensible=False):
    align = ch * bits // 8
    if extensible:
        guid = struct.pack("<H", enc) + bytes([0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71])
        fmt = struct.pack("<HHIIHH", 0xFFFE, ch, sr, sr * align, align, bits) + struct.pack("<HHI", 22, bits, 0) + guid
    else:
        fmt = struct.pack("<HHIIHH", enc, ch, sr, sr * align, align, bits)
    pad = b"\x00" if (len(raw) & 1) else b""
    body = b"WAVEfmt " + struct.pack("<I", len(fmt)) + fmt + b"data" + struct.pack("<I", len(raw)) + raw + pad
    open(path, "wb").write(b"RIFF" + struct.pack("<I", len(body)) + body)

BLENDER_SCRIPT = r"""
import bpy, aud, json, os, sys
td = sys.argv[sys.argv.index("--") + 1]
out_path = sys.argv[sys.argv.index("--") + 2]
wav_paths = sys.argv[sys.argv.index("--") + 3:]

res = {"blender_version": bpy.app.version_string, "decoded": {}}
for p in wav_paths:
    s = aud.Sound(p)
    arr = s.data()
    flat = arr.reshape(-1).tolist()
    name = os.path.basename(p)
    rms = (sum(x * x for x in flat) / len(flat)) ** 0.5 if flat else 0.0
    max_abs = max((abs(x) for x in flat), default=0.0)
    res["decoded"][name] = {
        "sr": int(round(s.specs[0])),
        "ch": int(s.specs[1]),
        "frames": int(arr.shape[0]),
        "count": len(flat),
        "rms": rms,
        "max_abs": max_abs,
        "head": flat[:16],
        "samples": flat if len(flat) <= 64 else None,
    }

# Synchronous Blender aud.Sound.write export tests (S16 + F32 with LIST/fact chunks)
rust_sine = os.path.join(td, "rust_sine.wav")
out_s16 = os.path.join(td, "blender_aud_s16.wav")
out_f32 = os.path.join(td, "blender_aud_f32.wav")
snd = aud.Sound(rust_sine)
snd.write(out_s16, rate=48000, channels=aud.CHANNELS_MONO, format=aud.FORMAT_S16, container=aud.CONTAINER_WAV)
snd.write(out_f32, rate=48000, channels=aud.CHANNELS_MONO, format=aud.FORMAT_FLOAT32, container=aud.CONTAINER_WAV)
for p in (out_s16, out_f32):
    arr = aud.Sound(p).data().reshape(-1).tolist()
    res["decoded"][os.path.basename(p)] = {
        "sr": 48000, "ch": 1, "frames": len(arr), "count": len(arr),
        "rms": (sum(x * x for x in arr) / len(arr)) ** 0.5,
        "max_abs": max(abs(x) for x in arr),
        "head": arr[:16],
        "samples": None,
    }

# Check bpy.ops.sound.mixdown async behavior probe (informational)
sc = bpy.context.scene
se = sc.sequence_editor_create()
se.strips.new_sound("Snd", filepath=rust_sine, channel=1, frame_start=1)
sc.render.fps = 24; sc.frame_start = 1; sc.frame_end = 2
mix_p = os.path.join(td, "mix_probe.wav")
mr = bpy.ops.sound.mixdown(filepath=mix_p, container='WAV', codec='PCM', format='S16', mixrate=48000, channels='MONO')
res["mixdown_probe"] = {"status": list(mr), "exists_immediately": os.path.exists(mix_p)}

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    td = os.path.join(TESTS_DIR, "_tmp_w282_audio_run")
    os.makedirs(td, exist_ok=True)
    tmp_py = os.path.join(TESTS_DIR, "_tmp_w282_audio_blender.py")
    tmp_json = os.path.join(TESTS_DIR, "_tmp_w282_audio_blender.json")
    env = os.environ.copy()
    env.update({"TMP": TESTS_DIR, "TEMP": TESTS_DIR, "PYTHONUTF8": "1", "PYTHONDONTWRITEBYTECODE": "1"})
    try:
        rust_sine_wav = os.path.join(td, "rust_sine.wav")
        rust_enc = json.loads(subprocess.run([RUST_BIN, "encode_sine", rust_sine_wav], capture_output=True, text=True, check=True, env=env).stdout.strip())

        fixtures = [
            ("pcm8_mono.wav", 1, 8, 1, 48000, bytes([0, 64, 128, 192, 255]), False),
            ("pcm8_stereo_odd.wav", 1, 8, 2, 44100, bytes([(i * 15) & 0xFF for i in range(34)]), False),
            ("pcm16_bounds.wav", 1, 16, 1, 48000, struct.pack("<5h", -32768, -16384, 0, 16384, 32767), False),
            ("pcm24_bounds.wav", 1, 24, 1, 48000, b"".join(struct.pack("<i", v)[:3] for v in [-8388608, -4194304, 0, 4194304, 8388607]), False),
            ("pcm32_bounds.wav", 1, 32, 1, 48000, struct.pack("<5i", -2147483648, -1073741824, 0, 1073741824, 2147483647), False),
            ("f32_bounds.wav", 3, 32, 1, 48000, struct.pack("<5f", -1.0, -0.5, 0.0, 0.5, 1.0), False),
            ("ext_pcm16_stereo.wav", 1, 16, 2, 48000, struct.pack("<6h", -32767, 16384, 0, -16384, 32767, -8192), True),
            ("ext_f32_stereo.wav", 3, 32, 2, 48000, struct.pack("<6f", -1.0, 0.25, 0.0, -0.5, 0.75, 1.0), True),
        ]
        wav_paths = [rust_sine_wav]
        for fname, enc, bits, ch, sr, raw, ext in fixtures:
            p = os.path.join(td, fname)
            write_wav(p, enc, bits, ch, sr, raw, extensible=ext)
            wav_paths.append(p)

        with open(tmp_py, "w", encoding="utf-8") as fp:
            fp.write(BLENDER_SCRIPT)
        subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", tmp_py, "--", td, tmp_json, *wav_paths],
            check=True, capture_output=True, text=True, env=env,
        )
        bl = json.load(open(tmp_json, "r", encoding="utf-8"))

        # Decode all fixtures + Blender aud.Sound.write exports in Rust
        all_decode = wav_paths + [os.path.join(td, "blender_aud_s16.wav"), os.path.join(td, "blender_aud_f32.wav")]
        rust_dec_raw = json.loads(subprocess.run([RUST_BIN, "decode", *all_decode], capture_output=True, text=True, check=True, env=env).stdout.strip())
        rust_dec = {os.path.basename(it["path"]): it for it in rust_dec_raw["items"]}
    finally:
        for p in (tmp_py, tmp_json):
            if os.path.exists(p):
                os.remove(p)
        shutil.rmtree(td, ignore_errors=True)

    cases = []
    # Note: pcm16 uses symmetric 32768.0 in aether_audio vs FFmpeg/aud 32767.0 (diff = 1/32767 = 3.0518e-5)
    for name, tol in [
        ("pcm8_mono.wav", 1e-7),
        ("pcm8_stereo_odd.wav", 1e-7),
        ("pcm16_bounds.wav", 3.1e-5),
        ("pcm24_bounds.wav", 1e-7),
        ("pcm32_bounds.wav", 1e-7),
        ("f32_bounds.wav", 0.0),
        ("ext_pcm16_stereo.wav", 3.1e-5),
        ("ext_f32_stereo.wav", 0.0),
        ("rust_sine.wav", 3.1e-5),
        ("blender_aud_s16.wav", 3.1e-5),
        ("blender_aud_f32.wav", 1e-6),
    ]:
        r = rust_dec[name]
        b = bl["decoded"][name]
        assert r["ok"], f"Rust failed decoding {name}: {r}"
        meta_ok = (r["sr"] == b["sr"] and r["ch"] == b["ch"] and r["frames"] == b["frames"] and r["count"] == b["count"])
        if b["samples"] is not None and isinstance(r["samples"], list):
            err = max(abs(x - y) for x, y in zip(r["samples"], b["samples"]))
        else:
            err = max(
                abs(r["rms"] - b["rms"]),
                abs(r["max_abs"] - b["max_abs"]),
                max(abs(x - y) for x, y in zip(r["head"], b["head"])),
            )
        cases.append({
            "id": f"wav.differential.{name}",
            "type": "differential",
            "max_abs_error": err,
            "tolerance": tol,
            "passed": meta_ok and err <= tol,
        })

    # Analytic PCM/DSP invariants
    dur_err = abs(rust_enc["dur_s"] - 0.1)
    cases.append({"id": "analytic.sine_duration_seconds", "type": "analytic", "max_abs_error": dur_err, "tolerance": 1e-12, "passed": dur_err <= 1e-12})
    # Exact round-trip error bound: 1/32768 + 0.5/32768 ~= 4.6e-5
    cases.append({"id": "analytic.wav_pcm16_roundtrip_bound", "type": "analytic", "max_abs_error": rust_enc["max_rt_err"], "tolerance": 1.0 / 32768.0 + 1e-5, "passed": rust_enc["max_rt_err"] <= 1.0 / 32768.0 + 1e-5})
    # Mono RMS on 440 Hz @ 0.5 amplitude (frame 1: 2000 samples, frame 2: 2000 samples, frame 3: 800 samples, frame 4: silent)
    exp_rms_440 = 0.5 / math.sqrt(2.0)
    mono_rms = rust_enc["rms"]
    mono_err = max(abs(mono_rms[0][1] - exp_rms_440), abs(mono_rms[1][1] - exp_rms_440), abs(mono_rms[3][1] - 0.0))
    cases.append({"id": "analytic.lipsync_rms_mono_and_tail", "type": "analytic", "max_abs_error": mono_err, "tolerance": 2e-3, "passed": mono_err <= 2e-3})
    # Stereo exact-period 480 Hz @ 0.6 amplitude (20 cycles/frame exact!)
    exp_rms_480 = 0.6 / math.sqrt(2.0)
    st_rms = rust_enc["stereo_rms"]
    st_err = max(abs(st_rms[0][1] - exp_rms_480), abs(st_rms[1][1] - exp_rms_480), abs(st_rms[2][1] - exp_rms_480))
    cases.append({"id": "analytic.lipsync_rms_stereo_exact_period", "type": "analytic", "max_abs_error": st_err, "tolerance": 1e-5, "passed": st_err <= 1e-5})
    # Guards
    g = rust_enc["guards"]
    g_ok = all(g.values())
    cases.append({"id": "guard.wav_reject_malformed_inputs", "type": "guard", "max_abs_error": 0.0 if g_ok else 1.0, "tolerance": 0.0, "passed": g_ok})

    passed = sum(1 for c in cases if c["passed"])
    failed = len(cases) - passed
    report = {
        "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "blender_version": bl["blender_version"],
        "blender_hash": "d13f752e3b9c",
        "mixdown_probe": bl["mixdown_probe"],
        "passed": passed,
        "failed": failed,
        "max_abs_error": max(c["max_abs_error"] for c in cases),
        "cases": cases,
        "bugs_fixed": [],
        "remaining_gaps": [
            "aether_audio does not implement resampling, panning, or multi-strip mixing/volume envelopes",
            "pcm_w2::decode_wav normalizes PCM16 by 32768.0 (strictly inside [-1.0, 1.0]) whereas Blender aud/FFmpeg divides by 32767.0 (max diff 3.052e-5 at full scale)",
            "bpy.ops.sound.mixdown runs asynchronously in --background mode (returns FINISHED before output file flush), so synchronous aud.Sound.write was used for Blender WAV export verification",
            "Non-PCM/compressed audio codecs (MP3/AAC/FLAC/OGG/OPUS) and >1.0 float32 headroom are not supported",
        ],
    }
    with open(REPORT_PATH, "w", encoding="utf-8") as fp:
        json.dump(report, fp, indent=2)
    print(f"W282 AUDIO: {passed}/{len(cases)} PASS, max_abs_error={report['max_abs_error']:.3e}")
    for c in cases:
        if not c["passed"]:
            print(f"  FAIL {c['id']}: err={c['max_abs_error']:.3e} tol={c['tolerance']:.3e}")
    sys.exit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
