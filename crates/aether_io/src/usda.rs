//! Pure-Rust ASCII Universal Scene Description (`.usda`) exporter & importer
//! compatible with Blender 5.2.2 LTS `wm.usd_export` / `wm.usd_import` (`upAxis = "Z"`).

use aether_core::AetherError;
use aether_geometry::{Face, Mesh};
use std::fmt::Write as _;

/// Export a multi-object scene to ASCII USD (`.usda 1.0`, Z-up) preserving every mesh prim under `/World`.
pub fn export_scene_usda_string(meshes: &[(&str, &Mesh)]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "#usda 1.0");
    let _ = writeln!(s, "(");
    let _ = writeln!(s, "    defaultPrim = \"World\"");
    let _ = writeln!(s, "    metersPerUnit = 1");
    let _ = writeln!(s, "    upAxis = \"Z\"");
    let _ = writeln!(s, ")");
    let _ = writeln!(s);
    let _ = writeln!(s, "def Xform \"World\"");
    let _ = writeln!(s, "{{");
    for &(name, mesh) in meshes {
        let prim_name = sanitize_usd_ident(name);
        let b = mesh.bounds();
        let _ = writeln!(s, "    def Mesh \"{prim_name}\"");
        let _ = writeln!(s, "    {{");
        let _ = writeln!(
            s,
            "        float3[] extent = [({}, {}, {}), ({}, {}, {})]",
            b.min.x as f32,
            b.min.y as f32,
            b.min.z as f32,
            b.max.x as f32,
            b.max.y as f32,
            b.max.z as f32
        );
        let counts: Vec<String> = mesh
            .faces
            .iter()
            .map(|f| f.vertices.len().to_string())
            .collect();
        let _ = writeln!(
            s,
            "        int[] faceVertexCounts = [{}]",
            counts.join(", ")
        );
        let indices: Vec<String> = mesh
            .faces
            .iter()
            .flat_map(|f| f.vertices.iter().map(|vi| vi.to_string()))
            .collect();
        let _ = writeln!(
            s,
            "        int[] faceVertexIndices = [{}]",
            indices.join(", ")
        );
        let pts: Vec<String> = mesh
            .vertices
            .iter()
            .map(|v| format!("({}, {}, {})", v[0] as f32, v[1] as f32, v[2] as f32))
            .collect();
        let _ = writeln!(s, "        point3f[] points = [{}]", pts.join(", "));
        let _ = writeln!(s, "        uniform token subdivisionScheme = \"none\"");
        let _ = writeln!(s, "    }}");
    }
    let _ = writeln!(s, "}}");
    s
}

pub fn export_usda_string(mesh: &Mesh) -> String {
    export_scene_usda_string(&[(&mesh.name, mesh)])
}

/// Export a time-sampled `.usda 1.0` mesh cache compatible with Blender 5.2.2 LTS `MESH_SEQUENCE_CACHE`.
/// `frames` is a slice of `(time_code, vertices)` sharing topology from `base`.
pub fn export_time_sampled_usda_string(
    name: &str,
    base: &Mesh,
    frames: &[(f64, Vec<[f64; 3]>)],
) -> String {
    let prim_name = sanitize_usd_ident(name);
    let mut s = String::new();
    let _ = writeln!(s, "#usda 1.0");
    let _ = writeln!(s, "(");
    let _ = writeln!(s, "    defaultPrim = \"World\"");
    let _ = writeln!(s, "    metersPerUnit = 1");
    let _ = writeln!(s, "    upAxis = \"Z\"");
    if let (Some((t0, _)), Some((t1, _))) = (frames.first(), frames.last()) {
        let _ = writeln!(s, "    startTimeCode = {t0}");
        let _ = writeln!(s, "    endTimeCode = {t1}");
        let _ = writeln!(s, "    timeCodesPerSecond = 24");
    }
    let _ = writeln!(s, ")");
    let _ = writeln!(s);
    let _ = writeln!(s, "def Xform \"World\"");
    let _ = writeln!(s, "{{");
    let _ = writeln!(s, "    def Mesh \"{prim_name}\"");
    let _ = writeln!(s, "    {{");
    let counts: Vec<String> = base
        .faces
        .iter()
        .map(|f| f.vertices.len().to_string())
        .collect();
    let _ = writeln!(
        s,
        "        int[] faceVertexCounts = [{}]",
        counts.join(", ")
    );
    let indices: Vec<String> = base
        .faces
        .iter()
        .flat_map(|f| f.vertices.iter().map(|vi| vi.to_string()))
        .collect();
    let _ = writeln!(
        s,
        "        int[] faceVertexIndices = [{}]",
        indices.join(", ")
    );
    let _ = writeln!(s, "        point3f[] points.timeSamples = {{");
    for (t, verts) in frames {
        let pts: Vec<String> = verts
            .iter()
            .map(|v| format!("({}, {}, {})", v[0] as f32, v[1] as f32, v[2] as f32))
            .collect();
        let _ = writeln!(s, "            {t}: [{}],", pts.join(", "));
    }
    let _ = writeln!(s, "        }}");
    let _ = writeln!(s, "        uniform token subdivisionScheme = \"none\"");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "}}");
    s
}

/// Export multi-object `.usda 1.0` scene with `UsdShade.Material` / `UsdPreviewSurface` bindings.
pub fn export_scene_usda_with_materials(items: &[(&str, &Mesh, [f32; 3], f32, f32)]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "#usda 1.0");
    let _ = writeln!(s, "(");
    let _ = writeln!(s, "    defaultPrim = \"World\"");
    let _ = writeln!(s, "    metersPerUnit = 1");
    let _ = writeln!(s, "    upAxis = \"Z\"");
    let _ = writeln!(s, ")");
    let _ = writeln!(s);
    let _ = writeln!(s, "def Xform \"World\"");
    let _ = writeln!(s, "{{");
    let _ = writeln!(s, "    def Scope \"Looks\"");
    let _ = writeln!(s, "    {{");
    for &(name, _, col, met, rgh) in items {
        let id = sanitize_usd_ident(name);
        let _ = writeln!(s, "        def Material \"{id}_Mat\"");
        let _ = writeln!(s, "        {{");
        let _ = writeln!(s, "            token outputs:surface.connect = </World/Looks/{id}_Mat/PreviewSurface.outputs:surface>");
        let _ = writeln!(s, "            def Shader \"PreviewSurface\"");
        let _ = writeln!(s, "            {{");
        let _ = writeln!(
            s,
            "                uniform token info:id = \"UsdPreviewSurface\""
        );
        let _ = writeln!(
            s,
            "                color3f inputs:diffuseColor = ({}, {}, {})",
            col[0], col[1], col[2]
        );
        let _ = writeln!(s, "                float inputs:metallic = {met}");
        let _ = writeln!(s, "                float inputs:roughness = {rgh}");
        let _ = writeln!(s, "                token outputs:surface");
        let _ = writeln!(s, "            }}");
        let _ = writeln!(s, "        }}");
    }
    let _ = writeln!(s, "    }}");
    for &(name, mesh, _, _, _) in items {
        let prim_name = sanitize_usd_ident(name);
        let b = mesh.bounds();
        let _ = writeln!(
            s,
            "    def Mesh \"{prim_name}\" (prepend apiSchemas = [\"MaterialBindingAPI\"])"
        );
        let _ = writeln!(s, "    {{");
        let _ = writeln!(
            s,
            "        rel material:binding = </World/Looks/{prim_name}_Mat>"
        );
        let _ = writeln!(
            s,
            "        float3[] extent = [({}, {}, {}), ({}, {}, {})]",
            b.min.x as f32,
            b.min.y as f32,
            b.min.z as f32,
            b.max.x as f32,
            b.max.y as f32,
            b.max.z as f32
        );
        let counts: Vec<String> = mesh
            .faces
            .iter()
            .map(|f| f.vertices.len().to_string())
            .collect();
        let _ = writeln!(
            s,
            "        int[] faceVertexCounts = [{}]",
            counts.join(", ")
        );
        let indices: Vec<String> = mesh
            .faces
            .iter()
            .flat_map(|f| f.vertices.iter().map(|vi| vi.to_string()))
            .collect();
        let _ = writeln!(
            s,
            "        int[] faceVertexIndices = [{}]",
            indices.join(", ")
        );
        let pts: Vec<String> = mesh
            .vertices
            .iter()
            .map(|v| format!("({}, {}, {})", v[0] as f32, v[1] as f32, v[2] as f32))
            .collect();
        let _ = writeln!(s, "        point3f[] points = [{}]", pts.join(", "));
        let _ = writeln!(s, "        uniform token subdivisionScheme = \"none\"");
        let _ = writeln!(s, "    }}");
    }
    let _ = writeln!(s, "}}");
    s
}

pub fn import_usda_string(text: &str, default_name: &str) -> Result<Mesh, AetherError> {
    let mut name = default_name.to_string();
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for raw in text.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("def Mesh \"") {
            if let Some(end) = rest.find('"') {
                name = rest[..end].to_string();
            }
        } else if line.contains("faceVertexCounts") {
            if let Some(arr) = extract_bracket_slice(line) {
                counts = arr
                    .split(',')
                    .filter_map(|t| t.trim().parse::<usize>().ok())
                    .collect();
            }
        } else if line.contains("faceVertexIndices") {
            if let Some(arr) = extract_bracket_slice(line) {
                indices = arr
                    .split(',')
                    .filter_map(|t| t.trim().parse::<u32>().ok())
                    .collect();
            }
        } else if line.contains("points =") || line.contains("point3f[] points") {
            if let Some(arr) = extract_bracket_slice(line) {
                let mut cur = arr;
                while let Some(open) = cur.find('(') {
                    let Some(close) = cur[open + 1..].find(')') else {
                        break;
                    };
                    let tuple = &cur[open + 1..open + 1 + close];
                    let nums: Vec<f64> = tuple
                        .split(',')
                        .filter_map(|t| t.trim().parse::<f64>().ok())
                        .collect();
                    if nums.len() == 3 {
                        points.push([nums[0], nums[1], nums[2]]);
                    }
                    cur = &cur[open + 1 + close + 1..];
                }
            }
        }
    }

    if points.is_empty() {
        return Err(AetherError::ParseError(
            "USDA contains no mesh points".into(),
        ));
    }
    let mut faces = Vec::with_capacity(counts.len());
    let mut cursor = 0usize;
    for c in counts {
        if cursor + c <= indices.len() && c >= 3 {
            faces.push(Face {
                vertices: indices[cursor..cursor + c].to_vec(),
                material_index: 0,
                smooth: false,
            });
        }
        cursor += c;
    }
    Ok(Mesh::new(name, points, faces))
}

fn extract_bracket_slice(line: &str) -> Option<&str> {
    let rhs = line.split_once('=').map(|(_, r)| r).unwrap_or(line);
    let start = rhs.find('[')?;
    let end = rhs.rfind(']')?;
    (end > start).then_some(&rhs[start + 1..end])
}

fn sanitize_usd_ident(name: &str) -> String {
    let mut out = String::with_capacity(name.len().max(4));
    for (i, ch) in name.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if i == 0 && ch.is_ascii_digit() {
                out.push('_');
            }
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "AetherMesh".into()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn time_sampled_usda_contains_frames() {
        let base = Mesh::create_box("SeqBox", [2.0, 2.0, 2.0]);
        let mut f3 = base.vertices.clone();
        for v in &mut f3 {
            v[2] += 2.0;
        }
        let s = export_time_sampled_usda_string(
            "SeqBox",
            &base,
            &[(1.0, base.vertices.clone()), (3.0, f3)],
        );
        assert!(s.contains("points.timeSamples"));
        assert!(s.contains("startTimeCode = 1"));
        assert!(s.contains("endTimeCode = 3"));
    }
}

#[path="codex_rigs/advanced.rs"]
pub mod advanced;

/// Parent-space joint translations and (w,x,y,z) rotations, in skeleton order.
pub struct JointFrame {
    pub frame: i32,
    pub translations: Vec<[f32; 3]>,
    pub rotations: Vec<[f32; 4]>,
}

/// Translation-only rest poses, parent-first skeleton. Tracks are absolute local TR at 24 fps.
pub fn export_usda_rig(
    mesh: &Mesh,
    arm: &aether_rigging::Armature,
    skin: &aether_rigging::SkinWeights,
    frames: &[JointFrame],
) -> Result<String, AetherError> {
    write_usda_rig(mesh, arm, skin, frames, None)
}

fn write_usda_rig(mesh:&Mesh, arm:&aether_rigging::Armature, skin:&aether_rigging::SkinWeights,
    frames:&[JointFrame], advanced:Option<&advanced::RigSamples>) -> Result<String,AetherError> {
    let bad =
        || AetherError::InvalidInput("Invalid USDA rig, joint order, weights or geometry".into());
    let n = arm.bones.len();
    if n == 0
        || n > 4096
        || frames.is_empty()
        || frames.windows(2).any(|p| p[0].frame >= p[1].frame)
        || mesh.vertices.len() != skin.vertex_influences.len()
        || mesh.vertices.iter().flatten().any(|v| !v.is_finite())
        || mesh.faces.iter().any(|f| {
            f.vertices.len() < 3
                || f.vertices
                    .iter()
                    .any(|&v| v as usize >= mesh.vertices.len())
                || (!mesh.material_slots.is_empty()
                    && f.material_index as usize >= mesh.material_slots.len())
        })
    {
        return Err(bad());
    }
    let mut paths = Vec::<String>::new();
    let mut bind = vec![];
    let mut rest = vec![];
    let matrix = |[x, y, z]: [f64; 3]| format!("((1,0,0,0),(0,1,0,0),(0,0,1,0),({x},{y},{z},1))");
    for (i, b) in arm.bones.iter().enumerate() {
        let mut path = sanitize_usd_ident(&b.name);
        let mut local = b.head_rest;
        if local.iter().any(|x| !x.is_finite()) || arm.bone_index(&b.name) != Some(i) {
            return Err(bad());
        }
        if let Some(parent) = &b.parent {
            let j = arm.bone_index(parent).filter(|&j| j < i).ok_or_else(bad)?;
            path = format!("{}/{path}", paths[j]);
            local = std::array::from_fn(|a| local[a] - arm.bones[j].head_rest[a]);
        }
        if paths.contains(&path) || path.len() > 4096 {
            return Err(bad());
        }
        paths.push(path);
        bind.push(matrix(b.head_rest));
        rest.push(matrix(local));
    }
    if let Some(extra) = advanced {
        let local = extra.rest.iter().map(|t|t.matrix()).collect::<Result<Vec<_>,_>>()?;
        let world = advanced::world_matrices(arm,&local)?;
        bind=world.into_iter().map(advanced::usd_matrix).collect();
        rest=local.into_iter().map(advanced::usd_matrix).collect();
    }
    let stride = skin
        .vertex_influences
        .iter()
        .map(Vec::len)
        .max()
        .ok_or_else(bad)?;
    if stride == 0 || stride > 64 || stride.saturating_mul(mesh.vertices.len()) > 16_000_000 {
        return Err(bad());
    }
    let mut ids = vec![];
    let mut weights = vec![];
    for row in &skin.vertex_influences {
        if row.is_empty()
            || row.iter().any(|&(i, w)| i >= n || !w.is_finite() || w < 0.)
            || (row.iter().map(|x| x.1).sum::<f32>() - 1.).abs() > 1e-6
        {
            return Err(bad());
        }
        for i in 0..stride {
            let (j, w) = row.get(i).copied().unwrap_or((0, 0.));
            ids.push(j);
            weights.push(w)
        }
    }
    let mut tr = vec![];
    let mut rot = vec![];
    for k in frames {
        if k.translations.len() != n
            || k.rotations.len() != n
            || k.translations.iter().flatten().any(|v| !v.is_finite())
            || k.rotations.iter().any(|q| {
                q.iter().any(|x| !x.is_finite())
                    || (q.iter().map(|x| x * x).sum::<f32>() - 1.).abs() > 1e-5
            })
        {
            return Err(bad());
        }
        tr.push(format!(
            "{}: [{}]",
            k.frame,
            k.translations
                .iter()
                .map(|[x, y, z]| format!("({x},{y},{z})"))
                .collect::<Vec<_>>()
                .join(",")
        ));
        rot.push(format!(
            "{}: [{}]",
            k.frame,
            k.rotations
                .iter()
                .map(|[w, x, y, z]| format!("({w},{x},{y},{z})"))
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    let extras = if let Some(extra) = advanced { extra.channels(mesh, n)? } else {
        format!("half3[] scales = [{}]", vec!["(1,1,1)"; n].join(","))
    };
    let mut s = format!(
        r#"#usda 1.0
(
 defaultPrim = "World"
 metersPerUnit = 1
 upAxis = "Z"
 startTimeCode = {}
 endTimeCode = {}
 timeCodesPerSecond = 24
)
def Xform "World" {{
 def SkelRoot "Rig" {{
  def Skeleton "Skeleton" (prepend apiSchemas = ["SkelBindingAPI"]) {{
   uniform token[] joints = {paths:?}
   uniform matrix4d[] bindTransforms = [{}]
   uniform matrix4d[] restTransforms = [{}]
   rel skel:animationSource = </World/Rig/Action>
  }}
  def SkelAnimation "Action" {{
   uniform token[] joints = {paths:?}
   float3[] translations.timeSamples = {{ {} }}
   quatf[] rotations.timeSamples = {{ {} }}
   {extras}
  }}
  def Mesh "Body" (prepend apiSchemas = ["SkelBindingAPI", "MaterialBindingAPI"]) {{
   rel skel:skeleton = </World/Rig/Skeleton>
   matrix4d primvars:skel:geomBindTransform = {}
   int[] primvars:skel:jointIndices = {ids:?} (
    elementSize = {stride}
    interpolation = "vertex"
   )
   float[] primvars:skel:jointWeights = {weights:?} (
    elementSize = {stride}
    interpolation = "vertex"
   )
"#,
        frames[0].frame,
        frames.last().unwrap().frame,
        bind.join(","),
        rest.join(","),
        tr.join(","),
        rot.join(","),
        matrix([0.; 3])
    );
    let triples = |p: &[[f64; 3]]| {
        p.iter()
            .map(|[x, y, z]| format!("({x},{y},{z})"))
            .collect::<Vec<_>>()
            .join(",")
    };
    writeln!(s, "point3f[] points = [{}]", triples(&mesh.vertices)).unwrap();
    advanced::write_attributes(&mut s,mesh)?;
    writeln!(
        s,
        "int[] faceVertexCounts = {:?}",
        mesh.faces
            .iter()
            .map(|f| f.vertices.len())
            .collect::<Vec<_>>()
    )
    .unwrap();
    writeln!(
        s,
        "int[] faceVertexIndices = {:?}",
        mesh.faces
            .iter()
            .flat_map(|f| &f.vertices)
            .collect::<Vec<_>>()
    )
    .unwrap();
    s.push_str(
        r#"uniform token subdivisionScheme = "none"
"#,
    );
    if !mesh.shape_keys.is_empty() {
        let mut names = vec![];
        let mut targets = vec![];
        for k in &mesh.shape_keys {
            let name = sanitize_usd_ident(&k.name);
            if names.contains(&name)
                || k.offsets.len() != mesh.vertices.len()
                || k.offsets.iter().flatten().any(|x| !x.is_finite())
            {
                return Err(bad());
            }
            writeln!(
                s,
                r#"def BlendShape "{name}" {{
 vector3f[] offsets = [{}]
}}"#,
                triples(&k.offsets)
            )
            .unwrap();
            targets.push(format!("</World/Rig/Body/{name}>"));
            names.push(name);
        }
        writeln!(s, "uniform token[] skel:blendShapes = {names:?}").unwrap();
        writeln!(s, "rel skel:blendShapeTargets = [{}]", targets.join(",")).unwrap();
    }
    let mut materials = String::new();
    let mut names = std::collections::BTreeSet::new();
    for (i, label) in mesh.material_slots.iter().enumerate() {
        let name = sanitize_usd_ident(label);
        if !names.insert(name.clone()) {
            return Err(bad());
        }
        let faces: Vec<_> = mesh
            .faces
            .iter()
            .enumerate()
            .filter_map(|(j, f)| (f.material_index as usize == i).then_some(j))
            .collect();
        writeln!(
            s,
            r#"def GeomSubset "part{i}" (prepend apiSchemas = ["MaterialBindingAPI"]) {{
 uniform token elementType = "face"
 uniform token familyName = "materialBind"
 int[] indices = {faces:?}
 rel material:binding = </World/Looks/{name}>
}}"#
        )
        .unwrap();
        writeln!(
            materials,
            r#"def Material "{name}" {{
 token outputs:surface.connect = </World/Looks/{name}/Shader.outputs:surface>
 def Shader "Shader" {{
  uniform token info:id = "UsdPreviewSurface"
  token outputs:surface
 }}
}}"#
        )
        .unwrap();
    }
    writeln!(
        s,
        r#"}}
 }}
 def Scope "Looks" {{
 {materials}
 }}
}}"#
    )
    .unwrap();
    Ok(s)
}
