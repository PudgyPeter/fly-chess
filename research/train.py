import numpy as np, sys, brain

def ridge(X, y, ntr, nva):
    """Fit on the first ntr rows, pick regularisation on the next nva. Returns weights, mean, scale."""
    mu, sd = X[:ntr].mean(0), X[:ntr].std(0)
    sd = np.where(sd < 1e-4, np.inf, sd)            # ignore silent neurons
    Z = (X - mu) / sd
    A = Z[:ntr].T.astype(np.float64) @ Z[:ntr]; c = Z[:ntr].T @ (y[:ntr] - y[:ntr].mean())
    best = None
    for lam in [3, 10, 30, 100, 300, 1000, 3000, 10000, 30000]:
        w = np.linalg.solve(A + lam * np.eye(len(c)), c)
        err = np.mean((Z[ntr:ntr+nva] @ w + y[:ntr].mean() - y[ntr:ntr+nva]) ** 2)
        if best is None or err < best[0]: best = (err, w, lam)
    return best[1], mu, sd, y[:ntr].mean()

def score(X, y, model, lo):
    w, mu, sd, b = model
    p = (X[lo:] - mu) / sd @ w + b
    return np.corrcoef(p, y[lo:])[0, 1]

if __name__ == "__main__":
    d = np.load("positions.npz"); F, y = d["F"], d["y"]
    name = sys.argv[1]
    if name == "sweep":
        for g in [2.0, 4.0, 8.0, 16.0]:
            brain.GAIN = g
            X = brain.FlyBrain().run(F[:2000])
            m = ridge(X, y[:2000], 1400, 300)
            print(g, "val r", score(X, y[:2000], m, 1700), flush=True)
    else:
        brain.GAIN = float(sys.argv[2])
        X = F if name == "nobrain" else brain.FlyBrain(shuffle=name == "shuffled").run(F)
        m = ridge(X, y, 10000, 1000)                 # last 1000 positions are never used for fitting
        np.savez(f"model_{name}.npz", w=m[0], mu=m[1], sd=m[2], b=m[3], gain=brain.GAIN)
        print(name, "held-out correlation with Stockfish:", round(score(X, y, m, 11000), 3))
