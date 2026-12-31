//! `flychess --benchmark`: how much winning chance does each way of choosing give away per move?
use crate::chess_game::{features, Game};
use crate::fly::{squash, Fly};
use crate::teacher::Teacher;
use shakmaty::{Color, Position};

const WAYS: [(&str, usize, usize); 6] =
    [("pure fly", 0, 0), ("width 5, worst 1", 5, 1), ("width 10, worst 1", 10, 1), ("width 10, worst 3", 10, 3), ("width 10, worst 8", 10, 8), ("width 20, worst 3", 20, 3)];

pub fn run(positions: usize) {
    let mut fly = Fly::new(std::env::temp_dir().join("flychess-bench"), None);
    let mut teacher = Teacher::start().expect("Stockfish is needed");
    let mut lost = [0.0f32; WAYS.len()];
    let mut blunders = [0usize; WAYS.len()];
    let mut game = Game::new();
    let mut done = 0;
    while done < positions {
        if game.result().is_some() || game.moves.len() > 60 {
            game = Game::new();
        }
        let pos = game.pos().clone();
        let moves: Vec<_> = pos.legal_moves().into_iter().collect();
        // walk through games with a mix of good and random moves, sampling every few plies
        let graded = teacher.scores(&pos, 8).expect("scores");
        let best = graded.iter().max_by_key(|s| s.1).unwrap();
        if game.moves.len() >= 4 && game.moves.len() % 3 == 0 {
            let after: Vec<_> = moves.iter().map(|&m| { let mut p = pos.clone(); p.play_unchecked(m); p }).collect();
            let (z, _) = fly.brain.read(&after.iter().map(features).collect::<Vec<_>>());
            let sign = if pos.turn() == Color::White { 1.0 } else { -1.0 };
            let score: Vec<f32> = z.iter().zip(&after).map(|(z, a)| {
                if a.is_checkmate() { 1e9 } else if game.is_draw_after(a) { 0.0 } else { sign * fly.decoder.value(z) }
            }).collect();
            let mate = (0..moves.len()).find(|&i| after[i].is_checkmate());
            for (k, &(_, width, worst)) in WAYS.iter().enumerate() {
                let choice = mate.unwrap_or_else(|| if width == 0 {
                    (0..moves.len()).max_by(|&a, &b| score[a].total_cmp(&score[b])).unwrap()
                } else {
                    fly.look_ahead(&game, &after, &score, width, worst)
                });
                let cp = graded.iter().find(|s| s.0 == moves[choice]).map_or(best.1, |s| s.1);
                let loss = ((squash(best.1) - squash(cp)) / 2.0).max(0.0);
                lost[k] += loss;
                blunders[k] += (loss >= 0.2) as usize;
            }
            done += 1;
            if done % 10 == 0 {
                println!("after {done} positions:");
                for (k, (name, ..)) in WAYS.iter().enumerate() {
                    println!("  {name:20} {:.3}, blunders {}", lost[k] / done as f32, blunders[k]);
                }
            }
        }
        let m = if fly.random() < 0.5 { best.0 } else { moves[(fly.random() * moves.len() as f32) as usize % moves.len()] };
        game.push(m);
    }
    for (k, (name, ..)) in WAYS.iter().enumerate() {
        println!("{name:20} average winning chance lost {:.3}, blunders {}/{positions}", lost[k] / positions as f32, blunders[k]);
    }
}
