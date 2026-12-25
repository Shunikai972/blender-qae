//! Pure-Rust CPU SIMD capability detection modeled on `source/blender/cpucheck/`.
//! Zero `unsafe` code; uses `std::arch::is_x86_feature_detected!` on x86_64.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpuCaps {
    pub arch: String,
    pub sse2: bool,
    pub sse4_1: bool,
    pub avx: bool,
    pub avx2: bool,
    pub fma: bool,
    pub avx512f: bool,
    pub neon: bool,
    pub logical_cores: usize,
}

impl CpuCaps {
    pub fn detect() -> Self {
        let logical_cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        #[cfg(target_arch = "x86_64")]
        {
            Self {
                arch: "x86_64".into(),
                sse2: std::arch::is_x86_feature_detected!("sse2"),
                sse4_1: std::arch::is_x86_feature_detected!("sse4.1"),
                avx: std::arch::is_x86_feature_detected!("avx"),
                avx2: std::arch::is_x86_feature_detected!("avx2"),
                fma: std::arch::is_x86_feature_detected!("fma"),
                avx512f: std::arch::is_x86_feature_detected!("avx512f"),
                neon: false,
                logical_cores,
            }
        }
        #[cfg(target_arch = "aarch64")]
        {
            Self {
                arch: "aarch64".into(),
                sse2: false,
                sse4_1: false,
                avx: false,
                avx2: false,
                fma: false,
                avx512f: false,
                neon: true,
                logical_cores,
            }
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            Self {
                arch: std::env::consts::ARCH.into(),
                sse2: false,
                sse4_1: false,
                avx: false,
                avx2: false,
                fma: false,
                avx512f: false,
                neon: false,
                logical_cores,
            }
        }
    }

    pub fn recommended_simd_width_f32(&self) -> usize {
        if self.avx512f {
            16
        } else if self.avx2 || self.avx {
            8
        } else if self.sse2 || self.neon {
            4
        } else {
            1
        }
    }
}
