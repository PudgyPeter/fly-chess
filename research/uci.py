#!/usr/bin/env python3
"""UCI engine wrapper, so chess programs and board software can play the fly."""
import os, sys
os.chdir(os.path.dirname(os.path.abspath(__file__)))     # find models and data from anywhere
import chess
from play import Player

board, player = chess.Board(), None
for line in sys.stdin:
    t = line.split()
    if not t: continue
    if t[0] == "uci":
        print("id name FlyChess\nid author connectome experiment\nuciok", flush=True)
    elif t[0] in ("isready", "go"):
        player = player or Player("real")
        if t[0] == "isready": print("readyok", flush=True)
        else:
            m = None if board.is_game_over() else player.moves([board])[0]
            print("bestmove", m.uci() if m else "0000", flush=True)
    elif t[0] == "ucinewgame":
        board = chess.Board()
    elif t[0] == "position":
        i = t.index("moves") if "moves" in t else len(t)
        board = chess.Board() if t[1] == "startpos" else chess.Board(" ".join(t[2:i]))
        for u in t[i + 1:]: board.push_uci(u)
    elif t[0] == "quit":
        break
