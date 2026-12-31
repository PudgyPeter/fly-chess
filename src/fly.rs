//! Move choice at each difficulty, learning, and checkpoints.
use crate::brain::{Brain, Decoder};
use crate::chess_game::{features, Game};
use crate::coach;
use crate::teacher::Teacher;
use shakmaty::{Color, Move, Position};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    Larva,
    Fly,
    Careful,
    Superfly,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Larva, Level::Fly, Level::Careful, Level::Superfly];
    pub fn name(self) -> &'static str {
        match self {
            Level::Larva => "Larva",
            Level::Fly => "Pure fly",
            Level::Careful => "Careful fly",
            Level::Superfly => "Superfly",
        }
    }
    pub fn explain(self) -> &'static str {
        match self {
            Level::Larva => "The fly, but it often moves at random.",
            Level::Fly => "Only the fly brain and its decoder.",
            Level::Careful => "A simple helper stops most giveaways; the fly picks from the rest.",
            Level::Superfly => "Stockfish shortlists good moves; the fly picks one. Mostly Stockfish's strength.",
        }
    }
}

/// Squashes a centipawn score to -1..1.
pub fn squash(cp: i32) -> f32 {
    (cp as f32 / 400.0).tanh()
}

pub struct Thought {
    pub mv: Move,
    pub value: f32, // fly's opinion, from White's side
    pub activity: Vec<f32>,
}

pub struct Fly {
    pub brain: Brain,
    pub decoder: Decoder,
    pub teacher: Option<Teacher>,
    pub folder: PathBuf,
    pub learning: bool,
    unsaved: u64,
    rng: u64,
}

impl Fly {
    pub fn new(folder: PathBuf, teacher: Option<Teacher>) -> Fly {
        let brain = Brain::load();
        let decoder = brain.fresh_decoder();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let _ = std::fs::create_dir_all(&folder);
        Fly { brain, decoder, teacher, folder, learning: false, unsaved: 0, rng: seed | 1 }
    }

    /// Uniform number in 0..1 (xorshift).
    pub fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn think(&mut self, game: &Game, level: Level) -> Option<Thought> {
        let pos = game.pos().clone();
        let moves: Vec<Move> = pos.legal_moves().into_iter().collect();
        if moves.is_empty() {
            return None;
        }
        let after: Vec<_> = moves.iter().map(|&m| { let mut p = pos.clone(); p.play_unchecked(m); p }).collect();
        let boards: Vec<_> = after.iter().map(features).collect();
        let (z, shown) = self.brain.read(&boards);
        let sign = if pos.turn() == Color::White { 1.0 } else { -1.0 };
        let raw: Vec<f32> = z.iter().map(|z| self.decoder.value(z)).collect();
        let score: Vec<f32> = (0..moves.len())
            .map(|i| if after[i].is_checkmate() { 1e9 } else if game.is_draw_after(&after[i]) { 0.0 } else { sign * raw[i] })
            .collect();

        // the teacher is only consulted when something needs it
        let graded: Option<Vec<f32>> = (self.learning || level == Level::Superfly).then(|| self.grade(&pos, &moves, &after));

        let all: Vec<usize> = (0..moves.len()).collect();
        let shortlist: Vec<usize> = match level {
            Level::Fly => all,
            Level::Larva if self.random() < 0.35 => vec![(self.random() * moves.len() as f32) as usize % moves.len()],
            Level::Larva => all,
            Level::Careful => near_best(&after.iter().map(|p| squash(coach::after_move(p))).collect::<Vec<_>>(), 0.08),
            Level::Superfly => near_best(graded.as_ref().unwrap(), 0.1),
        };
        let mate = (0..moves.len()).find(|&i| after[i].is_checkmate());
        let best = mate.unwrap_or_else(|| *shortlist.iter().max_by(|&&a, &&b| score[a].total_cmp(&score[b])).unwrap());

        if self.learning {
            let targets: Vec<f32> = graded.unwrap().iter().map(|g| g * sign).collect(); // White's side
            self.decoder.learn(&z, &targets);
            self.unsaved += z.len() as u64;
            if self.unsaved >= 1000 {
                self.save("auto");
            }
        }
        Some(Thought { mv: moves[best], value: raw[best].clamp(-1.0, 1.0), activity: shown[best].clone() })
    }

    /// The teacher's score for each move, from the mover's side, in -1..1.
    fn grade(&mut self, pos: &shakmaty::Chess, moves: &[Move], after: &[shakmaty::Chess]) -> Vec<f32> {
        if let Some(scores) = self.teacher.as_mut().and_then(|t| t.scores(pos, 8)) {
            return moves.iter().map(|m| scores.iter().find(|s| s.0 == *m).map_or(-1.0, |s| squash(s.1))).collect();
        }
        after.iter().map(|p| squash(coach::after_move(p))).collect()
    }

    pub fn save(&mut self, kind: &str) -> bool {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let d = &self.decoder;
        let mut bytes = Vec::new();
        bytes.extend(d.learned.to_le_bytes());
        bytes.extend(d.games.to_le_bytes());
        bytes.extend(d.b.to_le_bytes());
        d.w.iter().for_each(|w| bytes.extend(w.to_le_bytes()));
        let name = format!("{kind}-{stamp}-{}.fly", d.learned);
        let ok = std::fs::write(self.folder.join(name), bytes).is_ok();
        if ok {
            self.unsaved = 0;
            let autos: Vec<String> = self.checkpoints().into_iter().filter(|n| n.starts_with("auto-")).collect();
            for old in autos.iter().skip(20) {
                let _ = std::fs::remove_file(self.folder.join(old));
            }
        }
        ok
    }

    pub fn save_if_changed(&mut self) {
        if self.unsaved > 0 {
            self.save("auto");
        }
    }

    /// Newest first.
    pub fn checkpoints(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".fly"))
            .collect();
        names.sort_by_key(|n| std::cmp::Reverse(n.split('-').nth(1).and_then(|t| t.parse::<u128>().ok())));
        names
    }

    pub fn load(&mut self, name: &str) -> bool {
        let Ok(b) = std::fs::read(self.folder.join(name)) else { return false };
        if b.len() != 20 + 4 * self.brain.outputs() {
            return false;
        }
        self.decoder = Decoder {
            learned: u64::from_le_bytes(b[0..8].try_into().unwrap()),
            games: u64::from_le_bytes(b[8..16].try_into().unwrap()),
            b: f32::from_le_bytes(b[16..20].try_into().unwrap()),
            w: b[20..].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect(),
        };
        self.unsaved = 0;
        true
    }

    pub fn reset(&mut self) {
        self.decoder = self.brain.fresh_decoder();
        self.unsaved = 0;
    }
}

fn near_best(values: &[f32], margin: f32) -> Vec<usize> {
    let best = values.iter().copied().fold(f32::MIN, f32::max);
    (0..values.len()).filter(|&i| values[i] >= best - margin).collect()
}
