#![forbid(unsafe_code)]
//! Localhost-only AI Supervision & Interactive Scene Inspector UI (`127.0.0.1` default).
//! Serves a self-contained web panel displaying real-time scene objects, topology stats,
//! semantic relations, project memory, modification log, provenance, and live API calls.

mod codex_editor;
pub mod bitmap_font;
pub mod font_metrics;
pub use bitmap_font::{draw_text_rgba8, measure_text_px, GLYPH_H, GLYPH_W};

use aether_core::AetherError;
use aether_mcp::AetherEngine;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(feature="vulkan")]
use aether_render::gpu::viewport::{ViewportMode, VulkanViewport};

#[cfg(feature="vulkan")]
fn camera(input:&str)->Option<[f32;3]> {
    let mut parts=input.strip_prefix("/api/view/")?.split('/');
    let mut params=[0f32;3];
    for p in &mut params { *p=parts.next()?.parse().ok()?; }
    (parts.next().is_none() && params.iter().all(|v|v.is_finite())
        && (0.1..=12.).contains(&params[2])).then_some(params)
}

#[cfg(feature="vulkan")]
fn parse_view2(input:&str)->Option<([f32;5],bool,ViewportMode)> {
    let mut parts=input.strip_prefix("/api/view2/")?.split('/');
    let mut vals=[0f32;5];
    for v in &mut vals { *v=parts.next()?.parse().ok()?; }
    let persp = parts.next()? == "1";
    let mode = match parts.next()?.parse::<u32>().ok()? {
        0 => ViewportMode::Shaded,
        1 => ViewportMode::Normals,
        2 => ViewportMode::Depth,
        3 => ViewportMode::ObjectId,
        4 => ViewportMode::Wireframe,
        5 => ViewportMode::FaceId,
        6 => ViewportMode::WorldPos,
        _ => return None,
    };
    (parts.next().is_none() && vals.iter().all(|v|v.is_finite()) && (0.1..=12.).contains(&vals[2])).then_some((vals, persp, mode))
}

#[cfg(feature="vulkan")]
fn parse_view_eevee(input:&str)->Option<([f32;5],bool,f32,f32)> {
    let mut parts=input.strip_prefix("/api/view_eevee/")?.split('/');
    let mut vals=[0f32;5];
    for v in &mut vals { *v=parts.next()?.parse().ok()?; }
    let persp = parts.next()? == "1";
    let ssgi: f32 = parts.next()?.parse().ok()?;
    let ssr: f32 = parts.next()?.parse().ok()?;
    (parts.next().is_none()
        && vals.iter().all(|v|v.is_finite())
        && ssgi.is_finite() && (0.0..=4.0).contains(&ssgi)
        && ssr.is_finite() && (0.0..=1.0).contains(&ssr)
        && (0.1..=12.).contains(&vals[2]))
        .then_some((vals, persp, ssgi, ssr))
}

#[cfg(feature="vulkan")]
fn parse_pick(input:&str, prefix:&str)->Option<(u32,u32,[f32;5],bool)> {
    let mut parts=input.strip_prefix(prefix)?.split('/');
    let px:u32=parts.next()?.parse().ok()?;
    let py:u32=parts.next()?.parse().ok()?;
    let mut vals=[0f32;5];
    for v in &mut vals { *v=parts.next()?.parse().ok()?; }
    let persp = parts.next()? == "1";
    (parts.next().is_none() && vals.iter().all(|v|v.is_finite()) && (0.1..=12.).contains(&vals[2])).then_some((px, py, vals, persp))
}


pub fn render_supervision_html(engine: &AetherEngine) -> String {
    let scene_json = serde_json::to_string(&engine.scene.memory).unwrap_or_else(|_| "{}".into());
    let obj_rows: String = engine
        .scene
        .objects
        .values()
        .map(|o| {
            let (ev, _) = o.evaluate_world_mesh();
            let b = ev.bounds();
            let sz = b.size();
            format!(
                "<tr><td><code>{}</code></td><td>{}</td><td>{:.3}, {:.3}, {:.3}</td><td>{}v / {}f</td><td>{}v / {}f</td><td>{:.3}×{:.3}×{:.3} m</td><td>{}</td></tr>",
                o.id,
                escape_html(&o.name),
                o.transform.location[0],
                o.transform.location[1],
                o.transform.location[2],
                o.source_mesh.vertices.len(),
                o.source_mesh.faces.len(),
                ev.vertices.len(),
                ev.faces.len(),
                sz.x, sz.y, sz.z,
                o.modifiers.len()
            )
        })
        .collect();

    let rel_rows: String = engine
        .scene
        .semantics
        .relations
        .iter()
        .map(|r| {
            format!(
                "<tr><td>{}</td><td><code>{:?}</code></td><td>{}</td><td><code>{:?}</code></td><td>{:.2}</td><td>{}</td></tr>",
                escape_html(&r.from_name),
                r.relation,
                escape_html(&r.to_name),
                r.provenance,
                r.confidence,
                escape_html(&r.evidence)
            )
        })
        .collect();

    let log_items: String = engine
        .scene
        .memory
        .modification_log
        .iter()
        .rev()
        .take(40)
        .map(|e| format!("<li><code>{}</code></li>", escape_html(e)))
        .collect();

    format!(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>AETHER — AI Supervision</title>
<style>
body{{font-family:system-ui,Segoe UI,sans-serif;background:#0e1116;color:#e6edf3;margin:0;padding:24px}}
h1,h2{{margin:0 0 12px;font-weight:600}} h1 span{{color:#58a6ff}}
.grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:16px;margin-bottom:20px}}
.card{{background:#161b22;border:1px solid #30363d;border-radius:10px;padding:16px}}
table{{width:100%;border-collapse:collapse;font-size:13px}}
th,td{{text-align:left;padding:8px;border-bottom:1px solid #21262d}}
th{{color:#8b949e;font-weight:500}} code{{color:#79c0ff}}
.pill{{display:inline-block;padding:2px 8px;border-radius:999px;background:#238636;color:#fff;font-size:12px}}
</style></head><body>
<h1><span>AETHER</span> — Mode Supervision IA <span class="pill">rev:{}</span></h1>
<div class="grid">
  <div class="card"><strong>Scène</strong><div>{}</div></div>
  <div class="card"><strong>Objets</strong><div>{}</div></div>
  <div class="card"><strong>Outils MCP actifs</strong><div>{}</div></div>
  <div class="card"><strong>Frame / FPS</strong><div>{} @ {} fps</div></div>
</div>
<div class="card" style="margin-bottom:16px"><h2>Objets (source vs évalué)</h2>
<table><thead><tr><th>ID</th><th>Nom</th><th>Position (m)</th><th>Source</th><th>Évalué</th><th>Dimensions</th><th>Mods</th></tr></thead><tbody>{}</tbody></table></div>
<div class="card" style="margin-bottom:16px"><h2>Relations sémantiques & provenance</h2>
<table><thead><tr><th>Source</th><th>Relation</th><th>Cible</th><th>Provenance</th><th>Confiance</th><th>Preuve</th></tr></thead><tbody>{}</tbody></table></div>
<div class="grid">
  <div class="card"><h2>Historique des actions</h2><ul>{}</ul></div>
  <div class="card"><h2>Mémoire projet</h2><pre style="white-space:pre-wrap;font-size:12px;color:#8b949e">{}</pre></div>
</div>
</body></html>"#,
        engine.scene.revision.0,
        escape_html(&engine.scene.name),
        engine.scene.objects.len(),
        engine.tools().len(),
        engine.scene.frame,
        engine.scene.fps,
        obj_rows,
        rel_rows,
        log_items,
        escape_html(&scene_json)
    )
}

pub fn serve_supervision(engine: &AetherEngine, addr: &str) -> Result<(), AetherError> {
    if !addr.starts_with("127.0.0.1:") && !addr.starts_with("localhost:") {
        return Err(AetherError::InvalidInput("Supervision UI refuses non-localhost bind by default.".into()));
    }
    let listener = TcpListener::bind(addr).map_err(|e| AetherError::IoError(e.to_string()))?;
    eprintln!("[aether-ui] Supervision panel listening on http://{addr}/");
    #[cfg(feature="vulkan")]
    let mut viewport = if engine.scene.objects.is_empty(){None}else{
        let meshes:Vec<_>=engine.scene.objects.values().map(|o|o.evaluate_world_mesh().0).collect();
        match VulkanViewport::new(&meshes) {
            Ok(view)=>{ eprintln!("[aether-ui] {}",view.adapter_name); Some(view) }
            Err(e)=>{eprintln!("[aether-ui] Viewport unavailable: {e}");None}
        }
    };
    for stream in listener.incoming().flatten() {
        handle_req(engine, stream, #[cfg(feature="vulkan")] viewport.as_mut());
    }
    Ok(())
}

/// Apply a safe localhost interactive UI mutation (`/api/move/`, `/api/create/`, `/api/undo`).
/// Returns `Some(json_response)` when matched, or `None` for non-mutation routes.
pub fn handle_interactive_mutation(engine: &mut AetherEngine, path: &str) -> Option<String> {
    if let Some(rest) = path.strip_prefix("/api/move/") {
        let mut parts = rest.split('/');
        let idx: usize = parts.next()?.parse().ok()?;
        let dx: f64 = parts.next()?.parse().ok()?;
        let dy: f64 = parts.next()?.parse().ok()?;
        let dz: f64 = parts.next()?.parse().ok()?;
        if parts.next().is_some() || ![dx, dy, dz].iter().all(|v| v.is_finite() && v.abs() <= 100.0) {
            return None;
        }
        let name = engine.scene.objects.values().nth(idx)?.name.clone();
        let cur = engine.scene.objects.values().nth(idx)?.transform.location;
        engine.call_tool("transaction.begin", &json!({ "label": format!("ui.move:{name}") })).ok()?;
        let res = engine.call_tool("mesh.transform", &json!({ "name": name, "location": [cur[0] + dx, cur[1] + dy, cur[2] + dz] }));
        if res.is_ok() {
            let _ = engine.call_tool("transaction.commit", &json!({}));
            return Some(json!({ "ok": true, "object": name, "location": [cur[0] + dx, cur[1] + dy, cur[2] + dz], "revision": engine.scene.revision.0 }).to_string());
        }
        let _ = engine.call_tool("transaction.rollback", &json!({}));
        return Some(json!({ "ok": false, "error": res.err().map(|e| e.to_string()).unwrap_or_default() }).to_string());
    }
    if let Some(rest) = path.strip_prefix("/api/create/") {
        let mut parts = rest.split('/');
        let raw_name = parts.next()?;
        let size: f64 = parts.next()?.parse().ok()?;
        if parts.next().is_some() || !size.is_finite() || !(0.05..=20.0).contains(&size) {
            return None;
        }
        let clean: String = raw_name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(32).collect();
        if clean.is_empty() { return None; }
        let idx = engine.scene.objects.len();
        engine.call_tool("transaction.begin", &json!({ "label": format!("ui.create:{clean}") })).ok()?;
        let res = engine.call_tool("mesh.create", &json!({ "name": format!("{clean}_{idx}"), "size": size, "location": [idx as f64 * 1.5, 0.0, 0.0] }));
        if res.is_ok() {
            let _ = engine.call_tool("transaction.commit", &json!({}));
            return Some(json!({ "ok": true, "object_count": engine.scene.objects.len(), "revision": engine.scene.revision.0 }).to_string());
        }
        let _ = engine.call_tool("transaction.rollback", &json!({}));
        return Some(json!({ "ok": false, "error": res.err().map(|e| e.to_string()).unwrap_or_default() }).to_string());
    }
    if path == "/api/undo" {
        let ok = engine.call_tool("transaction.undo", &json!({})).is_ok();
        return Some(json!({ "ok": ok, "object_count": engine.scene.objects.len(), "revision": engine.scene.revision.0 }).to_string());
    }
    None
}

/// Interactive localhost supervision server reflecting `/api/move/`, `/api/create/`, and `/api/undo`
/// live in `engine.scene` AND re-uploading the GPU vertex buffer via `VulkanViewport::upload_meshes`.
pub fn serve_supervision_interactive(engine: &mut AetherEngine, addr: &str) -> Result<(), AetherError> {
    if !addr.starts_with("127.0.0.1:") && !addr.starts_with("localhost:") {
        return Err(AetherError::InvalidInput("Supervision UI refuses non-localhost bind by default.".into()));
    }
    let listener = TcpListener::bind(addr).map_err(|e| AetherError::IoError(e.to_string()))?;
    let bound=listener.local_addr().map_err(|e|AetherError::IoError(e.to_string()))?;
    eprintln!("[aether-ui] Interactive supervision panel listening on http://{bound}/");
    // Monotonic per listener, unlike scene.revision which is restored by undo/load.
    let mut view_token=0u64;
    #[cfg(feature="vulkan")]
    let mut viewport = if engine.scene.objects.is_empty(){None}else{
        let meshes:Vec<_>=engine.scene.objects.values().map(|o|o.evaluate_world_mesh().0).collect();
        match VulkanViewport::new(&meshes) {
            Ok(view)=>{ eprintln!("[aether-ui] {}",view.adapter_name); Some(view) }
            Err(e)=>{eprintln!("[aether-ui] Viewport unavailable: {e}");None}
        }
    };
    for stream in listener.incoming().flatten() {
        let timeout = Some(std::time::Duration::from_secs(5));
        let _ = stream.set_read_timeout(timeout);
        let _ = stream.set_write_timeout(timeout);
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut req_line = String::new();
        if reader.read_line(&mut req_line).is_err() { continue; }
        let path = req_line.split_whitespace().nth(1).unwrap_or("/");
        if path=="/api/editor" || path.starts_with("/api/edit/") || path.starts_with("/api/move/") || path.starts_with("/api/create/") || path=="/api/undo" {
            let mut s = stream;
            let raw=path.strip_prefix("/api/edit/");
            let checked=raw.and_then(|s|s.strip_prefix("at/")).map(|s|s.split_once('/'));
            let stale=checked.is_some_and(|inner|inner.and_then(|(v,_)|v.parse::<u64>().ok())!=Some(view_token));
            let command=match checked {Some(Some((_,cmd)))=>Some(cmd),_=>raw};
            let reply=if path=="/api/editor" {
                let mut state=codex_editor::state(engine);
                state["view_token"]=json!(view_token.to_string());
                Some(state.to_string())
            } else {
                // Require a custom header for edits. Never accept cross-origin form submissions.
                let mut allowed=false;
                if req_line.starts_with("POST ") {
                    for line in reader.lines().take(64).map_while(Result::ok) {
                        if line.is_empty(){break}
                        if line.eq_ignore_ascii_case("X-Aether-Edit: 1"){allowed=true;}
                    }
                }
                if !allowed {None}
                else if stale {Some(json!({"ok":false,"stale":true,"error":"La scène a changé. Sélection actualisée ; vérifiez-la avant de réessayer."}).to_string())}
                else if let Some(cmd)=command {
                    Some(match codex_editor::run(engine,cmd){
                        Ok(v)=>json!({"ok":true,"result":v}),
                        Err(err)=>json!({"ok":false,"error":err.to_string()})
                    }.to_string())
                } else {handle_interactive_mutation(engine,path)}
            };
            if let Some(txt) = reply {
                let changed=path!="/api/editor" && !matches!(command,Some("save"|"validate"))
                    && serde_json::from_str::<serde_json::Value>(&txt).is_ok_and(|v|v["ok"]==true);
                if changed { view_token=view_token.wrapping_add(1); }
                #[cfg(feature="vulkan")]
                if changed {
                    if engine.scene.objects.is_empty(){viewport=None;} else {
                    let meshes: Vec<_> = engine.scene.objects.values().map(|o| o.evaluate_world_mesh().0).collect();
                    if let Some(vp) = viewport.as_mut() {
                        let _ = vp.upload_meshes(&meshes);
                    } else if let Ok(vp) = VulkanViewport::new(&meshes) {
                        viewport = Some(vp);
                    }
                }
                }
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{txt}", txt.len());
            } else {
                let _ = s.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
            continue;
        }
        handle_req_path(engine, stream, path, true, #[cfg(feature="vulkan")] viewport.as_mut());
    }
    Ok(())
}

fn handle_req(engine: &AetherEngine, stream: TcpStream,
    #[cfg(feature="vulkan")] viewport: Option<&mut VulkanViewport>) {
    let timeout=Some(std::time::Duration::from_secs(5));
    let _=stream.set_read_timeout(timeout);
    let _=stream.set_write_timeout(timeout);
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).is_err() { return; }
    let path = req_line.split_whitespace().nth(1).unwrap_or("/");
    handle_req_path(engine, stream, path, false, #[cfg(feature="vulkan")] viewport);
}

fn handle_req_path(engine: &AetherEngine, mut stream: TcpStream, path: &str, interactive:bool,
    #[cfg(feature="vulkan")] mut viewport: Option<&mut VulkanViewport>) {
    #[cfg(feature="vulkan")]
    if path.starts_with("/api/view/") {
        let pixels=camera(path).and_then(|[a,b,z]|viewport.as_mut()?.render(a,b,z).ok());
        if let Some(data)=pixels {
            let _=write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",data.len());
            let _=stream.write_all(&data);
        } else {
            let _=stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
        return;
    }
    #[cfg(feature="vulkan")]
    if path.starts_with("/api/view2/") {
        let pixels=parse_view2(path).and_then(|([a,b,z,px,py],persp,mode)| {
            viewport.as_mut()?.render_ex(a,b,z,[px,py],persp,mode,[0.62,0.72,0.84],0.15,0.38).ok()
        });
        if let Some(data)=pixels {
            let _=write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",data.len());
            let _=stream.write_all(&data);
        } else {
            let _=stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
        return;
    }
    #[cfg(feature="vulkan")]
    if path.starts_with("/api/view_eevee/") {
        let pixels=parse_view_eevee(path).and_then(|([a,b,z,px,py],persp,ssgi,ssr)| {
            let probe = aether_render::gpu::ssgi::ShIrradianceProbe::bake_from_samples(&[
                ([0.0, 0.0, 1.0], [0.22, 0.28, 0.36]),
                ([0.0, 0.0, -1.0], [0.06, 0.08, 0.11]),
            ]);
            viewport.as_mut()?.render_with_eevee_stack(a,b,z,[px,py],persp,[0.62,0.72,0.84],0.35,0.22,ssgi,ssr,probe,None).ok()
        });
        if let Some(data)=pixels {
            let _=write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",data.len());
            let _=stream.write_all(&data);
        } else {
            let _=stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
        return;
    }
    #[cfg(feature="vulkan")]
    if path.starts_with("/api/pick/") {
        let body=parse_pick(path, "/api/pick/").and_then(|(x,y,[a,b,z,px,py],persp)| {
            let hit=viewport.as_mut()?.pick_object_id(x,y,a,b,z,[px,py],persp).ok()?;
            let name=hit.and_then(|i|engine.scene.objects.values().nth(i).map(|o|o.name.clone()));
            Some(json!({"object_index":hit,"object_name":name}).to_string())
        });
        if let Some(txt)=body {
            let _=write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{txt}",txt.len());
        } else {
            let _=stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
        return;
    }
    #[cfg(feature="vulkan")]
    if path.starts_with("/api/pick_face/") {
        let body=parse_pick(path, "/api/pick_face/").and_then(|(x,y,[a,b,z,px,py],persp)| {
            let hit=viewport.as_mut()?.pick_object_face_id(x,y,a,b,z,[px,py],persp).ok()?;
            let (oid, fid, name)=match hit {
                Some((i, f)) => (Some(i), Some(f), engine.scene.objects.values().nth(i).map(|o|o.name.clone())),
                None => (None, None, None),
            };
            Some(json!({"object_index":oid,"face_index":fid,"object_name":name}).to_string())
        });
        if let Some(txt)=body {
            let _=write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{txt}",txt.len());
        } else {
            let _=stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
        return;
    }
    let (ctype, body) = match path {
        "/api/state" => (
            "application/json",
            json!({
                "scene_name": engine.scene.name,
                "revision": engine.scene.revision.0,
                "object_count": engine.scene.objects.len(),
                "tool_count": engine.tools().len(),
                "relations": engine.scene.semantics.relations,
                "memory": engine.scene.memory,
            }).to_string(),
        ),
        _ => {
            let html=render_supervision_html(engine);
            #[cfg(feature="vulkan")]
            let html=if viewport.is_some(){
                html.replacen("<div class=\"grid\">",concat!(include_str!("viewport.html"),"<div class=\"grid\">"),1)
            }else{html};
            let html=if interactive {
                html.replacen("<div class=\"grid\">",concat!(include_str!("codex_editor.html"),"<div class=\"grid\">"),1)
            }else{html};
            ("text/html; charset=utf-8",html)
        },
    };
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_mcp::AetherEngine;

    #[test]
    fn renders_supervision_dashboard_with_scene_data() {
        let mut eng = AetherEngine::new(".");
        eng.call_tool("mesh.create", &json!({ "name": "Hero", "size": 2.0 })).unwrap();
        let html = render_supervision_html(&eng);
        assert!(html.contains("AETHER"));
        assert!(html.contains("Hero"));
        assert!(html.contains("2.000×2.000×2.000 m"));
    }

    #[test]
    fn bitmap_font_measures_and_rasterizes_hud_label() {
        let (w, h) = measure_text_px("FPS:60", 1);
        assert_eq!((w, h), (35, 7));
        let mut buf = vec![0u8; 64 * 16 * 4];
        let lit = draw_text_rgba8(&mut buf, 64, 16, 2, 2, "AETHER", 1, [255, 255, 255, 255]);
        assert!(lit > 40);
    }

    #[test]
    fn interactive_mutation_move_create_and_undo_roundtrips() {
        let mut eng = AetherEngine::new(".");
        eng.call_tool("mesh.create", &json!({ "name": "BoxA", "size": 1.0 })).unwrap();
        let r0 = eng.scene.revision.0;
        let mv = handle_interactive_mutation(&mut eng, "/api/move/0/0.5/0/0").unwrap();
        assert!(mv.contains("\"ok\":true"));
        assert!(eng.scene.revision.0 > r0);
        let loc = eng.scene.objects.values().next().unwrap().transform.location;
        assert!((loc[0] - 0.5).abs() < 1e-9);
        let cr = handle_interactive_mutation(&mut eng, "/api/create/Cube/1.0").unwrap();
        assert!(cr.contains("\"object_count\":2"));
        assert_eq!(eng.scene.objects.len(), 2);
        let _ = handle_interactive_mutation(&mut eng, "/api/undo").unwrap();
        assert_eq!(eng.scene.objects.len(), 1);
        assert!(handle_interactive_mutation(&mut eng, "/api/move/0/NaN/0/0").is_none());
    }
}
