# Fly Chess

A chess player wired from the FlyWire fruit fly connectome. The wiring is fixed; a small decoder that reads
the descending neurons is trained. It is a simplified rate model and a weak player.

- `app/` the browser app (`python app/app.py`; needs numpy, scipy, chess)
- `windows/` installer build; GitHub Actions builds and tests it on every push
- `research/` training, scrambled-wiring controls and learning experiments
  (run from inside this folder; retraining needs the connectome data and Stockfish)

In first tests, scrambled wiring matched Stockfish better than the real wiring did, and the in-app learning
did not reliably improve play.

## Data and licences
Connectome: FlyWire (https://flywire.ai), via philshiu/Drosophila_brain_model and
flyconnectome/flywire_annotations. Check FlyWire's terms before making this public or sharing builds.
The app uses python-chess (GPL-3.0).
