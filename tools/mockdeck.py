"""Minimal stand-in for the Stream Deck application, for testing plugins.

Starts a WebSocket server, launches a plugin executable the way Stream Deck does,
sends it a scripted list of events and records everything it sends back.

    python tools/mockdeck.py SCENARIO.json OUTDIR -- program [args...]

Scenario: {"keys": [{"context","action","settings"}], "steps": [...], "language": "cs"}
Steps: {"wait": s} | {"down": ctx} | {"up": ctx} | {"send": {raw event}} | {"mem": label}
Every setImage is stored in OUTDIR as <context>-<n>.<ext>; the message log is log.jsonl.
"""
import base64
import hashlib
import json
import os
import re
import socket
import struct
import subprocess
import sys
import threading
import time
import urllib.parse


class Peer:
    def __init__(self, sock):
        self.sock, self.buf, self.lock = sock, b"", threading.Lock()
        while b"\r\n\r\n" not in self.buf:
            self.buf += sock.recv(4096)
        head, self.buf = self.buf.split(b"\r\n\r\n", 1)
        key = re.search(rb"(?i)sec-websocket-key:\s*(\S+)", head).group(1)
        accept = base64.b64encode(hashlib.sha1(key + b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest())
        sock.sendall(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n"
                     b"Connection: Upgrade\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n")

    def _take(self, n):
        while len(self.buf) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise EOFError
            self.buf += chunk
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

    def recv(self):
        data = b""
        while True:
            a, b = self._take(2)
            n = b & 127
            if n == 126:
                n = struct.unpack(">H", self._take(2))[0]
            elif n == 127:
                n = struct.unpack(">Q", self._take(8))[0]
            mask = self._take(4) if b & 128 else None
            body = self._take(n)
            if mask:
                pad = (mask * (n // 4 + 1))[:n]
                body = (int.from_bytes(body, "big") ^ int.from_bytes(pad, "big")).to_bytes(n, "big") if n else b""
            op = a & 15
            if op == 8:
                raise EOFError
            if op == 9:
                self._frame(10, body)
                continue
            if op == 10:
                continue
            data += body
            if a & 128:
                return json.loads(data)

    def _frame(self, op, body):
        n = len(body)
        head = bytes([128 | op]) + (bytes([n]) if n < 126 else struct.pack(">BH", 126, n) if n < 65536
                                    else struct.pack(">BQ", 127, n))
        with self.lock:
            self.sock.sendall(head + body)

    def send(self, obj):
        self._frame(1, json.dumps(obj).encode())


def private_mb(pid):
    out = subprocess.run(["powershell", "-NoProfile", "-Command",
                          f"$p=Get-Process -Id {pid}; '{{0}} {{1}} {{2}}' -f [int]($p.PrivateMemorySize64/1KB),"
                          f"[int]($p.WorkingSet64/1KB),[int]($p.TotalProcessorTime.TotalMilliseconds)"],
                         capture_output=True, text=True).stdout.split()
    return dict(zip(("private_kb", "ws_kb", "cpu_ms"), map(int, out)))


def main():
    sep = sys.argv.index("--")
    scenario = json.load(open(sys.argv[1], encoding="utf-8"))
    out, cmd = os.path.abspath(sys.argv[2]), sys.argv[sep + 1:]
    os.makedirs(out, exist_ok=True)
    srv = socket.create_server(("127.0.0.1", 0))
    port = srv.getsockname()[1]
    info = {
        "application": {"font": "Segoe UI", "language": scenario.get("language", "en"), "platform": "windows",
                        "platformVersion": "10.0.26300", "version": "7.1.0.0"},
        "colors": {}, "devicePixelRatio": 2,
        "devices": [{"id": "MOCK", "name": "Mock", "size": {"columns": 5, "rows": 3}, "type": 0}],
        "plugin": {"uuid": "mock", "version": "1.0.0"},
    }
    cwd = scenario.get("cwd") or os.path.dirname(os.path.abspath(cmd[0]))
    proc = subprocess.Popen(cmd + ["-port", str(port), "-pluginUUID", "MOCKUUID", "-registerEvent",
                                   "registerPlugin", "-info", json.dumps(info)], cwd=cwd,
                            stdout=open(os.path.join(out, "stdout.txt"), "wb"), stderr=subprocess.STDOUT)
    srv.settimeout(15)
    log = open(os.path.join(out, "log.jsonl"), "w", encoding="utf-8")
    settings = {k["context"]: k.get("settings", {}) for k in scenario["keys"]}
    keys = {k["context"]: k for k in scenario["keys"]}
    counts, t0 = {}, time.time()
    try:
        peer = Peer(srv.accept()[0])
        print("register:", peer.recv())

        def event(name, ctx, **extra):
            k = keys[ctx]
            pay = {"settings": settings[ctx], "coordinates": {"column": list(keys).index(ctx) % 5, "row": 0},
                   "controller": "Keypad", "isInMultiAction": False, "state": 0, "resources": {}}
            pay.update(extra)
            peer.send({"event": name, "action": k["action"], "context": ctx, "device": "MOCK", "payload": pay})

        def reader():
            try:
                while True:
                    m = peer.recv()
                    ev, ctx = m.get("event"), m.get("context")
                    if ev == "setImage":
                        img = (m.get("payload") or {}).get("image") or ""
                        n = counts[ctx] = counts.get(ctx, 0) + 1
                        name = f"{ctx}-{n:04d}"
                        head, _, body = img.partition(",")
                        ext = "svg" if "svg" in head else "png"
                        if img:
                            data = base64.b64decode(body) if "base64" in head else urllib.parse.unquote(body).encode()
                            open(os.path.join(out, f"{name}.{ext}"), "wb").write(data)
                        m["payload"]["image"] = f"<{name}.{ext} {len(img)}>"
                    elif ev == "setSettings":
                        settings[ctx] = m["payload"]
                    elif ev == "getSettings":
                        event("didReceiveSettings", ctx)
                    elif ev == "getGlobalSettings":
                        peer.send({"event": "didReceiveGlobalSettings", "payload": {"settings": scenario.get("global", {})}})
                    m["t"] = round(time.time() - t0, 3)
                    log.write(json.dumps(m, ensure_ascii=False) + "\n")
                    log.flush()
            except (EOFError, OSError):
                pass

        threading.Thread(target=reader, daemon=True).start()
        peer.send({"event": "deviceDidConnect", "device": "MOCK", "deviceInfo": info["devices"][0]})
        for ctx in keys:
            event("willAppear", ctx)
        for s in scenario["steps"]:
            if "wait" in s:
                time.sleep(s["wait"])
            if "down" in s:
                event("keyDown", s["down"])
            if "up" in s:
                event("keyUp", s["up"])
            if "hide" in s:
                event("willDisappear", s["hide"])
            if "send" in s:
                peer.send(s["send"])
            if "mem" in s:
                print(s["mem"], private_mb(proc.pid))
        print("images:", counts, "exit code while running:", proc.poll())
    finally:
        proc.terminate()


if __name__ == "__main__":
    main()
