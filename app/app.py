"""Fly Chess: local web app. Nothing leaves your computer."""
import json, os, random, sys, threading, time, webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import chess, core

PORT = 8765
HOME = os.path.dirname(HERE) if os.path.basename(HERE) == "app" else HERE
print("Waking the fly...", flush=True)
fly = core.Fly(os.path.join(HERE, "fly.npz"), os.path.join(HOME, "checkpoints"))
practising = threading.Event()

def practise():
    """The fly plays a mover that is half random, half itself, and learns from every move it weighs up."""
    rng = random.Random()
    while practising.is_set():
        b, me = chess.Board(), rng.random() < .5
        while practising.is_set() and fly.learning and not b.is_game_over(claim_draw=True) and b.ply() < 100:
            m = fly.move(b)[0] if b.turn == me or rng.random() < .5 else rng.choice(list(b.legal_moves))
            b.push(m); time.sleep(.05)
        if practising.is_set() and fly.learning:
            with fly.lock: fly.games += 1
        else:
            practising.clear()

def status():
    return dict(learning=fly.learning, practising=practising.is_set(), learned=fly.learned,
                games=fly.games, checkpoints=fly.checkpoints())

def state(b, **extra):
    o = b.outcome(claim_draw=True)
    return dict(fen=b.board_fen(), turn=b.turn, legal=[m.uci() for m in b.legal_moves],
                over=f"{o.result()} by {o.termination.name.replace('_', ' ').lower()}" if o else None, **extra)

class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def local(self):      # refuse requests that other web sites try to make to this app
        ok = self.headers.get("Host") == f"127.0.0.1:{PORT}" and self.headers.get("Origin") in (None, f"http://127.0.0.1:{PORT}")
        if not ok: self.send_error(403)
        return ok
    def reply(self, data, kind="application/json"):
        body = (data if isinstance(data, str) else json.dumps(data)).encode()
        self.send_response(200); self.send_header("Content-Type", kind + "; charset=utf-8")
        self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        if not self.local(): return
        if self.path == "/": self.reply(open(os.path.join(HERE, "index.html"), encoding="utf-8").read(), "text/html")
        elif self.path == "/dots": self.reply(fly.dots.round(4).tolist())
        elif self.path == "/status": self.reply(status())
        else: self.send_error(404)
    def do_POST(self):
        if not self.local(): return
        req = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if self.path in ("/state", "/fly"):
            b = chess.Board()
            for u in req["moves"]: b.push_uci(u)
            if self.path == "/fly" and not b.is_game_over(claim_draw=True):
                m, act, value = fly.move(b); san = b.san(m); b.push(m)
                self.reply(state(b, move=m.uci(), san=san, value=value, activity=act.round(2).tolist()))
            else: self.reply(state(b))
            return
        if self.path == "/learning":
            fly.learning = bool(req["on"])
            if not fly.learning: practising.clear()
        elif self.path == "/practise":
            if req["on"] and not practising.is_set():
                fly.learning = True; practising.set(); threading.Thread(target=practise, daemon=True).start()
            elif not req["on"]: practising.clear()
        elif self.path == "/save": fly.save()
        elif self.path == "/load": practising.clear(); fly.load(req["name"])
        elif self.path == "/reset": practising.clear(); fly.reset()
        else: return self.send_error(404)
        self.reply(status())

if __name__ == "__main__":
    url = f"http://127.0.0.1:{PORT}"
    try: srv = ThreadingHTTPServer(("127.0.0.1", PORT), Handler)
    except OSError:
        print("Fly Chess already seems to be running."); webbrowser.open(url); sys.exit()
    print(f"Fly Chess is running at {url}\nClose this window to quit.", flush=True)
    if "--no-browser" not in sys.argv and not os.environ.get("FLY_NO_BROWSER"): webbrowser.open(url)
    try: srv.serve_forever()
    finally:
        if fly.unsaved: fly.save("auto")
