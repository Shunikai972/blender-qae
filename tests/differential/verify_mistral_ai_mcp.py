"""Verify native AETHER MCP semantics over STDIO and loopback HTTP."""
import hashlib, json, math, queue, socket, subprocess, threading, time, traceback
from http.client import HTTPConnection
from live_blender import ROOT

BUILD = ["cargo", "build", "--locked", "--offline", "-j1", "--target-dir", "target/mistral_supervisor/build", "-p", "aether_cli", "--bin", "aether"]


def exercise(exe, http):
    port = None
    if http:
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        args = [str(exe), "mcp-http", f"127.0.0.1:{port}"]
    else:
        args = [str(exe), "mcp-stdio"]
    p = subprocess.Popen(args, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    counter = 0
    evidence, errors, lines = [], [], queue.Queue()

    def drain(stream):
        while stream.read(4096):
            pass

    threading.Thread(target=drain, args=(p.stderr,), daemon=True).start()
    if http:
        threading.Thread(target=drain, args=(p.stdout,), daemon=True).start()
    if not http:
        def reader():
            while True:
                line = p.stdout.readline()
                if not line:
                    lines.put(None)
                    return
                lines.put(line)
        threading.Thread(target=reader, daemon=True).start()

    def send(method, notification=False, **params):
        nonlocal counter
        counter += 1
        msg = dict(jsonrpc="2.0", method=method, params=params)
        if not notification:
            msg["id"] = counter
        wire = json.dumps(msg).encode()
        if http:
            conn = HTTPConnection("127.0.0.1", port, timeout=10)
            try:
                for _ in range(30):
                    try:
                        conn.connect()
                        break
                    except ConnectionRefusedError:
                        assert p.poll() is None
                        time.sleep(.15)
                conn.request("POST", "/mcp", wire, {"Content-Type": "application/json", "Accept": "application/json, text/event-stream"})
                resp = conn.getresponse()
                data = resp.read()
                if notification:
                    assert resp.status == 202 and not data
                    return
                assert resp.status == 200
            finally:
                conn.close()
        else:
            p.stdin.write(wire + b"\n")
            p.stdin.flush()
            if notification:
                return
            try:
                data = lines.get(timeout=10)
            except queue.Empty:
                raise TimeoutError("STDIO reader watchdog")
            assert data is not None, "STDIO EOF"
        raw = json.loads(data)
        evidence.append({"method": method, "raw": raw})
        assert raw["id"] == counter and raw["jsonrpc"] == "2.0", raw
        return raw["result"]

    def call(name, /, **kwargs):
        response = send("tools/call", name=name, arguments=kwargs)
        if not response.get("isError"):
            assert json.loads(response["content"][0]["text"]) == response["structuredContent"]
        return response

    def ok(name, /, **kwargs):
        response = call(name, **kwargs)
        assert not response["isError"], response
        return response["structuredContent"]

    def scene():
        return ok("scene.inspect")["data"]

    def objects(data):
        value = data["objects"]
        return list(value.values()) if isinstance(value, dict) else list(value)

    def object_ids(data):
        return sorted((o["name"], o.get("id", o.get("object_id"))) for o in objects(data))

    try:
        hello = send("initialize", protocolVersion="2025-11-25", capabilities={}, clientInfo={"name": "mistral_ai_mcp", "version": "1"})
        assert hello["protocolVersion"] == "2025-11-25"
        send("notifications/initialized", notification=True)
        ok("mesh.create", name="Outer", size=4, location=[0, 0, 0])
        ok("mesh.create", name="Inner", size=1, location=[0, 0, 0])
        data = scene()
        current = objects(data)
        assert len(current) == 2
        ids = {o["name"]: o.get("id", o.get("object_id")) for o in current}
        assert all(value is not None for value in ids.values())
        relations = [r for r in data["semantic_relations"] if r.get("relation") == "inside"]
        assert len(relations) == 1
        relation = relations[0]
        assert relation["from_name"] == "Inner" and relation["to_name"] == "Outer"
        assert f"obj:{relation['from']}" == ids["Inner"]
        assert f"obj:{relation['to']}" == ids["Outer"]
        assert relation["provenance"] == "mathematically_inferred" and relation["confidence"] == 1.0
        assert "strict convex half-space proof" in str(relation["evidence"])
        repeated = scene()
        assert object_ids(repeated) == object_ids(data)
        repeated_inside = [r for r in repeated["semantic_relations"] if r.get("relation") == "inside"]
        assert len(repeated_inside) == 1
        assert repeated_inside[0]["from"] == relation["from"] and repeated_inside[0]["to"] == relation["to"]
        ok("mesh.transform", name="Inner", location=[5, 0, 0])
        moved = scene()
        assert not any(r.get("relation") == "inside" for r in moved["semantic_relations"])
        query_name = '\u6771\u4eac"\\query'
        ok("mesh.create", name=query_name, size=2, location=[0, 20, 0])
        quoted = json.dumps(query_name, ensure_ascii=False)

        def mesh_for_stage(size, location):
            return [[location[0] + x * size / 2, location[1] + y * size / 2, location[2] + z * size / 2] for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)]

        world = mesh_for_stage(2, [0, 20, 0])
        assert sum(v[0] > .5 and v[2] >= -1 for v in world) == 4
        selected = ok("geometry.query", query=f"SELECT vertices FROM {quoted} WHERE x > +.5 AND z >= -1e+0")
        assert {"parsed", "result"} <= set(selected)
        assert selected["result"]["matched_count"] == 4
        assert selected["result"]["object"] == query_name
        volume = ok("geometry.query", query=f"MEASURE volume OF {quoted}")["result"]["data"]
        assert math.isclose(abs(volume["signed_volume_m3"]), 8.0, rel_tol=0, abs_tol=1e-9)
        assert volume["dimensions_m"] == [2, 2, 2]
        assert all(math.isfinite(float(v)) for v in [volume["signed_volume_m3"], *volume["dimensions_m"]])
        before = scene()
        before_objects = object_ids(before)
        assert len(before_objects) == 3
        for query in (f"SELECT vertices FROM {quoted} WHERE x = 1e+", "MEASURE volume OF Outer; DROP ..."):
            response = call("geometry.query", query=query)
            assert response["isError"] is True, response
            after = scene()
            after_objects = object_ids(after)
            assert after_objects == before_objects and len(after_objects) == 3
            assert not any(r.get("relation") == "inside" for r in after["semantic_relations"])
        return {"evidence": evidence, "errors": errors}
    except Exception:
        errors.append(traceback.format_exc())
        return {"evidence": evidence, "errors": errors}
    finally:
        if p.poll() is None:
            p.terminate()
        try:
            p.wait(timeout=10)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait(timeout=10)
        for stream in (p.stdin, p.stdout, p.stderr):
            if stream:
                stream.close()


def main():
    path = ROOT / "mapping/mistral_ai_mcp_parity_report.json"
    path.parent.mkdir(parents=True, exist_ok=True)

    def write_report(report):
        if path.exists():
            backup = path.with_name(path.stem + ".previous_" + str(time.time_ns()) + path.suffix)
            backup.write_bytes(path.read_bytes())
        path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    try:
        build = subprocess.run(BUILD, cwd=ROOT, check=False, timeout=1800, capture_output=True, text=True)
    except subprocess.TimeoutExpired as exc:
        stderr = exc.stderr or ""
        if isinstance(stderr, bytes):
            stderr = stderr.decode(errors="replace")
        write_report({
            "scope": "native-only AI MCP; no Blender differential claim",
            "blender_differential": False,
            "build_command": BUILD,
            "build_exit": None,
            "build_stderr": stderr,
            "errors": ["build timed out after 1800 s"],
        })
        raise
    if build.returncode != 0:
        write_report({
            "scope": "native-only AI MCP; no Blender differential claim",
            "blender_differential": False,
            "build_command": BUILD,
            "build_exit": build.returncode,
            "build_stderr": build.stderr,
            "errors": [f"build failed with exit {build.returncode}"],
        })
        raise RuntimeError(f"build failed with exit {build.returncode}: {build.stderr}")
    exe = ROOT / "target/mistral_supervisor/build/debug/aether"
    if not exe.exists():
        exe = exe.with_name("aether.exe")
    with exe.open("rb") as stream:
        executable_sha256 = hashlib.file_digest(stream, "sha256").hexdigest()
    report = {"scope": "native-only AI MCP; no Blender differential claim", "blender_differential": False, "build_command": BUILD, "executable": str(exe.relative_to(ROOT)), "executable_sha256": executable_sha256, "build_exit": build.returncode, "build_stdout": build.stdout, "build_stderr": build.stderr, "transports": {}, "errors": []}
    for label, http in (("stdio", False), ("http", True)):
        try:
            report["transports"][label] = exercise(exe, http)
        except Exception:
            report["transports"][label] = {"evidence": [], "errors": [traceback.format_exc()]}
        report["errors"].extend({"transport": label, "error": error} for error in report["transports"][label]["errors"])
    write_report(report)
    assert not report["errors"], report["errors"]


if __name__ == "__main__":
    main()
