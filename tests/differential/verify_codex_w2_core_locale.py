"""Compare native GNU plural header evaluation/lookup to Python gettext on
actual translation catalogs shipped with Blender 5.2.2 LTS."""
import gettext,json,pathlib,subprocess,struct
ROOT=pathlib.Path(__file__).resolve().parents[2]
LANGS=pathlib.Path(r"C:\Program Files\Blender Foundation\Blender 5.2\5.2\datafiles\locale")
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_locale.exe"
counts=[0,1,2,3,4,5,10,11,12,20,21,22,25,99,100,101,102,1001,1000000]
messages=["Object Mode","Edit Mode","Mesh","Modifier","Render","Object","Material","No matching message x_99"]
langs=["fr","de","ru","pl","ar","ja","zh_HANS","cs","uk","sl"]
paths=[];ref={}
# A generated metadata-only catalog with plural translations checks string selection.
# Blender installed catalogs are real lookup/header fixtures; no claim that its UI calls ngettext.
synthetic=ROOT/"target/codex_w2_core/locale_fixture/synthetic/LC_MESSAGES/blender.mo"
synthetic.parent.mkdir(parents=True,exist_ok=True)
entries={b"":b"Content-Type: text/plain; charset=UTF-8\nPlural-Forms: nplurals=3; plural=n==1 ? 0 : n==2 ? 1 : 2;\n", b"apple\0apples":b"one\0two\0many", b"fruit\x04apple\0apples":b"fruit-one\0fruit-two\0fruit-many"}
keys=sorted(entries);n=len(keys);orig=28;trans=orig+8*n;data=trans+8*n
buf=bytearray(struct.pack("<7I",0x950412de,0,n,orig,trans,0,0)+bytes(16*n))
for i,key in enumerate(keys):
    struct.pack_into("<2I",buf,orig+8*i,len(key),len(buf));buf.extend(key+b"\0")
    val=entries[key];struct.pack_into("<2I",buf,trans+8*i,len(val),len(buf));buf.extend(val+b"\0")
synthetic.write_bytes(buf)
for lang in [*langs,"synthetic"]:
    p=synthetic if lang=="synthetic" else LANGS/lang/"LC_MESSAGES"/"blender.mo"
    if not p.exists():continue
    with p.open("rb") as f:g=gettext.GNUTranslations(f)
    paths.append(str(p));ref[lang]={"indices":[g.plural(n) for n in counts],"lookup":[g.gettext(m) for m in messages],"singular_plural":[g.ngettext("apple","apples",n) for n in counts],"context_plural":[g.npgettext("fruit","apple","apples",n) for n in counts]}
assert len(paths)>=8
native=json.loads(subprocess.run([str(EXE),*paths],cwd=ROOT,text=True,encoding="utf-8",capture_output=True,check=True).stdout)
assert set(native)==set(ref)
checks=[]
for lang,groups in ref.items():
    for key,expected in groups.items():
        actual=native[lang][key]
        checks.append(dict(id=f"{lang}.{key}",expected=expected,actual=actual,status="EXACT_MATCH" if actual==expected else "FAILED"))
report=dict(reference="Python GNUTranslations over installed Blender 5.2.2 .mo catalogs (not Blender UI)",counts=counts,messages=messages,checks=checks,passed=sum(c["status"]=="EXACT_MATCH" for c in checks),failed=sum(c["status"]!="EXACT_MATCH" for c in checks))
(ROOT/"mapping/codex_w2_core_locale_report.json").write_text(json.dumps(report,indent=2,ensure_ascii=False),encoding="utf-8")
print(report["passed"],"/",len(checks),"language groups;",len(paths),"catalogs")
raise SystemExit(bool(report["failed"]))
