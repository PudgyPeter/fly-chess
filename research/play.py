"""python play.py          -> play White against the fly (type moves like e4, Nf3)
   python play.py match real|shuffled|nobrain  -> 10 games against a random-move player"""
import sys, random, numpy as np, chess, brain

class Player:
    def __init__(self, name="real"):
        m = np.load(f"model_{name}.npz"); self.w, self.mu, self.sd, self.b = m["w"], m["mu"], m["sd"], m["b"]
        brain.GAIN = float(m["gain"])
        self.net = None if name == "nobrain" else brain.FlyBrain(shuffle=name == "shuffled")

    def moves(self, boards):
        """Try every legal move, have the fly judge each resulting position, pick the best (no lookahead)."""
        cands, feats = [], []
        for g, b in enumerate(boards):
            for m in b.legal_moves:
                b.push(m); cands.append((g, m, b.is_checkmate(), b.can_claim_draw() or b.is_stalemate()))
                feats.append(brain.features(b)); b.pop()
        F = np.array(feats)
        X = F if self.net is None else self.net.run(F)
        v = (X - self.mu) / self.sd @ self.w + self.b
        best = {}
        for (g, m, mate, draw), s in zip(cands, v):
            s = s if boards[g].turn else -s             # model scores from White's side
            if draw: s = 0
            if mate: s = 1e9
            if g not in best or s > best[g][0]: best[g] = (s, m)
        return [best[g][1] for g in range(len(boards))]

def result(b):
    o = b.outcome(claim_draw=True)
    if o: return {True: 1, False: 0, None: .5}[o.winner], o.termination.name
    v = {1: 1, 2: 3, 3: 3, 4: 5, 5: 9, 6: 0}
    d = sum(v[p.piece_type] * (1 if p.color else -1) for p in b.piece_map().values())
    return (1 if d >= 3 else 0 if d <= -3 else .5), "move limit"

if __name__ == "__main__":
    if sys.argv[1:2] == ["match"]:
        p = Player(sys.argv[2]); rng = random.Random(0)
        games = [chess.Board() for _ in range(10)]
        color = [i % 2 == 0 for i in range(10)]
        live = lambda i: games[i].ply() < 120 and not games[i].is_game_over(claim_draw=True)
        while any(map(live, range(10))):
            mine = [i for i in range(10) if live(i) and games[i].turn == color[i]]
            if mine:
                for i, m in zip(mine, p.moves([games[i] for i in mine])): games[i].push(m)
            for i in range(10):
                if live(i) and games[i].turn != color[i]:
                    games[i].push(rng.choice(list(games[i].legal_moves)))
        res = [result(g) for g in games]
        sc = [r if c else 1 - r for (r, _), c in zip(res, color)]
        print(sys.argv[2], "W/D/L", sc.count(1), sc.count(.5), sc.count(0), [t for _, t in res])
    else:
        p = Player(); b = chess.Board()
        while not b.is_game_over(claim_draw=True):
            if b.turn:
                print(b, "\n")
                try: b.push_san(input("your move: "))
                except ValueError: print("illegal or unreadable move")
            else:
                m = p.moves([b])[0]; print("fly plays", b.san(m)); b.push(m)
        print(b.result(claim_draw=True))
