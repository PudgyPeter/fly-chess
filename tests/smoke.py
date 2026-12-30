"""Start the installed app and play, learn and save through its web interface."""
import json, os, subprocess, sys, time, urllib.request

folder = sys.argv[1]
proc = subprocess.Popen([os.path.join(folder, "FlyChess.exe")], env={**os.environ, "FLY_NO_BROWSER": "1"})

def call(path, body=None):
    data = None if body is None else json.dumps(body).encode()
    with urllib.request.urlopen("http://127.0.0.1:8765" + path, data, timeout=120) as r:
        return r.read()

try:
    for _ in range(90):
        try:
            call("/status"); break
        except OSError:
            assert proc.poll() is None, "the app exited during start-up"
            time.sleep(1)
    assert b"Fly Chess" in call("/")
    call("/learning", {"on": True})
    reply = json.loads(call("/fly", {"moves": ["e2e4"]}))
    print("fly replied", reply["san"])
    status = json.loads(call("/save", {}))
    assert status["learned"] > 0 and status["checkpoints"], status
    print("PASS", status)
finally:
    subprocess.run(["taskkill", "/F", "/T", "/PID", str(proc.pid)])
