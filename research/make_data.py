import chess, chess.engine, random, numpy as np
from brain import features
random.seed(1)
eng = chess.engine.SimpleEngine.popen_uci("/usr/games/stockfish")
F, y, fens, seen = [], [], [], set()
while len(y) < 12000:
    b = chess.Board(); noise = random.uniform(.15, .7)
    while not b.is_game_over() and b.ply() < 120 and len(y) < 12000:
        if random.random() < noise: m = random.choice(list(b.legal_moves))
        else: m = eng.play(b, chess.engine.Limit(depth=3)).move
        b.push(m)
        if random.random() < .35 and b.fen() not in seen and not b.is_game_over():
            seen.add(b.fen())
            cp = eng.analyse(b, chess.engine.Limit(depth=8))["score"].white().score(mate_score=3000)
            F.append(features(b)); y.append(np.tanh(cp / 400)); fens.append(b.fen())
eng.quit()
np.savez_compressed("positions.npz", F=np.array(F), y=np.array(y, np.float32), fens=np.array(fens))
print("done", len(y))
