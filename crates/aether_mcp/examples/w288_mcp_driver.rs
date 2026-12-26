#![forbid(unsafe_code)]
//! Minimal JSON-RPC 2.0 stdio driver for W288 differential/autonomy verification.
//!
//! Usage:
//!   w288_mcp_driver [--repo-root <path>] [--no-bridge]
//!
//! `--no-bridge` points `bridge.blender_exe` and `bridge.adapter_script` at
//! nonexistent paths to prove headless MCP operation does not depend on Blender
//! or `blender_adapter/aether_bridge.py`.

use aether_mcp::AetherEngine;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut repo_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut no_bridge = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--repo-root" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    repo_root = PathBuf::from(p);
                } else {
                    eprintln!("Missing path after --repo-root");
                    std::process::exit(2);
                }
            }
            "--no-bridge" => {
                no_bridge = true;
            }
            other => {
                eprintln!("Unknown argument: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let mut engine = AetherEngine::new(&repo_root);
    if no_bridge {
        engine.bridge.blender_exe = repo_root.join("__nonexistent_blender_exe__");
        engine.bridge.adapter_script = repo_root.join("__nonexistent_aether_bridge__.py");
    }
    if let Err(e) = engine.serve_stdio() {
        eprintln!("MCP stdio error: {e}");
        std::process::exit(1);
    }
}
