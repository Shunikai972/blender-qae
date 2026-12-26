// SPDX-FileCopyrightText: 2012-2013 Lukas Hosek and Alexander Wilkie. All rights reserved.
// SPDX-License-Identifier: BSD-3-Clause
//! Pure-Rust Hosek-Wilkie analytic spectral sky-dome model matching Blender 5.2.2 LTS Cycles
//! (`upstream/blender/intern/sky/source/sky_hosek.cpp` and `kernel/svm/sky.h:83-131`).

#[path = "sky_hosek_data.rs"]
mod data;

use std::f64::consts::{FRAC_PI_2, TAU};

#[derive(Debug, Clone, Copy)]
pub struct HosekSkyState {
    pub configs: [[f32; 9]; 3],
    pub radiances: [f32; 3],
    pub sun_theta: f32,
    pub sun_phi: f32,
}

fn cook_config(dataset: &[f64], turbidity: f64, albedo: f64, solar_elevation: f64) -> [f32; 9] {
    let t_clamped = turbidity.clamp(1.0, 10.0);
    let int_turb = t_clamped as usize;
    let rem = t_clamped - int_turb as f64;
    let se = (solar_elevation.max(0.0) / FRAC_PI_2).powf(1.0 / 3.0);
    let om = 1.0 - se;
    let b = [
        om.powi(5),
        5.0 * om.powi(4) * se,
        10.0 * om.powi(3) * se.powi(2),
        10.0 * om.powi(2) * se.powi(3),
        5.0 * om * se.powi(4),
        se.powi(5),
    ];
    let eval_slice = |ofs: usize, i: usize| -> f64 {
        b.iter().enumerate().map(|(k, &bk)| bk * dataset[ofs + i + k * 9]).sum()
    };
    let mut cfg = [0.0f64; 9];
    let lo0 = 9 * 6 * (int_turb - 1);
    let lo1 = 9 * 6 * 10 + lo0;
    for (i, c) in cfg.iter_mut().enumerate() {
        *c = (1.0 - albedo) * (1.0 - rem) * eval_slice(lo0, i)
            + albedo * (1.0 - rem) * eval_slice(lo1, i);
    }
    if int_turb < 10 {
        let hi0 = 9 * 6 * int_turb;
        let hi1 = 9 * 6 * 10 + hi0;
        for (i, c) in cfg.iter_mut().enumerate() {
            *c += (1.0 - albedo) * rem * eval_slice(hi0, i) + albedo * rem * eval_slice(hi1, i);
        }
    }
    cfg.map(|v| v as f32)
}

fn cook_radiance(dataset: &[f64], turbidity: f64, albedo: f64, solar_elevation: f64) -> f32 {
    let t_clamped = turbidity.clamp(1.0, 10.0);
    let int_turb = t_clamped as usize;
    let rem = t_clamped - int_turb as f64;
    let se = (solar_elevation.max(0.0) / FRAC_PI_2).powf(1.0 / 3.0);
    let om = 1.0 - se;
    let b = [
        om.powi(5),
        5.0 * om.powi(4) * se,
        10.0 * om.powi(3) * se.powi(2),
        10.0 * om.powi(2) * se.powi(3),
        5.0 * om * se.powi(4),
        se.powi(5),
    ];
    let eval_slice = |ofs: usize| -> f64 {
        b.iter().enumerate().map(|(k, &bk)| bk * dataset[ofs + k]).sum()
    };
    let lo0 = 6 * (int_turb - 1);
    let lo1 = 6 * 10 + lo0;
    let mut res = (1.0 - albedo) * (1.0 - rem) * eval_slice(lo0)
        + albedo * (1.0 - rem) * eval_slice(lo1);
    if int_turb < 10 {
        let hi0 = 6 * int_turb;
        let hi1 = 6 * 10 + hi0;
        res += (1.0 - albedo) * rem * eval_slice(hi0) + albedo * rem * eval_slice(hi1);
    }
    res as f32
}

fn radiance_internal(c: &[f32; 9], theta: f32, gamma: f32) -> f32 {
    let ct = theta.cos();
    let cg = gamma.cos();
    let exp_m = (c[4] * gamma).exp();
    let ray_m = cg * cg;
    let mie_m = (1.0 + ray_m) / (1.0 + c[8] * c[8] - 2.0 * c[8] * cg).max(1e-6).powf(1.5);
    let zenith = ct.max(0.0).sqrt();
    (1.0 + c[0] * (c[1] / (ct + 0.01)).exp())
        * (c[2] + c[3] * exp_m + c[5] * ray_m + c[6] * mie_m + c[7] * zenith)
}

impl HosekSkyState {
    pub fn from_sun_dir(sun_dir: [f32; 3], turbidity: f32, ground_albedo: f32) -> Self {
        let l = (sun_dir[0] * sun_dir[0] + sun_dir[1] * sun_dir[1] + sun_dir[2] * sun_dir[2]).sqrt().max(1e-8);
        let sd = [sun_dir[0] / l, sun_dir[1] / l, sun_dir[2] / l];
        let sun_theta = sd[2].clamp(-1.0, 1.0).acos().clamp(0.0, FRAC_PI_2 as f32);
        let sun_phi = sd[0].atan2(sd[1]);
        let elev = (FRAC_PI_2 as f32 - sun_theta) as f64;
        let turb = turbidity.clamp(1.0, 10.0) as f64;
        let alb = ground_albedo.clamp(0.0, 1.0) as f64;
        Self {
            configs: [
                cook_config(&data::DATASETXYZ1, turb, alb, elev),
                cook_config(&data::DATASETXYZ2, turb, alb, elev),
                cook_config(&data::DATASETXYZ3, turb, alb, elev),
            ],
            radiances: [
                cook_radiance(&data::DATASETXYZRAD1, turb, alb, elev),
                cook_radiance(&data::DATASETXYZRAD2, turb, alb, elev),
                cook_radiance(&data::DATASETXYZRAD3, turb, alb, elev),
            ],
            sun_theta,
            sun_phi,
        }
    }

    /// Evaluates Cycles `sky_radiance_hosek` (`svm/sky.h:102-131`) in linear Rec.709 D65.
    /// Does not normalize `dir`, matching Cycles `direction_to_spherical`.
    pub fn eval_rgb(&self, dir: [f32; 3]) -> [f32; 3] {
        let theta_raw = dir[2].clamp(-1.0, 1.0).acos();
        let phi = -dir[1].atan2(dir[0]) + FRAC_PI_2 as f32;
        let cospsi = (theta_raw.sin() * self.sun_theta.sin() * (self.sun_phi - phi).cos()
            + theta_raw.cos() * self.sun_theta.cos())
            .clamp(-1.0, 1.0);
        let gamma = cospsi.acos();
        let theta = theta_raw.min(FRAC_PI_2 as f32 - 0.001);
        let x = radiance_internal(&self.configs[0], theta, gamma) * self.radiances[0];
        let y = radiance_internal(&self.configs[1], theta, gamma) * self.radiances[1];
        let z = radiance_internal(&self.configs[2], theta, gamma) * self.radiances[2];
        let scale = (TAU / 683.0) as f32;
        [
            ((3.2409699 * x - 1.5373832 * y - 0.4986108 * z).max(0.0)) * scale,
            ((-0.9692436 * x + 1.8759675 * y + 0.0415551 * z).max(0.0)) * scale,
            ((0.0556301 * x - 0.2039770 * y + 1.0569715 * z).max(0.0)) * scale,
        ]
    }

    /// Bakes an equirectangular HDR environment map ready for `GpuEnvMap` + CDF MIS.
    pub fn bake_equirect(&self, width: u32, height: u32) -> Vec<[f32; 3]> {
        let mut out = Vec::with_capacity((width * height) as usize);
        for py in 0..height {
            let v = (py as f32 + 0.5) / height as f32;
            let theta = (1.0 - v) * std::f32::consts::PI;
            let (st, ct) = theta.sin_cos();
            for px in 0..width {
                let u = (px as f32 + 0.5) / width as f32;
                let phi = (0.5 - u) * std::f32::consts::TAU;
                let (sp, cp) = phi.sin_cos();
                out.push(self.eval_rgb([st * cp, st * sp, ct]));
            }
        }
        out
    }
}
