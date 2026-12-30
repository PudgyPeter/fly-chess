"""The fly: fixed connectome, a learnable readout, a small coach, and checkpoints."""
import os, re, time, threading
import numpy as np, scipy.sparse as sp, chess

STEPS, LEAK = 10, 0.5
LR = 0.1
VALUE = {1: 100, 2: 320, 3: 330, 4: 500, 5: 900, 6: 0}

def features(board):
    f = np.zeros(769, np.float32)
    for sq, p in board.piece_map().items():
        f[((p.piece_type - 1) + (0 if p.color else 6)) * 64 + sq] = 1
    f[768] = float(board.turn)
    return f

def _static(b):
    s = 0
    for sq, p in b.piece_map().items():
        centre = 7 - abs(chess.square_file(sq) - 3.5) - abs(chess.square_rank(sq) - 3.5)
        v = VALUE[p.piece_type] + (0 if p.piece_type == 6 else 4 * centre)
        s += v if p.color == b.turn else -v
    return s

def _quiet(b, alpha, beta, depth=6):
    """Score for the side to move, after playing out captures."""
    if b.is_checkmate(): return -3000
    best = _static(b)
    if best >= beta or depth == 0: return best
    alpha = max(alpha, best)
    for m in sorted(b.generate_legal_captures(), key=lambda m: -VALUE.get(b.piece_type_at(m.to_square) or 1, 0)):
        b.push(m); s = -_quiet(b, -beta, -alpha, depth - 1); b.pop()
        if s > best: best = s
        alpha = max(alpha, s)
        if alpha >= beta: break
    return best

def coach(board):
    """Teacher's opinion from White's side, in the range -1..1. Counts material and captures only."""
    if board.is_stalemate() or board.is_insufficient_material() or board.can_claim_draw(): return 0.0
    s = _quiet(board, -10000, 10000)
    return float(np.tanh((s if board.turn else -s) / 400))

class Fly:
    def __init__(self, path, folder):
        d = np.load(path)
        n = len(d["Wp"]) - 1
        self.W = sp.csr_matrix((d["Wd"], d["Wi"], d["Wp"]), shape=(n, n))
        self.P = sp.csr_matrix((d["Pd"], d["Pi"], d["Pp"]), shape=(n, 769))
        self.out, self.show, self.dots = d["out"], d["show"], d["dots"]
        self.mu, self.sd, self.b = d["mu"], d["sd"], float(d["b"])
        self.original = d["w"].copy()
        self.folder = folder; os.makedirs(folder, exist_ok=True)
        self.lock = threading.RLock()
        self.learning = False
        self.reset()

    def reset(self):
        with self.lock:
            self.w, self.b_now, self.learned, self.games, self.unsaved = self.original.copy(), self.b, 0, 0, 0

    def activity(self, F):
        I = np.asarray(self.P @ F.T, dtype=np.float32)
        x = np.zeros_like(I)
        for _ in range(STEPS):
            h = self.W @ x; h += I
            np.maximum(h, 0, out=h); np.tanh(h, out=h)
            x *= 1 - LEAK; h *= LEAK; x += h
        return x

    def read(self, F):
        """Returns standardised output-neuron activity and the activity of the displayed neurons."""
        Z, shown = [], []
        for i in range(0, len(F), 64):
            x = self.activity(F[i:i + 64])
            Z.append((x[self.out].T - self.mu) / self.sd)
            shown.append(x[self.show])
        return np.concatenate(Z), np.concatenate(shown, axis=1)

    def learn(self, Z, targets):
        """Compare the candidate moves with each other: nudge the decoder towards the coach's preferences."""
        t = np.asarray(targets, np.float32)
        for z, y in zip(Z - Z.mean(0), t - t.mean()):
            self.w += LR * (y - z @ self.w) / (z @ z + 10.0) * z
        self.learned += len(Z); self.unsaved += len(Z)
        if self.unsaved >= 1000: self.save("auto")

    def move(self, board):
        """Judge every legal move; learn from the coach if learning is on."""
        with self.lock:
            moves, feats, rules, targets = list(board.legal_moves), [], [], []
            for m in moves:
                board.push(m)
                rules.append(1 if board.is_checkmate() else 2 if board.can_claim_draw() or board.is_stalemate() else 0)
                feats.append(features(board))
                if self.learning: targets.append(coach(board))
                board.pop()
            Z, shown = self.read(np.array(feats))
            v = Z @ self.w + self.b_now
            s = v if board.turn else -v
            s = np.where(np.array(rules) == 2, 0, s)
            s = np.where(np.array(rules) == 1, 1e9, s)
            i = int(np.argmax(s))
            if self.learning: self.learn(Z, targets)
            return moves[i], shown[:, i], float(np.clip(v[i], -1, 1))

    def save(self, kind="manual"):
        with self.lock:
            name = f"{kind}-{time.strftime('%Y%m%d-%H%M%S')}-{self.learned}.npz"
            np.savez(os.path.join(self.folder, name), w=self.w, b=self.b_now, learned=self.learned, games=self.games)
            self.unsaved = 0
            autos = sorted(f for f in os.listdir(self.folder) if f.startswith("auto-"))
            for old in autos[:-20]: os.remove(os.path.join(self.folder, old))
            return name

    def checkpoints(self):
        return sorted((f for f in os.listdir(self.folder) if re.fullmatch(r"(auto|manual)-[\d-]+\.npz", f)),
                      key=lambda f: f.split("-", 1)[1], reverse=True)

    def load(self, name):
        if name not in self.checkpoints(): raise ValueError("no such checkpoint")
        with self.lock:
            d = np.load(os.path.join(self.folder, name))
            self.w, self.b_now = d["w"].copy(), float(d["b"])
            self.learned, self.games, self.unsaved = int(d["learned"]), int(d["games"]), 0
