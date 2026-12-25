#![forbid(unsafe_code)]
//! Pure-Rust analytical multi-pass CPU raytracer & path tracer (Cycles/Workbench concepts):
//! - Perspective & orthographic `Camera` with exact Blender focal-length FOV
//! - Physically-based `Light` (`POINT`, `SUN`) with Cook-Torrance GGX shading & shadow rays
//! - Analytical passes: `RGB`, `Depth`, `WorldPosition`, `Normals`, `ObjectId`,
//!   `MaterialId`, `Albedo`, `Roughness`, `Metallic`, `AmbientOcclusion`, `Silhouette`, `Curvature`
//! - Pixel-to-object picking linking every pixel back to exact persistent `ObjectId` & face index
//! - Lossless PPM P6 image export (zero external image-library bloat).

#[cfg(feature = "vulkan")]
pub mod gpu;
pub mod displacement;
pub mod oidn;
pub mod workbench;
pub use workbench::draw_workbench_wireframe;

use aether_core::ObjectId;
use aether_geometry::{Bvh, Mesh};
use aether_materials::{tonemap_agx, PrincipledBsdf, ProceduralMaterial, ShaderNodeTree};
use aether_math::{Ray, Vec3};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Camera {
    pub position: [f64; 3],
    pub target: [f64; 3],
    pub up: [f64; 3],
    /// Focal length in millimeters (Blender default 50mm on 36mm sensor).
    pub focal_length_mm: f64,
    pub sensor_width_mm: f64,
    pub orthographic: bool,
    pub ortho_scale: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            position: [5.0, -5.0, 4.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            focal_length_mm: 50.0,
            sensor_width_mm: 36.0,
            orthographic: false,
            ortho_scale: 6.0,
        }
    }
}

impl Camera {
    pub fn generate_ray(&self, px: u32, py: u32, width: u32, height: u32) -> Ray {
        let pos = Vec3::from_array(self.position);
        let fwd = (Vec3::from_array(self.target) - pos).try_normalize().unwrap_or(Vec3::Y);
        let right = fwd.cross(Vec3::from_array(self.up)).try_normalize().unwrap_or(Vec3::X);
        let up = right.cross(fwd).normalize();

        let aspect = (width as f64) / (height.max(1) as f64);
        let u = ((px as f64 + 0.5) / width as f64) * 2.0 - 1.0;
        let v = 1.0 - ((py as f64 + 0.5) / height as f64) * 2.0;

        if self.orthographic {
            let half_w = self.ortho_scale * 0.5;
            let half_h = half_w / aspect;
            Ray { origin: pos + right * (u * half_w) + up * (v * half_h), direction: fwd }
        } else {
            let half_fov_x = (self.sensor_width_mm * 0.5) / self.focal_length_mm.max(1.0);
            let half_fov_y = half_fov_x / aspect;
            let dir = (fwd + right * (u * half_fov_x) + up * (v * half_fov_y)).normalize();
            Ray { origin: pos, direction: dir }
        }
    }

    pub fn project_world_point(&self, world_p: [f64; 3], width: u32, height: u32) -> Option<[f64; 2]> {
        let pos = Vec3::from_array(self.position);
        let fwd = (Vec3::from_array(self.target) - pos).try_normalize().unwrap_or(Vec3::Y);
        let right = fwd.cross(Vec3::from_array(self.up)).try_normalize().unwrap_or(Vec3::X);
        let up = right.cross(fwd).normalize();
        let rel = Vec3::from_array(world_p) - pos;
        let z = rel.dot(fwd);
        if z <= 1e-6 {
            return None;
        }
        let aspect = (width as f64) / (height.max(1) as f64);
        let (ndc_x, ndc_y) = if self.orthographic {
            let hw = self.ortho_scale * 0.5;
            (rel.dot(right) / hw, rel.dot(up) / (hw / aspect))
        } else {
            let hx = (self.sensor_width_mm * 0.5) / self.focal_length_mm.max(1.0);
            (rel.dot(right) / (z * hx), rel.dot(up) / (z * (hx / aspect)))
        };
        Some([(ndc_x + 1.0) * 0.5 * width as f64, (1.0 - ndc_y) * 0.5 * height as f64])
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LightKind {
    Point,
    Sun { direction: [f64; 3] },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Light {
    pub name: String,
    pub position: [f64; 3],
    pub color: [f32; 3],
    pub energy: f32,
    pub kind: LightKind,
}

pub struct RenderObject {
    pub id: ObjectId,
    pub name: String,
    pub mesh: Mesh,
    pub bvh: Bvh,
    pub material_id: u32,
    pub material: PrincipledBsdf,
    pub procedural_shader: Option<ProceduralMaterial>,
    pub shader_tree: Option<ShaderNodeTree>,
    pub curvatures: Vec<f64>,
}

impl RenderObject {
    pub fn new(id: ObjectId, name: impl Into<String>, mesh: Mesh, material_id: u32, material: PrincipledBsdf) -> Self {
        let bvh = Bvh::from_mesh(&mesh);
        let curvatures = mesh.vertex_curvatures();
        Self { id, name: name.into(), mesh, bvh, material_id, material, procedural_shader: None, shader_tree: None, curvatures }
    }

    pub fn with_shader(mut self, shader: ProceduralMaterial) -> Self {
        self.procedural_shader = Some(shader);
        self
    }

    pub fn with_shader_tree(mut self, tree: ShaderNodeTree) -> Self {
        self.shader_tree = Some(tree);
        self
    }

    #[inline]
    pub fn evaluate_bsdf_at(&self, world_pos: Vec3) -> PrincipledBsdf {
        if let Some(tree) = &self.shader_tree {
            return tree.evaluate_at(world_pos);
        }
        match &self.procedural_shader {
            Some(pm) => pm.evaluate_at(world_pos),
            None => self.material.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PixelPick {
    pub object_id: ObjectId,
    pub object_name: String,
    pub face_index: u32,
    pub distance_m: f64,
    pub world_point: [f64; 3],
    pub normal: [f64; 3],
}

pub struct RenderBuffer {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<[f32; 3]>,
    pub depth: Vec<f32>,
    pub world_pos: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub object_ids: Vec<Option<ObjectId>>,
    pub face_indices: Vec<Option<u32>>,
    pub material_ids: Vec<Option<u32>>,
    pub albedo: Vec<[f32; 3]>,
    pub roughness: Vec<f32>,
    pub metallic: Vec<f32>,
    pub ao: Vec<f32>,
    pub curvature: Vec<f32>,
}

impl RenderBuffer {
    pub fn to_ppm_p6(&self, exposure: f32) -> Vec<u8> {
        let mut out = format!("P6\n{} {}\n255\n", self.width, self.height).into_bytes();
        out.reserve((self.width * self.height * 3) as usize);
        for &px in &self.rgb {
            let tm = tonemap_agx(px, exposure);
            out.push((tm[0] * 255.0).round() as u8);
            out.push((tm[1] * 255.0).round() as u8);
            out.push((tm[2] * 255.0).round() as u8);
        }
        out
    }

    pub fn visible_fraction(&self, target_id: ObjectId) -> f64 {
        let hits = self.object_ids.iter().filter(|&&o| o == Some(target_id)).count();
        (hits as f64) / ((self.width as usize * self.height as usize).max(1) as f64)
    }

    pub fn silhouette_overlap_pixels(&self, a: ObjectId, b: ObjectId) -> bool {
        self.object_ids.iter().any(|&o| o == Some(a)) && self.object_ids.iter().any(|&o| o == Some(b))
    }
}

/// Deterministic Monte Carlo multi-bounce diffuse path tracer (Cycles-inspired CPU reference).
/// Uses SplitMix64 seeded RNG per pixel so renders are bit-exact reproducible.
pub fn render_pathtrace(
    objects: &[RenderObject],
    lights: &[Light],
    camera: &Camera,
    width: u32,
    height: u32,
    samples_per_pixel: u32,
    max_bounces: u32,
    seed: u64,
) -> Vec<[f32; 3]> {
    let spp = samples_per_pixel.max(1);
    let mut img = vec![[0.0_f32; 3]; (width * height) as usize];

    let next_u = |state: &mut u64| -> f64 {
        *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 11) as f64) / ((1u64 << 53) as f64)
    };

    for y in 0..height {
        for x in 0..width {
            let mut rng = seed ^ ((y as u64) << 32) ^ (x as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
            let mut acc = [0.0_f64; 3];
            for _ in 0..spp {
                let mut ray = camera.generate_ray(x, y, width, height);
                let mut throughput = [1.0_f64; 3];
                let mut radiance = [0.0_f64; 3];
                for _bounce in 0..=max_bounces {
                    let mut best: Option<(f64, &RenderObject, aether_geometry::RaycastHit)> = None;
                    for obj in objects {
                        if let Some(hit) = obj.bvh.raycast(ray) {
                            if hit.distance > 1e-4 && best.as_ref().map_or(true, |(d, _, _)| hit.distance < *d) {
                                best = Some((hit.distance, obj, hit));
                            }
                        }
                    }
                    let Some((_, obj, hit)) = best else {
                        let t = (ray.direction.z * 0.5 + 0.5).clamp(0.0, 1.0);
                        let sky = [0.25 + 0.35 * t, 0.35 + 0.45 * t, 0.55 + 0.4 * t];
                        for c in 0..3 { radiance[c] += throughput[c] * sky[c]; }
                        break;
                    };
                    let p = Vec3::from_array(hit.point);
                    let mut n = Vec3::from_array(hit.normal);
                    if n.dot(ray.direction) > 0.0 { n = -n; }
                    let mat = obj.evaluate_bsdf_at(p);
                    for c in 0..3 {
                        radiance[c] += throughput[c] * (mat.emission_color[c] * mat.emission_strength) as f64;
                    }
                    // Direct lighting NEE
                    for l in lights {
                        let (ld, dist, att) = match l.kind {
                            LightKind::Sun { direction } => (-Vec3::from_array(direction).normalize(), 1e6, l.energy as f64),
                            LightKind::Point => {
                                let v = Vec3::from_array(l.position) - p;
                                let d = v.length().max(1e-4);
                                (v / d, d, l.energy as f64 / (4.0 * PI * d * d))
                            }
                        };
                        let ndl = n.dot(ld);
                        if ndl <= 0.0 { continue; }
                        let occluded = objects.iter().any(|o| o.bvh.raycast(Ray { origin: p + n * 1e-4, direction: ld }).map_or(false, |h| h.distance > 1e-4 && h.distance < dist - 1e-3));
                        if !occluded {
                            for c in 0..3 {
                                radiance[c] += throughput[c] * (mat.base_color[c] as f64 / PI) * (l.color[c] as f64) * att * ndl;
                            }
                        }
                    }
                    // Cosine-weighted hemisphere bounce
                    let r1 = next_u(&mut rng);
                    let r2 = next_u(&mut rng);
                    let phi = std::f64::consts::TAU * r1;
                    let sin_t = r2.sqrt();
                    let cos_t = (1.0 - r2).max(0.0).sqrt();
                    let up_ref = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
                    let t_vec = n.cross(up_ref).normalize();
                    let b_vec = n.cross(t_vec).normalize();
                    let new_dir = (t_vec * (sin_t * phi.cos()) + b_vec * (sin_t * phi.sin()) + n * cos_t).normalize();
                    for c in 0..3 { throughput[c] *= mat.base_color[c] as f64; }
                    ray = Ray { origin: p + n * 1e-4, direction: new_dir };
                }
                for c in 0..3 { acc[c] += radiance[c]; }
            }
            let inv = 1.0 / spp as f64;
            img[(y * width + x) as usize] = [(acc[0] * inv) as f32, (acc[1] * inv) as f32, (acc[2] * inv) as f32];
        }
    }
    img
}

pub fn pick_pixel(
    objects: &[RenderObject],
    camera: &Camera,
    px: u32,
    py: u32,
    width: u32,
    height: u32,
) -> Option<PixelPick> {
    let ray = camera.generate_ray(px, py, width, height);
    let mut best: Option<(f64, &RenderObject, aether_geometry::RaycastHit)> = None;
    for obj in objects {
        if let Some(hit) = obj.bvh.raycast(ray) {
            if best.as_ref().map_or(true, |(d, _, _)| hit.distance < *d) {
                best = Some((hit.distance, obj, hit));
            }
        }
    }
    best.map(|(d, obj, hit)| PixelPick {
        object_id: obj.id,
        object_name: obj.name.clone(),
        face_index: hit.face_index,
        distance_m: d,
        world_point: hit.point,
        normal: hit.normal,
    })
}

pub fn render_multipass(
    objects: &[RenderObject],
    lights: &[Light],
    camera: &Camera,
    width: u32,
    height: u32,
    ao_samples: u32,
) -> RenderBuffer {
    let total = (width * height) as usize;
    let mut rgb = vec![[0.02_f32, 0.025, 0.035]; total];
    let mut depth = vec![f32::INFINITY; total];
    let mut world_pos = vec![[0.0; 3]; total];
    let mut normals = vec![[0.0; 3]; total];
    let mut object_ids = vec![None; total];
    let mut face_indices = vec![None; total];
    let mut material_ids = vec![None; total];
    let mut albedo = vec![[0.0; 3]; total];
    let mut roughness = vec![0.0; total];
    let mut metallic = vec![0.0; total];
    let mut ao = vec![1.0; total];
    let mut curvature = vec![0.0; total];

    let any_hit = |ray: Ray, max_d: f64| -> bool {
        for o in objects {
            if let Some(h) = o.bvh.raycast(ray) {
                if h.distance > 1e-4 && h.distance < max_d {
                    return true;
                }
            }
        }
        false
    };

    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) as usize;
            let ray = camera.generate_ray(x, y, width, height);
            let mut best: Option<(f64, &RenderObject, aether_geometry::RaycastHit)> = None;
            for obj in objects {
                if let Some(hit) = obj.bvh.raycast(ray) {
                    if best.as_ref().map_or(true, |(d, _, _)| hit.distance < *d) {
                        best = Some((hit.distance, obj, hit));
                    }
                }
            }
            let Some((dist, obj, hit)) = best else {
                // Simple gradient sky dome
                let t = (ray.direction.z * 0.5 + 0.5).clamp(0.0, 1.0) as f32;
                rgb[idx] = [0.05 + 0.1 * t, 0.07 + 0.14 * t, 0.12 + 0.22 * t];
                continue;
            };

            let p = Vec3::from_array(hit.point);
            let mut n = Vec3::from_array(hit.normal);
            if n.dot(ray.direction) > 0.0 {
                n = -n;
            }
            let v_dir = -ray.direction;
            let mat = obj.evaluate_bsdf_at(p);

            depth[idx] = dist as f32;
            world_pos[idx] = [p.x as f32, p.y as f32, p.z as f32];
            normals[idx] = [n.x as f32, n.y as f32, n.z as f32];
            object_ids[idx] = Some(obj.id);
            face_indices[idx] = Some(hit.face_index);
            material_ids[idx] = Some(obj.material_id);
            albedo[idx] = mat.base_color;
            roughness[idx] = mat.roughness;
            metallic[idx] = mat.metallic;

            // Face average curvature
            if let Some(f) = obj.mesh.faces.get(hit.face_index as usize) {
                if !f.vertices.is_empty() {
                    let c_sum: f64 = f.vertices.iter().filter_map(|&vi| obj.curvatures.get(vi as usize)).sum();
                    curvature[idx] = (c_sum / f.vertices.len() as f64) as f32;
                }
            }

            // AO hemisphere sampling (deterministic Hammersley-like Fibonacci directions)
            if ao_samples > 0 {
                let t_up = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
                let tangent = n.cross(t_up).normalize();
                let bitangent = n.cross(tangent).normalize();
                let mut occ = 0u32;
                for s in 0..ao_samples {
                    let fi = (s as f64 + 0.5) / (ao_samples as f64);
                    let phi = (s as f64) * 2.399963229728653;
                    let r = fi.sqrt();
                    let z = (1.0 - fi).max(0.0).sqrt();
                    let dir = (tangent * (r * phi.cos()) + bitangent * (r * phi.sin()) + n * z).normalize();
                    if any_hit(Ray { origin: p + n * 1e-4, direction: dir }, 1.5) {
                        occ += 1;
                    }
                }
                ao[idx] = 1.0 - (occ as f32 / ao_samples as f32);
            }

            // Cook-Torrance GGX direct PBR lighting
            let mut color = [
                mat.base_color[0] * 0.08 * ao[idx] + mat.emission_color[0] * mat.emission_strength,
                mat.base_color[1] * 0.08 * ao[idx] + mat.emission_color[1] * mat.emission_strength,
                mat.base_color[2] * 0.08 * ao[idx] + mat.emission_color[2] * mat.emission_strength,
            ];
            let r = mat.roughness.clamp(0.04, 1.0) as f64;
            let alpha2 = (r * r) * (r * r);
            let f0 = [
                0.04 * (1.0 - mat.metallic as f64) + mat.base_color[0] as f64 * mat.metallic as f64,
                0.04 * (1.0 - mat.metallic as f64) + mat.base_color[1] as f64 * mat.metallic as f64,
                0.04 * (1.0 - mat.metallic as f64) + mat.base_color[2] as f64 * mat.metallic as f64,
            ];

            for l in lights {
                let (l_dir, l_dist, atten) = match l.kind {
                    LightKind::Sun { direction } => (-Vec3::from_array(direction).normalize(), 1e6, l.energy as f64),
                    LightKind::Point => {
                        let to_l = Vec3::from_array(l.position) - p;
                        let ld = to_l.length().max(1e-4);
                        (to_l / ld, ld, (l.energy as f64) / (4.0 * PI * ld * ld))
                    }
                };
                let ndotl = n.dot(l_dir);
                if ndotl <= 0.0 {
                    continue;
                }
                if any_hit(Ray { origin: p + n * 1e-4, direction: l_dir }, l_dist - 1e-3) {
                    continue;
                }
                let h = (v_dir + l_dir).normalize();
                let ndoth = n.dot(h).max(0.0);
                let ndotv = n.dot(v_dir).max(1e-4);
                let vdoth = v_dir.dot(h).max(0.0);

                // GGX NDF
                let denom_d = ndoth * ndoth * (alpha2 - 1.0) + 1.0;
                let ndf = alpha2 / (PI * denom_d * denom_d).max(1e-9);
                // Smith geometry approximation
                let k = (r + 1.0) * (r + 1.0) / 8.0;
                let g1 = ndotv / (ndotv * (1.0 - k) + k);
                let g2 = ndotl / (ndotl * (1.0 - k) + k);
                let g = g1 * g2;

                for ch in 0..3 {
                    let fresnel = f0[ch] + (1.0 - f0[ch]) * (1.0 - vdoth).powi(5);
                    let spec = (ndf * g * fresnel) / (4.0 * ndotv * ndotl).max(1e-4);
                    let kd = (1.0 - fresnel) * (1.0 - mat.metallic as f64);
                    let diff = kd * (mat.base_color[ch] as f64) / PI;
                    color[ch] += ((diff + spec) * (l.color[ch] as f64) * atten * ndotl) as f32;
                }
            }
            rgb[idx] = color;
        }
    }

    RenderBuffer {
        width,
        height,
        rgb,
        depth,
        world_pos,
        normals,
        object_ids,
        face_indices,
        material_ids,
        albedo,
        roughness,
        metallic,
        ao,
        curvature,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipass_render_and_pixel_picking_match_exact_object_id() {
        let obj = RenderObject::new(
            ObjectId(42),
            "HeroCube",
            Mesh::create_box("HeroCube", [2.0, 2.0, 2.0]),
            1,
            PrincipledBsdf::default(),
        );
        let cam = Camera::default();
        let lights = vec![Light {
            name: "Key".into(),
            position: [4.0, -3.0, 6.0],
            color: [1.0, 0.98, 0.95],
            energy: 800.0,
            kind: LightKind::Point,
        }];
        let buf = render_multipass(&[obj], &lights, &cam, 32, 24, 4);
        assert!(buf.visible_fraction(ObjectId(42)) > 0.05);
        let ppm = buf.to_ppm_p6(0.0);
        assert!(ppm.starts_with(b"P6\n32 24\n255\n"));

        let obj2 = RenderObject::new(ObjectId(42), "HeroCube", Mesh::create_box("HeroCube", [2.0, 2.0, 2.0]), 1, PrincipledBsdf::default());
        let hit = pick_pixel(&[obj2], &cam, 16, 12, 32, 24).expect("center pixel hits cube");
        assert_eq!(hit.object_id, ObjectId(42));

        let obj3 = RenderObject::new(ObjectId(42), "HeroCube", Mesh::create_box("HeroCube", [2.0, 2.0, 2.0]), 1, PrincipledBsdf::default());
        let pt_a = render_pathtrace(&[obj3], &lights, &cam, 8, 6, 2, 1, 777);
        assert_eq!(pt_a.len(), 48);
        assert!(pt_a.iter().all(|p| p[0].is_finite() && p[1].is_finite() && p[2].is_finite()));

        let checker = ProceduralMaterial {
            bsdf: PrincipledBsdf::default(),
            albedo_node: aether_materials::ShaderPattern::Checker { scale: 2.0, color_a: [0.1, 0.1, 0.1], color_b: [0.9, 0.2, 0.2] },
            roughness_scale: Some(1.5),
        };
        let obj4 = RenderObject::new(ObjectId(9), "ShadedCube", Mesh::create_box("ShadedCube", [2.0, 2.0, 2.0]), 2, PrincipledBsdf::default()).with_shader(checker);
        let sbuf = render_multipass(&[obj4], &lights, &cam, 16, 12, 0);
        let hit_px = sbuf.object_ids.iter().position(|o| *o == Some(ObjectId(9))).expect("hit shaded cube");
        assert!(sbuf.roughness[hit_px] >= 0.05 && sbuf.roughness[hit_px] <= 1.0);
    }

    #[test]
    fn workbench_wireframe_rasterizes_cube_edges() {
        let cube = Mesh::create_box("WireCube", [2.0, 2.0, 2.0]);
        let cam = Camera::default();
        let (buf, edges) = draw_workbench_wireframe(&[&cube], &cam, 64, 48, [0, 0, 0, 255], [0, 255, 128, 255]);
        assert_eq!(edges, 12);
        assert!(buf.chunks_exact(4).any(|p| p == [0, 255, 128, 255]));
    }
}
