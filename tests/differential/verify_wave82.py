"""Replay the same edits on a Blender Text datablock and a session-local Rust buffer."""
import json
import subprocess
from live_blender import ROOT, live, report

ops = [
    ["text.new", {}],
    ["text.insert", {"text":"alpha\nbeta"}],
    ["text.duplicate_line", {}],
    ["text.jump", {"line":1}],
    ["text.select_line", {}],
    ["text.insert", {"text":"café"}],
    ["text.delete", {"type":"PREVIOUS_CHARACTER"}],
    ["text.select_all", {}],
    ["text.insert", {"text":"fin"}],
]
rust = json.loads(subprocess.check_output(
    ["cargo","run","--quiet","-p","aether_mcp","--example","wave82","--",json.dumps(ops)], cwd=ROOT))
bl = live(f"ops={ops!r}\n"+"""
area=next(a for a in bpy.context.screen.areas if a.type=='VIEW_3D')
area.type='TEXT_EDITOR'
region=next(r for r in area.regions if r.type=='WINDOW')
states=[]
with bpy.context.temp_override(area=area,region=region):
    for name,args in ops:
        result=getattr(bpy.ops.text,name.split('.')[1])(**args)
        assert 'FINISHED' in result, (name,result)
        states.append(area.spaces.active.text.as_string())
print('RESULT:'+json.dumps(states))
""")
report(82,{"text_buffer_edits": (rust==bl and len(bl)==len(ops) and bl[-1]=="fin",
                                    dict(rust=rust,blender=bl))})
