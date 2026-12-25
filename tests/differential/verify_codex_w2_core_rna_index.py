"""Native RNA direct lookup benchmark: original linear predicate vs warmed index.
No Blender speed inference. Cold index initialization reported separately."""
import pathlib,subprocess,re,statistics,json,hashlib
ROOT=pathlib.Path(__file__).resolve().parents[2]
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_rna_index.exe"
p=subprocess.run([str(EXE)],cwd=ROOT,capture_output=True,encoding="utf-8",check=True)
trials=[]
for m in re.finditer(r"linear_ms=([0-9.]+),indexed_ms=([0-9.]+),queries=(\d+)",p.stdout):
    trials.append(dict(linear_ms=float(m[1]),indexed_ms=float(m[2]),queries=int(m[3])))
assert len(trials)==3 and all(t['queries']==771 for t in trials)
cold=float(re.search(r"cold_index_plus_257_queries_ms=([0-9.]+)",p.stdout)[1])
ratio=statistics.median(t['linear_ms'] for t in trials)/statistics.median(t['indexed_ms'] for t in trials)
report=dict(scope="same native registry, original linear predicate vs warmed index, debug build, not Blender performance",properties=76856,structs=4012,query_count_each_trial=771,cold_index_plus_257_queries_ms=cold,trials=trials,median_ratio=ratio,binary_sha256=hashlib.sha256(EXE.read_bytes()).hexdigest())
(ROOT/"mapping/codex_w2_core_rna_index_report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
print("RNA lookup median ratio",ratio,"cold index+257 queries",cold,"ms; no Blender comparison")
