#![forbid(unsafe_code)]
use aether_io::import_exr_tiled_levels;
use std::fs;

fn main() {
    let dir = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap();
    let files = ["down.exr", "up.exr"].map(|file| fs::read(dir.join(file)).unwrap());
    let mut levels = 0;
    let mut pixels = 0;
    for line in fs::read_to_string(dir.join("levels.txt")).unwrap().lines() {
        let [mode, x, y, w, h]: [u32; 5] = line
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let (rw, rh, data) = import_exr_tiled_levels(&files[mode as usize], x, y).unwrap();
        assert_eq!((rw, rh), (w, h));
        for j in 0..h {
            for i in 0..w {
                assert_eq!(
                    data[(j * w + i) as usize],
                    [x as f32, y as f32, (i + 32 * (h - j - 1)) as f32, 1.]
                );
                pixels += 1;
            }
        }
        levels += 1;
    }
    assert_eq!(levels, 50);
    println!("OpenEXR RIPMAP_LEVELS checked {levels} levels, {pixels} pixels");
}
