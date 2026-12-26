#![forbid(unsafe_code)]
//! Starts the actual loopback editor against a caller-owned disposable scene directory.
use std::path::PathBuf;
use aether_mcp::AetherEngine;
fn main() -> Result<(), aether_core::AetherError> {
    let path=PathBuf::from(std::env::args_os().nth(1).ok_or_else(||aether_core::AetherError::InvalidInput("Provide an empty fixture directory".into()))?);
    if !path.is_dir() || path.read_dir().map_err(|e|aether_core::AetherError::IoError(e.to_string()))?.next().is_some() {
        return Err(aether_core::AetherError::InvalidInput("Fixture directory must be empty".into()));
    }
    let mut engine=AetherEngine::new(path);
    aether_ui::serve_supervision_interactive(&mut engine,"127.0.0.1:0")
}
