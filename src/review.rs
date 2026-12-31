//! Game review: Stockfish's view of every position in a finished game.
use crate::chess_game::{uci, Game};
use crate::fly::squash;
use crate::teacher::Teacher;
use shakmaty::{san::SanPlus, Color, Move, Position};

const DEPTH: u32 = 10;

/// A move's verdict.
#[derive(Clone)]
pub struct Rating {
    pub mark: &'static str,
    pub label: &'static str,
    pub better: Option<String>,
    pub accuracy: f32, // 0..100
}

/// What Stockfish thinks of one position, and of the move played from it.
#[derive(Clone)]
pub struct Analysis {
    pub eval: f32, // -1..1, from White's side
    pub best: Option<Move>,
    pub rating: Option<Rating>, // of the move played next, if there was one
}

/// Looks at the position after `ply` moves.
pub fn analyse(teacher: &mut Teacher, game: &Game, ply: usize) -> Option<Analysis> {
    let pos = &game.positions[ply];
    let sign = if pos.turn() == Color::White { 1.0 } else { -1.0 };
    let played = game.moves.get(ply).copied();
    if pos.is_checkmate() {
        return Some(Analysis { eval: -sign, best: None, rating: None });
    }
    if pos.is_stalemate() || pos.is_insufficient_material() {
        return Some(Analysis { eval: 0.0, best: None, rating: None });
    }
    let scores = teacher.scores(pos, DEPTH)?;
    let best = *scores.iter().max_by_key(|s| s.1)?;
    let rating = played.and_then(|m| {
        let mine = scores.iter().find(|s| uci(s.0) == uci(m))?;
        // how much winning chance the move gave away
        let lost = ((squash(best.1) - squash(mine.1)) / 2.0).max(0.0);
        let (mark, label) = match lost {
            _ if uci(m) == uci(best.0) => ("★", "Best"),
            l if l < 0.02 => ("", "Excellent"),
            l if l < 0.05 => ("", "Good"),
            l if l < 0.1 => ("?!", "Inaccuracy"),
            l if l < 0.2 => ("?", "Mistake"),
            _ => ("??", "Blunder"),
        };
        let better = (lost >= 0.05).then(|| SanPlus::from_move(pos.clone(), best.0).to_string());
        Some(Rating { mark, label, better, accuracy: 100.0 * (-4.0 * lost).exp() })
    });
    Some(Analysis { eval: squash(best.1) * sign, best: Some(best.0), rating })
}
