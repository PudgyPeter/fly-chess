# Fly Chess

A native Windows chess app. The opponent is wired from the FlyWire fruit fly connectome: the wiring is fixed
and a small decoder reading the descending neurons is trained. It is a simplified rate model and a weak player.
Higher difficulty levels get help from a material checker or from Stockfish.

| File | What it does |
|---|---|
| `src/brain.rs` | the network and the learning rule |
| `src/fly.rs` | difficulty levels, learning, checkpoints |
| `src/ui.rs` | the window |
| `src/worker.rs` | background threads and move ratings |
| `src/teacher.rs`, `src/coach.rs` | Stockfish, and the built-in material judge |
| `data/fly.bin` | the fly's wiring, built by `research/export_rust.py` |
| `research/` | the original Python training and control experiments |

`flychess --benchmark 100` compares ways of choosing moves. Over 100 positions, looking ahead cut blunders
from 32 to 24.

Practice has not been shown to help. Over 30,000 positions from two exams, learning rates of 0.01 and above
made the fly worse or no better; the app uses 0.002, which is roughly neutral. Reproduce with
`flychess --study 30000 data/exam.bin` (exams are built by `flychess --make-exam`).

`cargo run --release` to run (uses `stockfish` if it can find one). GitHub Actions builds the installer,
runs a self-test and takes a screenshot on Windows.

In first tests, scrambled wiring matched Stockfish better than the real wiring did, and learning did not
reliably improve play.

## Data and licences
Connectome: FlyWire (https://flywire.ai), via philshiu/Drosophila_brain_model and
flyconnectome/flywire_annotations. The app uses shakmaty (GPL-3.0) and ships Stockfish (GPL-3.0).
Check these and FlyWire's terms before sharing builds or making this public.
