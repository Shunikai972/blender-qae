# Validation — Vague 265 (`aether_rigging` — évaluateur de drivers sûr `BLI_expr_pylike_eval`)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), zéro `eval`, zéro dépendance `serde_json` ajoutée.

## Implémentation (`crates/aether_rigging/src/constraints.rs`)
- Extension de `eval_driver_expr` alignée sur `upstream/blender/source/blender/blenlib/intern/expr_pylike_eval.cc` :
  - Constantes `pi`, `e`, `tau`, `True`, `False`, notation scientifique (`1e-2`, `2.5E+1`).
  - Opérateurs `+`, `-`, `*`, `/`, `//`, `%`, `**` (associatif à droite), comparaisons chaînées (`0 < x < 1`), `and`/`or`/`not`, ternaire `a if cond else b` (court-circuit sur branche `else`).
  - Fonctions `min`/`max` variadiques, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `abs`/`fabs`, `floor`, `ceil`, `trunc`/`int`, `round`, `sqrt`, `exp`, `log` (1 ou 2 args), `pow`, `fmod`, `radians`, `degrees`, `clamp`, `lerp`, `smoothstep`.
  - Gardes de sécurité : limite 8 192 octets, profondeur max 64, rejet des expressions arbitraires (`__import__(...)`), rejet de division par zéro et valeurs non finies.
  - Limite connue : dans un ternaire `a if cond else b`, la branche `a` est encore évaluée avant de tester `cond` (à refactorer en parseur AST / 2 passes si un driver place `1/x` dans la branche `if`).

## Fichiers ajoutés
- `crates/aether_rigging/examples/wave265_drivers.rs`
- `tests/differential/verify_wave265.py`
- `mapping/wave265_parity_report.json`

## Vérification
- `cargo test -p aether_rigging --lib --offline --quiet` : **EXIT 0** — **2/2 PASS**.
- `python tests/differential/verify_wave265.py` : **EXIT 0** — **11/11 PASS, 0 FAIL** (`tol = 1e-6`, incluant rejet explicite de `__import__('os').system(...)` et division par zéro).
