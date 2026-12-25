"""Check that readers see only complete JSON generations, including on failure."""
import json
from pathlib import Path
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from threading import Event

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT / "tools"))
from aether_mapper import write_json

with tempfile.TemporaryDirectory(dir=ROOT/"tests") as d:
    p = Path(d)/"operators.json"
    old = {"runtime_operators": ["text.new"]*2048}
    new = {"runtime_operators": ["mesh.delete"]*2048}
    write_json(p,old)
    stop,started = Event(),Event()

    def reader():
        count = 0
        while not stop.is_set():
            for attempt in range(11):
                try:
                    generation = p.read_bytes()
                    break
                except PermissionError:
                    if attempt == 10:
                        raise
                    time.sleep(0.005)
            assert json.loads(generation) in (old,new)
            count += 1
            started.set()
        return count

    with ThreadPoolExecutor(1) as pool:
        future = pool.submit(reader)
        try:
            assert started.wait(10)
            for _ in range(10):
                write_json(p,new)
                write_json(p,old)
        finally:
            stop.set()
        print("Consistent reads",future.result())
    try:
        write_json(p,{"incomplete":object()})
    except TypeError:
        pass
    else:
        raise AssertionError("serialization should fail")
    assert json.loads(p.read_bytes()) == old
    assert list(Path(d).iterdir()) == [p]
