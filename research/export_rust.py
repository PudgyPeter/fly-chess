"""Writes data/fly.bin (brain + trained decoder) and tests/reference.txt for the Rust app."""
import sys, numpy as np, chess
sys.path.insert(0, "research"); import core
d = np.load("research/fly.npz"); n = len(d["Wp"]) - 1; nnz = len(d["Wd"])
rows = np.repeat(np.arange(n), np.diff(d["Pp"]))
with open("data/fly.bin", "wb") as f:
    def u(a): f.write(np.asarray(a, np.uint32).tobytes())
    def fl(a): f.write(np.asarray(a, np.float32).tobytes())
    u([n, nnz, len(rows), len(d["out"]), len(d["show"])])
    u(d["Wp"]); u(d["Wi"]); fl(d["Wd"]); u(rows); u(d["Pi"]); fl(d["Pd"]); u(d["out"]); u(d["show"]); fl(d["dots"])
    fl(d["w"]); fl(d["mu"]); fl(np.where(np.isfinite(d["sd"]), d["sd"], 0)); fl([d["b"]])
fly = core.Fly("research/fly.npz", "/tmp/ref")
b = chess.Board(); b.push_san("e4"); out = []
ms = list(b.legal_moves); F = []
for m in ms:
    b.push(m); F.append(core.features(b)); b.pop()
v = fly.read(np.array(F))[0] @ fly.w + fly.b_now
open("tests/reference.txt", "w").write("".join(f"{m.uci()} {x:.6f}\n" for m, x in zip(ms, v)))
