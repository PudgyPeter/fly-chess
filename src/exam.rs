//! A fixed exam for the decoder: positions with Stockfish's verdict on every move. The fly's brain
//! never changes, so its output activity for these is stored and only the decoder is re-run.
use crate::brain::Decoder;
use crate::chess_game::{features, Game};
use crate::fly::{squash, Fly};
use crate::teacher::Teacher;
use shakmaty::{Color, Position};

pub static BUILT_IN: &[u8] = include_bytes!("../data/exam.bin");
const SCALE: f32 = 1000.0;

struct Choice {
    fixed: Option<f32>, // score set by the rules (mate or draw), not by the fly
    lost: f32,          // winning chance given away by this move
    z: Vec<f32>,
}

pub struct Exam {
    positions: Vec<(f32, Vec<Choice>)>, // side to move (+1 White), its moves
}

#[derive(Clone, Copy)]
pub struct Score {
    pub lost: f32,     // average winning chance lost per move, 0..1
    pub blunders: f32, // share of moves that are blunders, 0..1
}

impl Exam {
    /// Builds an exam from games that mix good and random moves.
    pub fn make(fly: &mut Fly, teacher: &mut Teacher, count: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut game = Game::new();
        let mut done = 0;
        while done < count {
            if game.result().is_some() || game.moves.len() > 60 {
                game = Game::new();
            }
            let pos = game.pos().clone();
            let moves: Vec<_> = pos.legal_moves().into_iter().collect();
            let graded = teacher.scores(&pos, 10).expect("Stockfish scores");
            let best = graded.iter().max_by_key(|s| s.1).expect("a move");
            if game.moves.len() >= 4 && game.moves.len() % 4 == 0 {
                let after: Vec<_> = moves.iter().map(|&m| { let mut p = pos.clone(); p.play_unchecked(m); p }).collect();
                let (z, _) = fly.brain.read(&after.iter().map(features).collect::<Vec<_>>());
                out.push(if pos.turn() == Color::White { 1 } else { 0 });
                out.push(moves.len() as u8);
                for (i, m) in moves.iter().enumerate() {
                    let cp = graded.iter().find(|s| s.0 == *m).map_or(-3000, |s| s.1);
                    out.push(if after[i].is_checkmate() { 2 } else if game.is_draw_after(&after[i]) { 1 } else { 0 });
                    out.extend((((squash(best.1) - squash(cp)) / 2.0).max(0.0)).to_le_bytes());
                    z[i].iter().for_each(|v| out.extend(((v * SCALE).clamp(-32000.0, 32000.0) as i16).to_le_bytes()));
                }
                done += 1;
            }
            let m = if fly.random() < 0.5 { best.0 } else { moves[(fly.random() * moves.len() as f32) as usize % moves.len()] };
            game.push(m);
        }
        out
    }

    pub fn read(mut data: &[u8], outputs: usize) -> Exam {
        let mut take = |n: usize| {
            let (a, rest) = data.split_at(n.min(data.len()));
            data = rest;
            a
        };
        let mut positions = Vec::new();
        loop {
            let head = take(2);
            if head.len() < 2 {
                break;
            }
            let sign = if head[0] == 1 { 1.0 } else { -1.0 };
            let choices = (0..head[1])
                .map(|_| {
                    let fixed = match take(1)[0] { 2 => Some(1e9), 1 => Some(0.0), _ => None };
                    let lost = f32::from_le_bytes(take(4).try_into().unwrap());
                    let z = take(outputs * 2).chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / SCALE).collect();
                    Choice { fixed, lost, z }
                })
                .collect();
            positions.push((sign, choices));
        }
        Exam { positions }
    }

    /// Lets "Pure fly" with this decoder answer every position.
    pub fn sit(&self, decoder: &Decoder) -> Score {
        let (mut lost, mut blunders) = (0.0, 0);
        for (sign, choices) in &self.positions {
            let score = |c: &Choice| c.fixed.unwrap_or_else(|| sign * decoder.value(&c.z));
            let chosen = choices.iter().max_by(|a, b| score(a).total_cmp(&score(b))).expect("a move");
            lost += chosen.lost;
            blunders += (chosen.lost >= 0.2) as usize;
        }
        let n = self.positions.len().max(1) as f32;
        Score { lost: lost / n, blunders: blunders as f32 / n }
    }
}
