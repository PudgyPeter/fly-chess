import sys; sys.path.insert(0, "../app")
import random, numpy as np, chess, chess.engine, core
fly = core.Fly("../app/fly.npz", "/tmp/ck3"); rng = random.Random(int(__import__("sys").argv[1]))
def collect(n):
    data = []
    while len(data) < n:
        b = chess.Board()
        while not b.is_game_over(claim_draw=True) and b.ply() < 80 and len(data) < n:
            fs, ts = [], []
            for m in b.legal_moves:
                b.push(m); fs.append(core.features(b)); ts.append(core.coach(b)); b.pop()
            Z = fly.read(np.array(fs))[0]
            data.append((Z, np.array(ts, np.float32), 1 if b.turn else -1, b.fen()))
            s = (Z @ fly.original) * (1 if b.turn else -1)
            b.push(list(b.legal_moves)[int(s.argmax())] if rng.random() < .5 else rng.choice(list(b.legal_moves)))
    return data
train, test = collect(220), collect(80)
eng = chess.engine.SimpleEngine.popen_uci("/usr/games/stockfish")
sf = []
for Z, t, s, fen in test:
    b = chess.Board(fen); v = []
    for m in b.legal_moves:
        b.push(m); v.append(np.tanh(eng.analyse(b, chess.engine.Limit(depth=8))["score"].white().score(mate_score=3000)/400)); b.pop()
    sf.append(np.array(v))
eng.quit()
def loss(w, b=fly.b):
    a = [];  c = []
    for (Z, t, s, _), v in zip(test, sf):
        i = int((s * (Z @ w + b)).argmax()); a.append((s*v).max() - s*v[i]); c.append((s*t).max() - s*t[i])
    return f"loss vs Stockfish {np.mean(a):.3f}, vs coach {np.mean(c):.3f}"
print("start", loss(fly.original), flush=True)
def nlms(lr, centred, passes=1):
    w, b = fly.original.copy(), fly.b
    for _ in range(passes):
        for Z, t, s, _ in train:
            if centred:      # learn only which move is better than which: compare siblings
                Zc, tc = Z - Z.mean(0), t - t.mean()
                for z, y in zip(Zc, tc): w += lr * (y - z @ w) / (z @ z + 10) * z
            else:
                for z, y in zip(Z, t):
                    st = lr * (y - z @ w - b) / (z @ z + 10); w += st * z; b += st
    return w, b
for p in [1, 3]:
    w, _ = nlms(.1, True, p); print("centred 0.1", p, loss(w), flush=True)
