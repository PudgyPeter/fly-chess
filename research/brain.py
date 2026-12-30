"""Fly-connectome chess evaluator: a fixed rate-network wired like FlyWire v783, plus a trained linear readout."""
import os, numpy as np, pandas as pd, scipy.sparse as sp, chess

DATA = os.environ.get("FLY_DATA", "data")
STEPS, GAIN, LEAK, INPUT = 10, 2.0, 0.5, 3.0

def features(board):
    """769 numbers: 12 piece types x 64 squares, plus side to move."""
    f = np.zeros(769, np.float32)
    for sq, p in board.piece_map().items():
        f[((p.piece_type - 1) + (0 if p.color else 6)) * 64 + sq] = 1
    f[768] = float(board.turn)
    return f

class FlyBrain:
    def __init__(self, shuffle=False, seed=0):
        rng = np.random.default_rng(seed)
        ids = pd.read_csv(f"{DATA}/fly/Completeness_783.csv").iloc[:, 0].values
        n = len(ids)
        e = pd.read_parquet(f"{DATA}/fly/Connectivity_783.parquet",
                            columns=["Presynaptic_Index", "Postsynaptic_Index", "Connectivity", "Excitatory x Connectivity"])
        e = e[e.Connectivity >= 5]                      # drop weak connections
        pre, post = e.Presynaptic_Index.values, e.Postsynaptic_Index.values
        w = e["Excitatory x Connectivity"].values.astype(np.float32)
        if shuffle:                                     # control: same neurons and weights, random targets
            post = rng.permutation(post)
        W = sp.csr_matrix((w, (post, pre)), shape=(n, n), dtype=np.float32)
        total = np.asarray(abs(W).sum(1)).ravel()
        self.W = (sp.diags((GAIN / np.maximum(total, 1)).astype(np.float32)) @ W).tocsr()
        ann = pd.read_csv(f"{DATA}/ann/supplemental_files/Supplemental_file1_neuron_annotations.tsv",
                          sep="\t", low_memory=False, usecols=["root_id", "super_class"])
        cls = ann.drop_duplicates("root_id").set_index("root_id").super_class.reindex(ids)
        sensory = np.flatnonzero(cls.values == "sensory")
        self.out = np.flatnonzero(cls.values == "descending")
        per = len(sensory) // 769                       # each board feature drives its own sensory neurons
        chosen = rng.permutation(sensory)[:per * 769]
        self.P = sp.csr_matrix((np.full(len(chosen), INPUT, np.float32), (chosen, np.repeat(np.arange(769), per))),
                               shape=(n, 769))
        self.n, self.edges, self.per = n, self.W.nnz, per

    def run(self, F, batch=64):
        """F: (positions, 769) -> activity of descending neurons."""
        res = []
        for i in range(0, len(F), batch):
            I = np.asarray(self.P @ F[i:i + batch].T, dtype=np.float32)
            x = np.zeros_like(I)
            for t in range(STEPS):
                h = self.W @ x
                h += I
                np.maximum(h, 0, out=h)
                np.tanh(h, out=h)
                x *= 1 - LEAK
                h *= LEAK
                x += h
            res.append(x[self.out].T.copy())
        return np.concatenate(res)
