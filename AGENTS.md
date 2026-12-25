# AETHER — Agent Instructions & Persistent Memory Protocol

## Rôle du dépôt

AETHER est un moteur de création 3D professionnel basé sur le code source officiel de **Blender `v5.2.2` LTS** (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), progressivement porté en **Rust**, intégrant nativement la perception géométrique, sémantique et MCP pour les agents IA.

## Protocole obligatoire à chaque session

1. Lire `PROJECT_STATE.md`, `TASKS.md`, `KNOWN_ISSUES.md`, `NEXT_STEPS.md` et `mapping/progress.json`.
2. Vérifier le dépôt réel (`upstream/blender` commit, build Cargo `cargo test --workspace`).
3. Exécuter la prochaine tâche prioritaire sans casser l'existant.
4. Compiler et tester réellement (`cargo test --workspace`, `cargo run --bin aether -- demo`).
5. Mettre à jour `mapping/features.json` et `mapping/progress.json` (via `python tools/aether_mapper.py`) et la mémoire persistante (`PROJECT_STATE.md`, `TASKS.md`, `FEATURE_PARITY.md`, `CHANGELOG.md`).
6. Ne jamais marquer `PARITY_VERIFIED` sans test différentiel reproductible vs Blender 5.2.2 LTS.
7. Ne jamais présenter `blender_adapter/aether_bridge.py` comme un portage Rust terminé.
8. Ne jamais activer d'exécution arbitraire de scripts Python dans le serveur MCP par défaut.

## Commandes de référence (Windows PowerShell)

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test --workspace
cargo run --bin aether -- demo
cargo run --bin aether -- mcp-stdio
cargo run --bin aether -- mcp-http 127.0.0.1:8787
python tools/introspect_blender.py
python tools/aether_mapper.py
```

## Exécutables locaux

- Blender de référence : `C:\Program Files\Blender Foundation\Blender 5.2\blender.exe` (5.2.2 LTS, hash `d13f752e3b9c`).
- Rust toolchain : `stable-x86_64-pc-windows-gnu` (`rustc 1.100.1`).
- Compilateurs C/C++ présents (non utilisés pour compiler Blender complet encore) : `D:\msys64\ucrt64\bin` (GCC 16.2.0, Clang).
