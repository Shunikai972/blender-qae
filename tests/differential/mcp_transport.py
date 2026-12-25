"""Exercise both real transports of the locally compiled AETHER server."""
import json
import socket
import subprocess
import time
from http.client import HTTPConnection

from live_blender import ROOT


def exercise(http):
    exe = ROOT / "target/debug/aether.exe"
    args = [exe, "mcp-stdio"]
    if http:
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        args = [exe, "mcp-http", f"127.0.0.1:{port}"]
    p = subprocess.Popen(args, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    counter = 0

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
                for _ in range(10):
                    try:
                        conn.connect()
                        break
                    except ConnectionRefusedError:
                        assert p.poll() is None
                        time.sleep(.15)
                conn.request("POST", "/mcp", wire, {"Content-Type": "application/json",
                                                    "Accept": "application/json, text/event-stream"})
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
            data = p.stdout.readline()
        result = json.loads(data)
        assert result["id"] == counter and result["jsonrpc"] == "2.0", result
        return result["result"]

    def tool(name, /, **kwargs):
        response = send("tools/call", name=name, arguments=kwargs)
        assert not response["isError"], response
        assert json.loads(response["content"][0]["text"]) == response["structuredContent"]
        return response["structuredContent"]

    try:
        version = "2025-11-25"
        hello = send("initialize", protocolVersion=version, capabilities={},
                     clientInfo={"name":"wave129", "version":"1"})
        assert hello["protocolVersion"] == version
        send("notifications/initialized", notification=True)
        page = send("tools/list")
        tools = []
        while True:
            tools.extend(t["name"] for t in page["tools"])
            if "nextCursor" not in page:
                break
            assert int(page["nextCursor"]) == len(tools)
            page = send("tools/list", cursor=page["nextCursor"])
        assert len(set(tools)) == len(tools) and {"mesh.create","operator.describe","geometry.get_bounds"} <= set(tools)
        op = "mesh.primitive_cube_add"
        assert op in json.dumps(tool("operator.describe", idname=op))
        tool("mesh.create", name="Test", size=2.5, location=[1,-2,3])
        bounds = tool("geometry.get_bounds", object="Test")["data"]
        scene = send("resources/read", uri="aether://scene/current")["contents"][0]
        objects = json.loads(scene["text"])["objects"]
        assert [o["name"] for o in objects.values()] == ["Test"]
        return dict(tools=len(tools), dimensions=bounds["dimensions_m"], center=bounds["center"])
    finally:
        if p.poll() is None:
            p.terminate()
        p.wait(timeout=10)
        p.stdout.close()
        p.stdin.close()
