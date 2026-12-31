//! A tiny built-in judge of material and captures. Used by the "Careful fly" level,
//! and as a stand-in teacher if Stockfish is missing.
use shakmaty::{Chess, Move, Position, Role, Square};

pub fn value(role: Role) -> i32 {
    match role {
        Role::Pawn => 100,
        Role::Knight => 320,
        Role::Bishop => 330,
        Role::Rook => 500,
        Role::Queen => 900,
        Role::King => 0,
    }
}

fn still(pos: &Chess) -> i32 {
    Square::ALL
        .into_iter()
        .filter_map(|sq| pos.board().piece_at(sq).map(|p| (sq, p)))
        .map(|(sq, p)| {
            let (file, rank) = (sq as i32 % 8, sq as i32 / 8);
            let centre = if p.role == Role::King { 0 } else { 4 * (7 - ((2 * file - 7).abs() + (2 * rank - 7).abs()) / 2) };
            let v = value(p.role) + centre;
            if p.color == pos.turn() { v } else { -v }
        })
        .sum()
}

fn quiet(pos: &Chess, mut alpha: i32, beta: i32, depth: u32) -> i32 {
    if pos.is_checkmate() {
        return -3000;
    }
    let mut best = still(pos);
    if best >= beta || depth == 0 {
        return best;
    }
    alpha = alpha.max(best);
    let mut captures: Vec<Move> = pos.capture_moves().into_iter().collect();
    captures.sort_by_key(|m| -m.capture().map_or(0, value));
    for m in captures {
        let mut next = pos.clone();
        next.play_unchecked(m);
        let score = -quiet(&next, -beta, -alpha, depth - 1);
        best = best.max(score);
        alpha = alpha.max(score);
        if alpha >= beta {
            break;
        }
    }
    best
}

/// Score in centipawns for the player who just moved into `after`.
pub fn after_move(after: &Chess) -> i32 {
    -quiet(after, -10_000, 10_000, 6)
}
