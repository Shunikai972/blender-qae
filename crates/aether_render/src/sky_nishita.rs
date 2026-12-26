// SPDX-FileCopyrightText: 2022 Fernando García Liñán
// SPDX-FileCopyrightText: 2011-2025 Blender Authors
//
// SPDX-License-Identifier: MIT AND Apache-2.0
//! Pure-Rust Nishita physical sky model matching Blender 5.2.2 LTS Cycles:
//! - Multiple scattering (`upstream/blender/intern/sky/source/sky_multiple_scattering.cpp`, MIT)
//! - Single scattering (`upstream/blender/intern/sky/source/sky_single_scattering.cpp`, Apache-2.0)
//! - SVM lookup & sun disc (`upstream/blender/intern/cycles/kernel/svm/sky.h:133-183`, Apache-2.0)
//! - Parameter simplification (`upstream/blender/intern/cycles/scene/shader_nodes.cpp:805-975`, Apache-2.0)

use std::f32::consts::{FRAC_2_PI, FRAC_PI_2, PI, TAU};

const M_1_PI_F: f32 = std::f32::consts::FRAC_1_PI;
const M_1_2PI_F: f32 = 1.0 / TAU;
const M_1_4PI_F: f32 = 1.0 / (4.0 * PI);

pub const SKY_LUT_WIDTH: usize = 512;
pub const SKY_LUT_HEIGHT: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NishitaMode {
    MultipleScattering,
    SingleScattering,
}

#[derive(Debug, Clone, Copy)]
pub struct NishitaParams {
    pub mode: NishitaMode,
    pub sun_disc: bool,
    pub sun_size: f32,
    pub sun_intensity: f32,
    pub sun_elevation: f32,
    pub sun_rotation: f32,
    pub altitude: f32,
    pub air_density: f32,
    pub aerosol_density: f32,
    pub ozone_density: f32,
}

impl Default for NishitaParams {
    fn default() -> Self {
        Self {
            mode: NishitaMode::MultipleScattering,
            sun_disc: true,
            sun_size: 0.009_512,
            sun_intensity: 1.0,
            sun_elevation: 15.0 * PI / 180.0,
            sun_rotation: 0.0,
            altitude: 100.0,
            air_density: 1.0,
            aerosol_density: 1.0,
            ozone_density: 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct NishitaSkyState {
    pub mode: NishitaMode,
    pub width: usize,
    pub height: usize,
    pub lut_xyz: Vec<[f32; 3]>,
    pub pixel_bottom: [f32; 3],
    pub pixel_top: [f32; 3],
    pub sun_elevation: f32,
    pub sun_rotation: f32,
    pub angular_diameter: f32,
    pub sun_intensity: f32,
    pub earth_intersection_angle: f32,
}

#[inline]
fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn mul3s(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn len3(a: [f32; 3]) -> f32 {
    dot3(a, a).sqrt()
}

#[inline]
fn add4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

#[inline]
fn sub4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

#[inline]
fn mul4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
}

#[inline]
fn div4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] / b[0], a[1] / b[1], a[2] / b[2], a[3] / b[3]]
}

#[inline]
fn mul4s(a: [f32; 4], s: f32) -> [f32; 4] {
    [a[0] * s, a[1] * s, a[2] * s, a[3] * s]
}

#[inline]
fn exp4_neg(a: [f32; 4]) -> [f32; 4] {
    [(-a[0]).exp(), (-a[1]).exp(), (-a[2]).exp(), (-a[3]).exp()]
}

#[inline]
fn mix4(x: [f32; 4], y: [f32; 4], a: f32) -> [f32; 4] {
    [
        x[0] + a * (y[0] - x[0]),
        x[1] + a * (y[1] - x[1]),
        x[2] + a * (y[2] - x[2]),
        x[3] + a * (y[3] - x[3]),
    ]
}

#[inline]
fn mix3(x: [f32; 3], y: [f32; 3], a: f32) -> [f32; 3] {
    [
        x[0] + a * (y[0] - x[0]),
        x[1] + a * (y[1] - x[1]),
        x[2] + a * (y[2] - x[2]),
    ]
}

#[inline]
fn sky_earth_intersection_angle(altitude_m: f32) -> f32 {
    FRAC_PI_2 - (ms::EARTH_RADIUS / (ms::EARTH_RADIUS + altitude_m / 1000.0)).asin()
}

#[inline]
fn simplify_angles(sun_elevation: f32, sun_rotation: f32) -> (f32, f32) {
    let mut e = sun_elevation % TAU;
    let mut r = sun_rotation;
    if e.abs() >= PI {
        e -= 2.0_f32.copysign(e) * PI;
    }
    if e >= FRAC_PI_2 || e <= -FRAC_PI_2 {
        e = PI.copysign(e) - e;
        r += PI;
    }
    r %= TAU;
    if r < 0.0 {
        r += TAU;
    }
    r = TAU - r;
    (e, r)
}

#[inline]
fn spherical_to_direction(theta: f32, phi: f32) -> [f32; 3] {
    let (st, ct) = theta.sin_cos();
    let (sp, cp) = phi.sin_cos();
    [st * cp, st * sp, ct]
}

#[inline]
fn direction_to_spherical(dir: [f32; 3]) -> (f32, f32) {
    (dir[2].clamp(-1.0, 1.0).acos(), dir[1].atan2(dir[0]))
}

#[inline]
fn precise_angle(a: [f32; 3], b: [f32; 3]) -> f32 {
    2.0 * len3(sub3(a, b)).atan2(len3(add3(a, b)))
}

#[inline]
fn ray_sphere_intersection(pos: [f32; 3], dir: [f32; 3], radius: f32) -> f32 {
    let b = dot3(pos, dir);
    let c = dot3(pos, pos) - radius * radius;
    if c > 0.0 && b > 0.0 {
        return -1.0;
    }
    let d = b * b - c;
    if d < 0.0 {
        return -1.0;
    }
    if d >= b * b {
        -b + d.sqrt()
    } else {
        -b - d.sqrt()
    }
}

#[inline]
fn xyz_to_rgb_clamped(xyz: [f32; 3]) -> [f32; 3] {
    let r = 3.2409699 * xyz[0] - 1.5373832 * xyz[1] - 0.4986108 * xyz[2];
    let g = -0.9692436 * xyz[0] + 1.8759675 * xyz[1] + 0.0415551 * xyz[2];
    let b = 0.0556301 * xyz[0] - 0.2039770 * xyz[1] + 1.0569715 * xyz[2];
    [r.max(0.0), g.max(0.0), b.max(0.0)]
}

/// Multiple-scattering 4-wavelength spectral sky model (`sky_multiple_scattering.cpp`, MIT).
mod ms {
    use super::*;

    const GROUND_ALBEDO: [f32; 4] = [0.3, 0.3, 0.3, 0.3];
    const PHASE_ISOTROPIC: f32 = M_1_4PI_F;
    const RAYLEIGH_PHASE_SCALE: f32 = (3.0 / 16.0) * M_1_PI_F;
    const G: f32 = 0.8;
    const SQR_G: f32 = G * G;
    pub const EARTH_RADIUS: f32 = 6371.0;
    const ATMOSPHERE_THICKNESS: f32 = 100.0;
    const ATMOSPHERE_RADIUS: f32 = EARTH_RADIUS + ATMOSPHERE_THICKNESS;
    const TRANSMITTANCE_STEPS: usize = 64;
    const IN_SCATTERING_STEPS: usize = 64;
    const TRANSMITTANCE_RES_X: usize = 256;
    const TRANSMITTANCE_RES_Y: usize = 64;

    const SUN_SPECTRAL_IRRADIANCE: [f32; 4] = [1.679, 1.828, 1.986, 1.307];
    const MOLECULAR_SCATTERING_BASE: [f32; 4] = [6.605e-3, 1.067e-2, 1.842e-2, 3.156e-2];
    const OZONE_ABSORPTION_CROSS: [f32; 4] = [3.472e-25, 3.914e-25, 1.349e-25, 11.03e-27];
    const OZONE_MEAN_DOBSON: f32 = 334.5;
    const AEROSOL_ABSORPTION_CROSS: [f32; 4] = [2.8722e-24, 4.6168e-24, 7.9706e-24, 1.3578e-23];
    const AEROSOL_SCATTERING_CROSS: [f32; 4] = [1.5908e-22, 1.7711e-22, 2.0942e-22, 2.4033e-22];
    const AEROSOL_BASE_DENSITY: f32 = 1.3681e20;
    const AEROSOL_BACKGROUND_DENSITY: f32 = 2e6;
    const AEROSOL_HEIGHT_SCALE: f32 = 0.73;

    const SPECTRAL_XYZ: [[f32; 3]; 4] = [
        [53.386_917, 22.981_337, 0.0],
        [43.904_846, 71.347_79, 0.102_506_87],
        [1.613_727_8, 18.422_96, 31.742_922],
        [20.762_669, 2.361_421_3, 110.480_1],
    ];

    #[inline]
    fn sun_direction(cos_theta: f32) -> [f32; 3] {
        [-(1.0 - cos_theta * cos_theta).sqrt(), 0.0, cos_theta]
    }

    #[inline]
    fn molecular_phase(cos_theta: f32) -> f32 {
        RAYLEIGH_PHASE_SCALE * (1.0 + cos_theta * cos_theta)
    }

    #[inline]
    fn aerosol_phase(cos_theta: f32) -> f32 {
        let den = 1.0 + SQR_G + 2.0 * G * cos_theta;
        M_1_4PI_F * (1.0 - SQR_G) / (den * den.sqrt())
    }

    #[inline]
    fn spectral_to_xyz(l: [f32; 4]) -> [f32; 3] {
        let mut xyz = [0.0f32; 3];
        for i in 0..4 {
            xyz[0] += SPECTRAL_XYZ[i][0] * l[i];
            xyz[1] += SPECTRAL_XYZ[i][1] * l[i];
            xyz[2] += SPECTRAL_XYZ[i][2] * l[i];
        }
        xyz
    }

    pub struct Solver {
        lut: Vec<[f32; 4]>,
        air: f32,
        aerosol: f32,
        ozone: f32,
    }

    impl Solver {
        pub fn new(air: f32, aerosol: f32, ozone: f32) -> Self {
            Self { lut: Vec::new(), air, aerosol, ozone }
        }

        #[inline]
        fn collision(&self, altitude: f32) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
            let division = AEROSOL_BACKGROUND_DENSITY / AEROSOL_BASE_DENSITY;
            let local_aerosol = AEROSOL_BASE_DENSITY * ((-altitude / AEROSOL_HEIGHT_SCALE).exp() + division) * self.aerosol;
            let aer_abs = mul4s(AEROSOL_ABSORPTION_CROSS, local_aerosol);
            let aer_sct = mul4s(AEROSOL_SCATTERING_CROSS, local_aerosol);
            let log_h = altitude.max(1e-4).ln();
            let o3_density = 3.785_474e20 * (-(log_h - 3.222_61).powi(2) * 5.555_555_3 - log_h).exp();
            let mol_abs = mul4s(OZONE_ABSORPTION_CROSS, OZONE_MEAN_DOBSON * o3_density * self.ozone);
            let mol_sct = mul4s(MOLECULAR_SCATTERING_BASE, (-0.077_719_71 * altitude.powf(1.163_642_4)).exp() * self.air);
            (aer_abs, aer_sct, mol_abs, mol_sct)
        }

        pub fn transmittance(&self, cos_theta: f32, norm_alt: f32) -> [f32; 4] {
            let sun_dir = sun_direction(cos_theta);
            let dist = EARTH_RADIUS + norm_alt * (ATMOSPHERE_RADIUS - EARTH_RADIUS);
            let ro = [0.0, 0.0, dist];
            let t_d = ray_sphere_intersection(ro, sun_dir, ATMOSPHERE_RADIUS);
            let t_step = t_d / TRANSMITTANCE_STEPS as f32;
            let mut acc = [0.0f32; 4];
            for step in 0..TRANSMITTANCE_STEPS {
                let t = (step as f32 + 0.5) * t_step;
                let xt = add3(ro, mul3s(sun_dir, t));
                let alt = (len3(xt) - EARTH_RADIUS).max(0.0);
                let (aa, asct, ma, msct) = self.collision(alt);
                let ext = add4(add4(aa, asct), add4(ma, msct));
                acc = add4(acc, mul4s(ext, t_step));
            }
            exp4_neg(acc)
        }

        pub fn precompute_lut(&mut self) {
            self.lut = vec![[0.0; 4]; TRANSMITTANCE_RES_X * TRANSMITTANCE_RES_Y];
            for y in 0..TRANSMITTANCE_RES_Y {
                let v = y as f32 / (TRANSMITTANCE_RES_Y - 1) as f32;
                for x in 0..TRANSMITTANCE_RES_X {
                    let u = x as f32 / (TRANSMITTANCE_RES_X - 1) as f32;
                    self.lut[y * TRANSMITTANCE_RES_X + x] = self.transmittance(u * 2.0 - 1.0, v);
                }
            }
        }

        #[inline]
        fn lookup_transmittance(&self, cos_theta: f32, norm_alt: f32) -> [f32; 4] {
            let u = (cos_theta * 0.5 + 0.5).clamp(0.0, 1.0);
            let v = norm_alt.clamp(0.0, 1.0);
            let x = (TRANSMITTANCE_RES_X - 1) as f32 * u;
            let y = (TRANSMITTANCE_RES_Y - 1) as f32 * v;
            let x1 = x as usize;
            let y1 = y as usize;
            let x2 = (x1 + 1).min(TRANSMITTANCE_RES_X - 1);
            let y2 = (y1 + 1).min(TRANSMITTANCE_RES_Y - 1);
            let fx = x - x1 as f32;
            let fy = y - y1 as f32;
            let bot = mix4(self.lut[y1 * TRANSMITTANCE_RES_X + x1], self.lut[y1 * TRANSMITTANCE_RES_X + x2], fx);
            let top = mix4(self.lut[y2 * TRANSMITTANCE_RES_X + x1], self.lut[y2 * TRANSMITTANCE_RES_X + x2], fx);
            mix4(bot, top, fy)
        }

        #[inline]
        fn lookup_transmittance_ground(&self, cos_theta: f32) -> [f32; 4] {
            let u = (cos_theta * 0.5 + 0.5).clamp(0.0, 1.0);
            let x = (TRANSMITTANCE_RES_X - 1) as f32 * u;
            let x1 = x as usize;
            let x2 = (x1 + 1).min(TRANSMITTANCE_RES_X - 1);
            mix4(self.lut[x1], self.lut[x2], x - x1 as f32)
        }

        #[inline]
        fn lookup_transmittance_zenith(&self, norm_alt: f32) -> [f32; 4] {
            let v = norm_alt.clamp(0.0, 1.0);
            let y = (TRANSMITTANCE_RES_Y - 1) as f32 * v;
            let y1 = y as usize;
            let y2 = (y1 + 1).min(TRANSMITTANCE_RES_Y - 1);
            let x = TRANSMITTANCE_RES_X - 1;
            mix4(self.lut[y1 * TRANSMITTANCE_RES_X + x], self.lut[y2 * TRANSMITTANCE_RES_X + x], y - y1 as f32)
        }

        #[inline]
        fn lookup_ms(&self, cos_theta: f32, norm_alt: f32, d: f32) -> [f32; 4] {
            let omega = TAU * (1.0 - (1.0 - (EARTH_RADIUS / d).powi(2)).max(0.0).sqrt());
            let t_ground = self.lookup_transmittance_ground(cos_theta);
            let t_g2s = div4(self.lookup_transmittance_zenith(0.0), self.lookup_transmittance_zenith(norm_alt));
            let l_ground = mul4s(mul4(mul4s(GROUND_ALBEDO, M_1_PI_F), mul4(t_ground, t_g2s)), PHASE_ISOTROPIC * omega * cos_theta);
            let ms_f = 0.02 / (1.0 + 5.0 * (-17.92 * cos_theta).exp());
            let l_ms = mul4s([0.217, 0.347, 0.594, 1.0], ms_f);
            add4(l_ms, l_ground)
        }

        fn inscattering(&self, sun_dir: [f32; 3], ro: [f32; 3], rd: [f32; 3], t_d: f32) -> [f32; 4] {
            let cos_theta = dot3([-rd[0], -rd[1], -rd[2]], sun_dir);
            let mol_p = molecular_phase(cos_theta);
            let aer_p = aerosol_phase(cos_theta);
            let dt = t_d / IN_SCATTERING_STEPS as f32;
            let mut l_in = [0.0f32; 4];
            let mut tr = [1.0f32; 4];
            for i in 0..IN_SCATTERING_STEPS {
                let t = (i as f32 + 0.5) * dt;
                let xt = add3(ro, mul3s(rd, t));
                let dist = len3(xt);
                let zenith = mul3s(xt, 1.0 / dist);
                let alt = (dist - EARTH_RADIUS).max(0.0);
                let norm_alt = alt / ATMOSPHERE_THICKNESS;
                let sample_cos = dot3(zenith, sun_dir);
                let (aa, asct, ma, msct) = self.collision(alt);
                let ext = add4(add4(aa, asct), add4(ma, msct));
                let tr_sun = self.lookup_transmittance(sample_cos, norm_alt);
                let ms_val = self.lookup_ms(sample_cos, norm_alt, dist);
                let s = mul4(
                    SUN_SPECTRAL_IRRADIANCE,
                    add4(
                        mul4(msct, add4(mul4s(tr_sun, mol_p), ms_val)),
                        mul4(asct, add4(mul4s(tr_sun, aer_p), ms_val)),
                    ),
                );
                let step_tr = exp4_neg(mul4s(ext, dt));
                let cut_ext = [ext[0].max(1e-7), ext[1].max(1e-7), ext[2].max(1e-7), ext[3].max(1e-7)];
                let s_int = div4(sub4(s, mul4(s, step_tr)), cut_ext);
                l_in = add4(l_in, mul4(tr, s_int));
                tr = mul4(tr, step_tr);
            }
            l_in
        }
    }

    pub fn precompute_texture(p: &NishitaParams, w: usize, h: usize) -> Vec<[f32; 3]> {
        let mut solver = Solver::new(p.air_density, p.aerosol_density, p.ozone_density);
        solver.precompute_lut();
        let alt = p.altitude.clamp(1.0, 99_999.0) / 1000.0;
        let half_w = w / 2;
        let sun_dir = sun_direction((FRAC_PI_2 - p.sun_elevation).cos());
        let ro = [0.0, 0.0, EARTH_RADIUS + alt];
        let mut out = vec![[0.0f32; 3]; w * h];
        for y in 0..h {
            let v = (y as f32 + 0.5) / h as f32;
            let l = v * 2.0 - 1.0;
            let elev = (l * l).copysign(l) * FRAC_PI_2;
            let (se, ce) = elev.sin_cos();
            for x in 0..half_w {
                let u = (x as f32 + 0.5) / w as f32;
                let az = TAU * u;
                let (sa, ca) = az.sin_cos();
                let rd = [ce * ca, ce * sa, se];
                let atmos_d = ray_sphere_intersection(ro, rd, ATMOSPHERE_RADIUS);
                let ground_d = ray_sphere_intersection(ro, rd, EARTH_RADIUS);
                let t_d = if ground_d < 0.0 { atmos_d } else { ground_d };
                let sky = spectral_to_xyz(solver.inscattering(sun_dir, ro, rd, t_d));
                out[y * w + x] = sky;
                out[y * w + (w - x - 1)] = sky;
            }
        }
        out
    }

    pub fn precompute_sun(p: &NishitaParams, angular_diameter: f32) -> ([f32; 3], [f32; 3]) {
        let solver = Solver::new(p.air_density, p.aerosol_density, p.ozone_density);
        let alt = p.altitude.clamp(1.0, 99_999.0) / 1000.0;
        let half_ang = angular_diameter * 0.5;
        let solid_angle = TAU * (1.0 - half_ang.cos());
        let norm_alt = alt / ATMOSPHERE_THICKNESS;
        let eval_sun = |elev: f32| {
            let tr = solver.transmittance((FRAC_PI_2 - elev).cos(), norm_alt);
            spectral_to_xyz(mul4s(mul4(SUN_SPECTRAL_IRRADIANCE, tr), 1.0 / solid_angle))
        };
        (eval_sun(p.sun_elevation - half_ang), eval_sun(p.sun_elevation + half_ang))
    }
}

/// Single-scattering 21-wavelength spectral sky model (`sky_single_scattering.cpp`, Apache-2.0).
mod ss {
    use super::*;

    const RAYLEIGH_SCALE: f32 = 8e3;
    const MIE_SCALE: f32 = 1.2e3;
    const MIE_COEFF: f32 = 2e-5;
    const MIE_G: f32 = 0.76;
    const SQR_G: f32 = MIE_G * MIE_G;
    const EARTH_RADIUS: f32 = 6360e3;
    const ATMOSPHERE_RADIUS: f32 = 6420e3;
    const STEPS: usize = 32;
    const NUM_WL: usize = 21;
    const STEP_LAMBDA: f32 = 20.0;

    const IRRADIANCE: [f32; NUM_WL] = [
        1.4575683, 1.5659630, 1.6514845, 1.7149624, 1.7579799, 1.7825640, 1.7909511,
        1.7854155, 1.7681556, 1.7412207, 1.7064713, 1.6655609, 1.6199344, 1.5708360,
        1.5193233, 1.4662849, 1.4124585, 1.3584496, 1.3047491, 1.2517496, 1.1997600,
    ];
    const RAYLEIGH_COEFF: [f32; NUM_WL] = [
        5.4248201e-5, 4.4185499e-5, 3.6351519e-5, 3.0179290e-5, 2.5263202e-5, 2.1308593e-5,
        1.8098380e-5, 1.5470571e-5, 1.3302850e-5, 1.1501848e-5, 9.9955743e-6, 8.7279997e-6,
        7.6551370e-6, 6.7421720e-6, 5.9613413e-6, 5.2903460e-6, 4.7111569e-6, 4.2091048e-6,
        3.7721838e-6, 3.3905126e-6, 3.0559153e-6,
    ];
    const OZONE_COEFF: [f32; NUM_WL] = [
        3.2512685e-9, 5.8539537e-9, 1.9771912e-8, 7.3095688e-8, 2.0084562e-7, 4.0383958e-7,
        6.3551336e-7, 9.6707041e-7, 1.5479740e-6, 2.0903865e-6, 2.4612806e-6, 2.7355130e-6,
        2.1512586e-6, 1.5905184e-6, 1.1235620e-6, 7.3527551e-7, 4.6450130e-7, 3.3096080e-7,
        2.2512612e-7, 1.4879129e-7, 1.6828623e-7,
    ];
    const CMF_XYZ: [[f32; 3]; NUM_WL] = [
        [0.001368000, 0.000039000, 0.006450001], [0.014310000, 0.000396000, 0.067850010],
        [0.134380000, 0.004000000, 0.645600000], [0.348280000, 0.023000000, 1.747060000],
        [0.290800000, 0.060000000, 1.669200000], [0.095640000, 0.139020000, 0.812950100],
        [0.004900000, 0.323000000, 0.272000000], [0.063270000, 0.710000000, 0.078249990],
        [0.290400000, 0.954000000, 0.020300000], [0.594500000, 0.995000000, 0.003900000],
        [0.916300000, 0.870000000, 0.001650001], [1.062200000, 0.631000000, 0.000800000],
        [0.854449900, 0.381000000, 0.000190000], [0.447900000, 0.175000000, 0.000020000],
        [0.164900000, 0.061000000, 0.000000000], [0.046770000, 0.017000000, 0.000000000],
        [0.011359160, 0.004102000, 0.000000000], [0.002899327, 0.001047000, 0.000000000],
        [0.0006900786, 0.000249200, 0.000000000], [0.0001661505, 0.000060000, 0.000000000],
        [0.00004150994, 0.000014990, 0.000000000],
    ];
    const QUAD_NODES: [f32; 8] = [
        0.0068111853, 0.03614807, 0.090043465, 0.170668,
        0.2818362, 0.43034065, 0.62962717, 0.91452527,
    ];
    const QUAD_WEIGHTS: [f32; 8] = [
        0.017508936, 0.041354774, 0.06678839, 0.09507699,
        0.12834164, 0.17074302, 0.23272334, 0.35624905,
    ];

    #[inline]
    fn geo_to_dir(lat: f32, lon: f32) -> [f32; 3] {
        let (sl, cl) = lat.sin_cos();
        let (so, co) = lon.sin_cos();
        [cl * co, cl * so, sl]
    }

    #[inline]
    fn spec_to_xyz(spec: &[f32; NUM_WL]) -> [f32; 3] {
        let mut xyz = [0.0f32; 3];
        for i in 0..NUM_WL {
            xyz[0] += CMF_XYZ[i][0] * spec[i];
            xyz[1] += CMF_XYZ[i][1] * spec[i];
            xyz[2] += CMF_XYZ[i][2] * spec[i];
        }
        mul3s(xyz, STEP_LAMBDA)
    }

    #[inline]
    fn density_ozone(h: f32) -> f32 {
        (1.0 - ((h - 25_000.0).abs() / 15_000.0)).max(0.0)
    }

    #[inline]
    fn phase_rayleigh(mu: f32) -> f32 {
        (0.1875 * M_1_PI_F) * (1.0 + mu * mu)
    }

    #[inline]
    fn phase_mie(mu: f32) -> f32 {
        (3.0 * (1.0 - SQR_G) * (1.0 + mu * mu))
            / (8.0 * PI * (2.0 + SQR_G) * (1.0 + SQR_G - 2.0 * MIE_G * mu).powf(1.5))
    }

    #[inline]
    fn surface_intersection(pos: [f32; 3], dir: [f32; 3]) -> bool {
        if dir[2] >= 0.0 {
            return false;
        }
        let b = -2.0 * dot3(dir, [-pos[0], -pos[1], -pos[2]]);
        let c = dot3(pos, pos) - EARTH_RADIUS * EARTH_RADIUS;
        b * b - 4.0 * c >= 0.0
    }

    #[inline]
    fn atmosphere_intersection(pos: [f32; 3], dir: [f32; 3]) -> [f32; 3] {
        let b = -2.0 * dot3(dir, [-pos[0], -pos[1], -pos[2]]);
        let c = dot3(pos, pos) - ATMOSPHERE_RADIUS * ATMOSPHERE_RADIUS;
        let t = (-b + (b * b - 4.0 * c).sqrt()) * 0.5;
        add3(pos, mul3s(dir, t))
    }

    fn ray_optical_depth(ro: [f32; 3], rd: [f32; 3]) -> [f32; 3] {
        let ray_end = atmosphere_intersection(ro, rd);
        let ray_len = len3(sub3(ray_end, ro));
        let seg = mul3s(rd, ray_len);
        let mut od = [0.0f32; 3];
        for i in 0..8 {
            let pt = add3(ro, mul3s(seg, QUAD_NODES[i]));
            let h = len3(pt) - EARTH_RADIUS;
            let w = QUAD_WEIGHTS[i];
            od[0] += (-h / RAYLEIGH_SCALE).exp() * w;
            od[1] += (-h / MIE_SCALE).exp() * w;
            od[2] += density_ozone(h) * w;
        }
        mul3s(od, ray_len)
    }

    fn single_scattering(
        rd: [f32; 3],
        sun_dir: [f32; 3],
        ro: [f32; 3],
        air: f32,
        aerosol: f32,
        ozone: f32,
    ) -> [f32; NUM_WL] {
        let ray_end = atmosphere_intersection(ro, rd);
        let seg_len = len3(sub3(ray_end, ro)) / STEPS as f32;
        let seg = mul3s(rd, seg_len);
        let mut od = [0.0f32; 3];
        let mut spec = [0.0f32; NUM_WL];
        let mu = dot3(rd, sun_dir);
        let ph_r = phase_rayleigh(mu);
        let ph_m = phase_mie(mu);
        let mut pt = add3(ro, mul3s(seg, 0.5));
        for _ in 0..STEPS {
            let h = len3(pt) - EARTH_RADIUS;
            let d0 = air * (-h / RAYLEIGH_SCALE).exp();
            let d1 = aerosol * (-h / MIE_SCALE).exp();
            let d2 = ozone * density_ozone(h);
            od[0] += seg_len * d0;
            od[1] += seg_len * d1;
            od[2] += seg_len * d2;
            if !surface_intersection(pt, sun_dir) {
                let lod = ray_optical_depth(pt, sun_dir);
                let tot0 = od[0] + air * lod[0];
                let tot1 = od[1] + aerosol * lod[1];
                let tot2 = od[2] + ozone * lod[2];
                for wl in 0..NUM_WL {
                    let ext = tot0 * RAYLEIGH_COEFF[wl] + tot1 * 1.11 * MIE_COEFF + tot2 * OZONE_COEFF[wl];
                    let att = (-ext).exp();
                    let scat = ph_r * d0 * RAYLEIGH_COEFF[wl] + ph_m * d1 * MIE_COEFF;
                    spec[wl] += att * scat * IRRADIANCE[wl] * seg_len;
                }
            }
            pt = add3(pt, seg);
        }
        spec
    }

    pub fn precompute_texture(p: &NishitaParams, w: usize, h: usize) -> Vec<[f32; 3]> {
        let alt = p.altitude.clamp(1.0, 59_999.0);
        let half_w = w / 2;
        let half_h = h / 2;
        let cam_pos = [0.0, 0.0, EARTH_RADIUS + alt];
        let sun_dir = geo_to_dir(p.sun_elevation, 0.0);
        let lon_step = TAU / w as f32;
        let mut out = vec![[0.0f32; 3]; w * h];
        for y in half_h..h {
            let t = y as f32 / half_h as f32 - 1.0;
            let lat = FRAC_PI_2 * t * t;
            for x in 0..half_w {
                let lon = lon_step * x as f32 - PI;
                let rd = geo_to_dir(lat, lon);
                let xyz = spec_to_xyz(&single_scattering(
                    rd, sun_dir, cam_pos, p.air_density, p.aerosol_density, p.ozone_density,
                ));
                out[y * w + x] = xyz;
                out[y * w + (w - x - 1)] = xyz;
            }
        }
        for y in 0..half_h {
            let t = y as f32 / half_h as f32 - 1.0;
            let lat = FRAC_PI_2 * t * t;
            let dz = geo_to_dir(lat, 0.0)[2];
            let fade = if dz < 0.4 {
                let f = 1.0 - dz * 2.5;
                f * f * f
            } else {
                0.0
            };
            for x in 0..w {
                out[y * w + x] = mul3s(out[half_h * w + x], fade);
            }
        }
        out
    }

    fn sun_radiation(cam_dir: [f32; 3], alt: f32, air: f32, aerosol: f32, solid_angle: f32) -> [f32; NUM_WL] {
        let od = ray_optical_depth([0.0, 0.0, EARTH_RADIUS + alt], cam_dir);
        let mut spec = [0.0f32; NUM_WL];
        for i in 0..NUM_WL {
            let tr = RAYLEIGH_COEFF[i] * od[0] * air + 1.11 * MIE_COEFF * od[1] * aerosol;
            spec[i] = IRRADIANCE[i] * (-tr).exp() / solid_angle;
        }
        spec
    }

    pub fn precompute_sun(p: &NishitaParams, angular_diameter: f32) -> ([f32; 3], [f32; 3]) {
        let alt = p.altitude.clamp(1.0, 59_999.0);
        let half_ang = angular_diameter * 0.5;
        let solid_angle = TAU * (1.0 - half_ang.cos());
        let eb = (p.sun_elevation - half_ang).max(0.0);
        let et = (p.sun_elevation + half_ang).max(0.0);
        if et > 0.0 {
            let pb = spec_to_xyz(&sun_radiation(geo_to_dir(eb, 0.0), alt, p.air_density, p.aerosol_density, solid_angle));
            let pt = spec_to_xyz(&sun_radiation(geo_to_dir(et, 0.0), alt, p.air_density, p.aerosol_density, solid_angle));
            (pb, pt)
        } else {
            ([0.0; 3], [0.0; 3])
        }
    }
}

impl NishitaSkyState {
    /// Precomputes the `512x256` sky LUT and sun-disc endpoints matching Cycles `SkyTextureNode`.
    pub fn new(params: NishitaParams) -> Self {
        let (sun_elevation, sun_rotation) = simplify_angles(params.sun_elevation, params.sun_rotation);
        let p = NishitaParams { sun_elevation, sun_rotation, ..params };
        let sun_size = p.sun_size.max(0.0005);
        let (pixel_bottom, pixel_top, lut_xyz) = match p.mode {
            NishitaMode::MultipleScattering => {
                let (pb, pt) = ms::precompute_sun(&p, sun_size);
                let lut = ms::precompute_texture(&p, SKY_LUT_WIDTH, SKY_LUT_HEIGHT);
                (pb, pt, lut)
            }
            NishitaMode::SingleScattering => {
                let (pb, pt) = ss::precompute_sun(&p, sun_size);
                let lut = ss::precompute_texture(&p, SKY_LUT_WIDTH, SKY_LUT_HEIGHT);
                (pb, pt, lut)
            }
        };
        Self {
            mode: p.mode,
            width: SKY_LUT_WIDTH,
            height: SKY_LUT_HEIGHT,
            lut_xyz,
            pixel_bottom,
            pixel_top,
            sun_elevation,
            sun_rotation,
            angular_diameter: if p.sun_disc { sun_size } else { -1.0 },
            sun_intensity: p.sun_intensity,
            earth_intersection_angle: -sky_earth_intersection_angle(p.altitude),
        }
    }

    #[inline]
    fn sample_lut_linear_extend(&self, u: f32, v: f32) -> [f32; 3] {
        let fx = (u * self.width as f32 - 0.5).clamp(0.0, (self.width - 1) as f32);
        let fy = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let c00 = self.lut_xyz[y0 * self.width + x0];
        let c10 = self.lut_xyz[y0 * self.width + x1];
        let c01 = self.lut_xyz[y1 * self.width + x0];
        let c11 = self.lut_xyz[y1 * self.width + x1];
        mix3(mix3(c00, c10, tx), mix3(c01, c11, tx), ty)
    }

    /// Unit vector pointing toward the sun center (`svm/sky.h:141`).
    pub fn sun_direction(&self) -> [f32; 3] {
        spherical_to_direction(self.sun_elevation - FRAC_PI_2, self.sun_rotation - FRAC_PI_2)
    }

    /// Evaluates only the sky dome LUT (excluding the solar disc) in linear Rec.709 D65.
    pub fn eval_rgb_no_disc(&self, dir: [f32; 3]) -> [f32; 3] {
        let (theta, phi) = direction_to_spherical(dir);
        let dir_elevation = FRAC_PI_2 - theta;
        let x = ((-phi - FRAC_PI_2 + self.sun_rotation) * M_1_2PI_F).rem_euclid(1.0);
        let y = (dir_elevation.abs() * FRAC_2_PI).sqrt().copysign(dir_elevation) * 0.5 + 0.5;
        xyz_to_rgb_clamped(self.sample_lut_linear_extend(x, y))
    }

    /// Bakes an equirectangular HDR sky dome excluding the solar disc (for sun-guided splitting).
    pub fn bake_equirect_no_disc(&self, width: u32, height: u32) -> Vec<[f32; 3]> {
        let mut out = Vec::with_capacity((width * height) as usize);
        for py in 0..height {
            let v = (py as f32 + 0.5) / height as f32;
            let theta = (1.0 - v) * PI;
            let (st, ct) = theta.sin_cos();
            for px in 0..width {
                let u = (px as f32 + 0.5) / width as f32;
                let phi = (0.5 - u) * TAU;
                let (sp, cp) = phi.sin_cos();
                out.push(self.eval_rgb_no_disc([st * cp, st * sp, ct]));
            }
        }
        out
    }

    /// Integrates the solar disc's limb-darkened radiance over solid angle in linear Rec.709 D65
    /// so callers can guide the sun as a low-variance analytic directional light while keeping
    /// the smooth sky dome in `bake_equirect_no_disc`.
    pub fn sun_disc_irradiance_rgb(&self) -> [f32; 3] {
        if self.angular_diameter <= 0.0 || self.sun_intensity <= 0.0 {
            return [0.0; 3];
        }
        let r_max = self.angular_diameter * 0.5;
        // Midpoint quadrature over polar radius r in [0, r_max] and azimuth phi in [0, pi]
        // (symmetric in cos(phi)). Exact earth horizon mask matches `eval_rgb`.
        let nr = 16usize;
        let np = 16usize;
        let dr = r_max / nr as f32;
        let dp = PI / np as f32;
        let mut xyz = [0.0f32; 3];
        for ir in 0..nr {
            let r = (ir as f32 + 0.5) * dr;
            let ratio = r / r_max;
            let limb = 1.0 - 0.6 * (1.0 - (1.0 - ratio * ratio).max(0.0).sqrt());
            let w_r = 2.0 * r.sin() * dr * dp; // factor 2 mirrors [0, pi] -> [0, 2pi]
            for ip in 0..np {
                let alpha = (ip as f32 + 0.5) * dp;
                let dir_elev = self.sun_elevation + r * alpha.cos();
                if dir_elev <= self.earth_intersection_angle {
                    continue;
                }
                let y = ((dir_elev - self.sun_elevation) / self.angular_diameter) + 0.5;
                let s = mul3s(mix3(self.pixel_bottom, self.pixel_top, y), self.sun_intensity * limb * w_r);
                xyz = add3(xyz, s);
            }
        }
        xyz_to_rgb_clamped(xyz)
    }

    /// Evaluates Cycles `sky_radiance_nishita` (`svm/sky.h:139-183`) in linear Rec.709 D65.
    /// Does not normalize `dir`, matching Cycles `direction_to_spherical`.
    pub fn eval_rgb(&self, dir: [f32; 3]) -> [f32; 3] {
        let (theta, phi) = direction_to_spherical(dir);
        let sun_dir = spherical_to_direction(self.sun_elevation - FRAC_PI_2, self.sun_rotation - FRAC_PI_2);
        let sun_dir_angle = precise_angle(dir, sun_dir);
        let half_angular = self.angular_diameter * 0.5;
        let dir_elevation = FRAC_PI_2 - theta;
        let mut xyz = [0.0f32; 3];
        if self.angular_diameter >= 0.0
            && sun_dir_angle < half_angular
            && dir_elevation > self.earth_intersection_angle
        {
            let y = ((dir_elevation - self.sun_elevation) / self.angular_diameter) + 0.5;
            let ratio = sun_dir_angle / half_angular;
            let limb = 1.0 - 0.6 * (1.0 - (1.0 - ratio * ratio).max(0.0).sqrt());
            xyz = mul3s(mix3(self.pixel_bottom, self.pixel_top, y), self.sun_intensity * limb);
        }
        let x = ((-phi - FRAC_PI_2 + self.sun_rotation) * M_1_2PI_F).rem_euclid(1.0);
        let y = (dir_elevation.abs() * FRAC_2_PI).sqrt().copysign(dir_elevation) * 0.5 + 0.5;
        xyz = add3(xyz, self.sample_lut_linear_extend(x, y));
        xyz_to_rgb_clamped(xyz)
    }

    /// Bakes an equirectangular HDR environment map ready for `GpuEnvMap` + CDF MIS.
    pub fn bake_equirect(&self, width: u32, height: u32) -> Vec<[f32; 3]> {
        let mut out = Vec::with_capacity((width * height) as usize);
        for py in 0..height {
            let v = (py as f32 + 0.5) / height as f32;
            let theta = (1.0 - v) * PI;
            let (st, ct) = theta.sin_cos();
            for px in 0..width {
                let u = (px as f32 + 0.5) / width as f32;
                let phi = (0.5 - u) * TAU;
                let (sp, cp) = phi.sin_cos();
                out.push(self.eval_rgb([st * cp, st * sp, ct]));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nishita_ms_and_ss_finite_and_sun_disc_brighter() {
        let elev = 20.0_f32.to_radians();
        let rot = 30.0_f32.to_radians();
        let p_ms = NishitaParams { sun_elevation: elev, sun_rotation: rot, ..Default::default() };
        let s_ms = NishitaSkyState::new(p_ms);
        let sun_dir = spherical_to_direction(s_ms.sun_elevation - FRAC_PI_2, s_ms.sun_rotation - FRAC_PI_2);
        let zenith = s_ms.eval_rgb([0.0, 0.0, 1.0]);
        let sun_on = s_ms.eval_rgb(sun_dir);
        assert!(zenith.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(sun_on[0] > zenith[0] * 100.0);

        let p_nodisc = NishitaParams { sun_disc: false, ..p_ms };
        let s_nodisc = NishitaSkyState::new(p_nodisc);
        assert!(s_nodisc.eval_rgb(sun_dir)[0] < sun_on[0] * 0.01);

        let s_ss = NishitaSkyState::new(NishitaParams { mode: NishitaMode::SingleScattering, ..p_ms });
        assert!(s_ss.eval_rgb([0.0, 0.0, 1.0]).iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(s_ss.bake_equirect(8, 4).len() == 32);
        // Sun-disc splitting energy conservation: analytic disc irradiance matches solid angle × avg disc.
        let irr = s_ms.sun_disc_irradiance_rgb();
        let solid_ang = TAU * (1.0 - (s_ms.angular_diameter * 0.5).cos());
        // Average of limb darkening 1 - 0.6*(1 - sqrt(1-u^2)) over disk is 1 - 0.6*(1 - 2/3) = 0.8.
        let est = sun_on[0] * solid_ang * 0.8;
        assert!(irr[0] > 0.0 && ((irr[0] - est) / est).abs() < 0.05);
        assert!(s_ms.eval_rgb_no_disc(sun_dir)[0] < sun_on[0] * 0.01);
    }
}
