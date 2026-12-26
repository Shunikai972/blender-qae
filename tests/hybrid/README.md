# Official Blender perception regressions

Run at the repo root. These scripts generate only synthetic fixtures under the ignored `target/` and `tests/ref_cube_522.blend`. Use Blender 5.2.2 LTS. The direct scripts test real Cycles AOVs and curve candidates; the MCP scripts use both STDIO and loopback HTTP. They may take minutes.

```powershell
cargo build --locked --bin aether
$blender = 'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --threads 2 --python tests/hybrid/prepare_cube.py
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --threads 2 --python tests/hybrid/hybrid_hair_surface_probe.py
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --threads 2 --python tests/hybrid/hybrid_shader_probe_test.py
python tests/hybrid/hybrid_mcp_surface_test.py
python tests/hybrid/hybrid_mcp_hair_surface_test.py
python tests/hybrid/hybrid_mcp_hair_loop_test.py
python tests/hybrid/hybrid_mcp_shader_probe_test.py
```

Optional `AETHER_EXE` selects an already built matching executable. These tests are synthetic and do not establish renderer-wide source ID persistence or artistic quality.
