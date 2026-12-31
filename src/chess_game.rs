//! A game: its positions and moves, plus the draw rules that need history.
use shakmaty::{fen::Fen, san::SanPlus, uci::UciMove, CastlingMode, Chess, Color, EnPassantMode, Move, Position, Role, Square};

#[derive(Clone)]
pub struct Game {
    pub positions: Vec<Chess>,
    pub moves: Vec<Move>,
    pub san: Vec<String>,
}

pub fn fen(pos: &Chess) -> String {
    Fen::from_position(pos, EnPassantMode::Legal).to_string()
}

fn key(pos: &Chess) -> String {
    fen(pos).split(' ').take(4).collect::<Vec<_>>().join(" ")
}

pub fn uci(m: Move) -> String {
    UciMove::from_move(m, CastlingMode::Standard).to_string()
}

/// (from, to) as a player would click them; castling is the king moving two squares.
pub fn ends(m: Move) -> (Square, Square) {
    match UciMove::from_move(m, CastlingMode::Standard) {
        UciMove::Normal { from, to, .. } => (from, to),
        _ => unreachable!("standard chess only has normal moves"),
    }
}

pub fn features(pos: &Chess) -> [f32; crate::brain::FEATURES] {
    let mut f = [0.0; crate::brain::FEATURES];
    for sq in Square::ALL {
        if let Some(p) = pos.board().piece_at(sq) {
            let role = match p.role {
                Role::Pawn => 0,
                Role::Knight => 1,
                Role::Bishop => 2,
                Role::Rook => 3,
                Role::Queen => 4,
                Role::King => 5,
            };
            f[(role + if p.color == Color::White { 0 } else { 6 }) * 64 + sq as usize] = 1.0;
        }
    }
    f[768] = if pos.turn() == Color::White { 1.0 } else { 0.0 };
    f
}

impl Game {
    pub fn new() -> Game {
        Game { positions: vec![Chess::default()], moves: Vec::new(), san: Vec::new() }
    }

    pub fn pos(&self) -> &Chess {
        self.positions.last().unwrap()
    }

    pub fn push(&mut self, m: Move) {
        let mut next = self.pos().clone();
        self.san.push(SanPlus::from_move(self.pos().clone(), m).to_string());
        next.play_unchecked(m);
        self.positions.push(next);
        self.moves.push(m);
    }

    pub fn pop(&mut self) {
        if self.moves.pop().is_some() {
            self.positions.pop();
            self.san.pop();
        }
    }

    pub fn is_draw_after(&self, next: &Chess) -> bool {
        next.is_stalemate()
            || next.is_insufficient_material()
            || next.halfmoves() >= 100
            || self.positions.iter().filter(|p| key(p) == key(next)).count() >= 2
    }

    /// None while the game is still going.
    pub fn result(&self) -> Option<String> {
        let p = self.pos();
        if p.is_checkmate() {
            return Some(format!("{} wins by checkmate", if p.turn() == Color::White { "Black" } else { "White" }));
        }
        let reason = if p.is_stalemate() {
            "stalemate"
        } else if p.is_insufficient_material() {
            "not enough material"
        } else if p.halfmoves() >= 100 {
            "the 50-move rule"
        } else if self.positions.iter().filter(|q| key(q) == key(p)).count() >= 3 {
            "repetition"
        } else {
            return None;
        };
        Some(format!("Draw by {reason}"))
    }
}
