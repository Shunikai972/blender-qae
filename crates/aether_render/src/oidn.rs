//! Explicit optional CPU denoising with the native Intel OIDN helper built by tools/build_oidn.ps1.
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

/// The helper must be a trusted local executable. Alpha is preserved byte for byte.
pub fn denoise_srgb_rgba8(
    helper: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<Vec<u8>, String> {
    let n = u64::from(width) * u64::from(height);
    if n == 0 || n > 16_777_216 || rgba.len() != 4 * n as usize {
        return Err("Invalid OIDN dimensions".into());
    }
    run(helper, width, height, rgba.len(), |pipe| {
        pipe.write_all(rgba)
    })
}

/// Linear nonnegative RGB. Albedo must be in [0,1], normal components in [-1,1].
/// Guides are supplied in image order. Normals require an albedo plane.
pub fn denoise_hdr_rgb(
    helper: &Path,
    width: u32,
    height: u32,
    color: &[[f32; 3]],
    albedo: Option<&[[f32; 3]]>,
    normal: Option<&[[f32; 3]]>,
) -> Result<Vec<[f32; 3]>, String> {
    let n = u64::from(width) * u64::from(height);
    if !(1..=16_777_216).contains(&n) || (normal.is_some() && albedo.is_none()) {
        return Err("Invalid OIDN dimensions or missing albedo".into());
    }
    let planes = [Some(color), albedo, normal];
    for (i, plane) in planes.iter().enumerate() {
        let Some(p) = plane else { continue };
        let lo = if i == 2 { -1. } else { 0. };
        let hi = if i == 0 { f32::MAX } else { 1. };
        if p.len() != n as usize || p.iter().flatten().any(|v| !(lo..=hi).contains(v)) {
            return Err(format!("Invalid OIDN plane {i}"));
        }
    }
    let flags = u32::from(albedo.is_some()) | (u32::from(normal.is_some()) << 1);
    let bytes = run(
        helper,
        width | 0x8000_0000,
        height,
        n as usize * 12,
        |pipe| {
            let mut writer = std::io::BufWriter::with_capacity(65536, pipe);
            writer.write_all(&flags.to_le_bytes())?;
            for plane in planes.into_iter().flatten() {
                for value in plane.iter().flatten() {
                    writer.write_all(&value.to_le_bytes())?;
                }
            }
            writer.flush()
        },
    )?;
    bytes
        .chunks_exact(12)
        .map(|p| {
            let rgb: [f32; 3] = std::array::from_fn(|i| {
                f32::from_le_bytes(p[4 * i..4 * i + 4].try_into().unwrap())
            });
            if rgb.iter().all(|v| v.is_finite()) {
                Ok(rgb)
            } else {
                Err("Non-finite OIDN result".into())
            }
        })
        .collect()
}

fn run(
    helper: &Path,
    width: u32,
    height: u32,
    expected: usize,
    send: impl FnOnce(&mut std::process::ChildStdin) -> std::io::Result<()>,
) -> Result<Vec<u8>, String> {
    let path = helper.canonicalize().map_err(|e| e.to_string())?;
    let mut child = Command::new(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut input = child.stdin.take().ok_or("OIDN stdin unavailable")?;
    let sent = input
        .write_all(&width.to_le_bytes())
        .and_then(|_| input.write_all(&height.to_le_bytes()))
        .and_then(|_| send(&mut input));
    drop(input);
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(format!(
            "OIDN {} {}",
            result.status,
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    sent.map_err(|e| e.to_string())?;
    if result.stdout.len() != expected {
        return Err("Truncated OIDN output".into());
    }
    Ok(result.stdout)
}

#[test]
fn rejects_bad_planes_before_launch() {
    let helper = Path::new("not_present");
    let p = [[0.; 3]];
    for (color, a, n) in [
        (&p, None, Some(&p[..])),
        (&p, Some(&p[..0]), None),
        (&[[f32::NAN; 3]], None, None),
        (&p, Some(&[[1.5; 3]][..]), None),
    ] {
        assert!(denoise_hdr_rgb(helper, 1, 1, color, a, n)
            .unwrap_err()
            .starts_with("Invalid OIDN"));
    }
}
