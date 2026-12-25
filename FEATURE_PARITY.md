# Parité fonctionnelle — AETHER

> Vague 166 · Cargo **`193/193`** défaut · **`208/208`** `--all-features` propre (`target/clean_verify`, `0` avertissement) · **`471/471`** contrôles cumulés dans **`80`** rapports (`0` échec) · **`160/200`** critères `PARITY_VERIFIED` (`80 %`) · `40` `TESTED` · `0` `BLOCKED`.

- **Référence Blender verrouillée** : `v5.2.2` LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`).
- **Opérateurs** : **`2 439 / 2 499` routés (`97,6 %`)**, **`2 201` natifs (`88,1 %` : `2 176 IMPLEMENTED_AND_TESTED` + `25 IMPLEMENTED_SANDBOXED_BPY`)**, **`65/77` modules entièrement routés**, **`238` refus explicites**, **`60` non routés**, **`0` non vérifié** (`wave83_routes` **`2/2 PASS`**).
- **Nœuds** : `544 real_compute + 20 explicit_context_compute` (`564/564`).
- **Modificateurs** : **`83/83` (`100 %`) `PARITY_VERIFIED`** · **RNA** : **`4 012`** structs / **`76 856`** propriétés typées.
- **Sous-systèmes `TESTED`** : **`34/34`** décomposés et liés à des rapports différentiels réels ; `6` contrats propres à AETHER maintenus `TESTED`.
- **Nouvelles validations** : [W161](docs/VALIDATION_WAVE161.md) (Cycles `Sheen` `2.90e-6`, `Toon` `4.77e-8`, `Toon grazing` `0.0`, `Anisotropic` `UV_MAP` `0.0585`, `Hair` `0.0107`, `Burley SSS` `2.93e-7`, `6/6`), [W162](docs/VALIDATION_WAVE162.md) (`48` ops, `.knots` synthétique, `ref_smoke_522.vdb` Blosc1 `HalfFloat`), [W163](docs/VALIDATION_WAVE163.md) (`42` ops, `audit_operators.py`).
- **Non déclaré à 100 % absolu** : `238` opérateurs modaux/GUI/XR/vidéo refusés, `60` identifiants OS/réseau/marketplace/eyedroppers non routés, `RANDOM_WALK` SSS / MIS multi-rebonds Cycles, volumétrie/débruitage temporel EEVEE Next UI live, Blosc2/OpenVDB v3.
