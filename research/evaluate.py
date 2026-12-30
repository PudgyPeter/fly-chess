"""Does practice help? Practise against a random mover, then score on unseen positions and games."""
import sys; sys.path.insert(0, "../app")
import random, sys, numpy as np, chess, core
d = np.load("positions.npz", allow_pickle=False)
T, y = d["F"][11000:], d["y"][11000:]
fly = core.Fly("../app/fly.npz", "/tmp/ck")
ZT, _ = fly.read(T)
def corr(): return np.corrcoef(ZT @ fly.w, y)[0, 1]
def match(n=6):
    fly.learning = False; rng = random.Random(5); sc = []; mates = 0; mat = []
    for g in range(n):
        b = chess.Board(); me = g % 2 == 0
        while not b.is_game_over(claim_draw=True) and b.ply() < 100:
            b.push(fly.move(b)[0] if b.turn == me else rng.choice(list(b.legal_moves)))
        o = b.outcome(claim_draw=True); mates += bool(o and o.winner == me)
        v = sum(core.VALUE[p.piece_type] * (1 if p.color == me else -1) for p in b.piece_map().values()) / 100
        mat.append(v)
    return f"checkmates {mates}/{n}, average material lead {np.mean(mat):.1f}"
print("before", round(corr(), 3), match(), flush=True)
# collect one fixed set of practice data, then compare learning rates on it
rng = random.Random(1); data = []; fly.learning = False
while sum(len(z) for z, _ in data) < 4000:
    b = chess.Board()
    while not b.is_game_over(claim_draw=True) and b.ply() < 80 and sum(len(z) for z, _ in data) < 4000:
        fs, ts = [], []
        for m in b.legal_moves:
            b.push(m); fs.append(core.features(b)); ts.append(core.coach(b)); b.pop()
        data.append((fly.read(np.array(fs))[0], ts))
        b.push(rng.choice(list(b.legal_moves)) if rng.random() < .5 else fly.move(b)[0])
fly.unsaved = -10**9
for lr in [.02, .1, .5]:
    fly.reset(); fly.unsaved = -10**9; core.LR = lr
    out = []
    for i, (z, t) in enumerate(data):
        fly.learn(z, t)
        if i % (len(data) // 3) == 0: out.append(round(corr(), 3))
    print("lr", lr, out, "final", round(corr(), 3), match(), flush=True)
