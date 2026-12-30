"""Squeeze the connectome and trained readout into one small file for the app."""
import sys, numpy as np, pandas as pd
import os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import brain
net = brain.FlyBrain(); m = np.load("model_real.npz")
ids = pd.read_csv(f"{brain.DATA}/fly/Completeness_783.csv").iloc[:, 0].values
ann = pd.read_csv(f"{brain.DATA}/ann/supplemental_files/Supplemental_file1_neuron_annotations.tsv", sep="\t",
    low_memory=False, usecols=["root_id","pos_x","pos_y"]).drop_duplicates("root_id").set_index("root_id").reindex(ids)
xy = ann[["pos_x","pos_y"]].values.astype(float)
show = np.random.default_rng(0).choice(np.flatnonzero(~np.isnan(xy).any(1)), 9000, replace=False)
dots = (xy[show]-xy[show].min(0))/np.ptp(xy[show],axis=0).max()
P = net.P.tocsr()
np.savez_compressed("fly.npz", Wd=net.W.data, Wi=net.W.indices, Wp=net.W.indptr, Pi=P.indices, Pp=P.indptr, Pd=P.data,
    out=net.out, show=show, dots=dots.astype(np.float32), w=m["w"].astype(np.float32), mu=m["mu"], sd=m["sd"], b=m["b"])
