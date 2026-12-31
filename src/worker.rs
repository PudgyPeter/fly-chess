//! Background threads, so the window never freezes. There is exactly one fly thread, so
//! practice can never be started twice.
use crate::chess_game::Game;
use crate::exam::{Exam, Score, BUILT_IN};
use std::collections::HashMap;
use crate::fly::{Fly, Level, Thought};
use crate::review::{self, Analysis, Rating};
use crate::teacher::Teacher;
use eframe::egui::Context;
use shakmaty::{Move, Position};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;

pub enum Command {
    Think { id: (u64, usize), game: Game, level: Level },
    Learning(bool),
    Practise(bool),
    Save,
    Load(String),
    Reset,
    Quit(Sender<()>),
}

#[derive(Clone, Default)]
pub struct Status {
    pub learning: bool,
    pub practising: bool,
    pub learned: u64,
    pub games: u64,
    pub checkpoints: Vec<String>,
    pub teacher: bool,
    pub graph: Graph,
}

/// Exam results, as (positions studied, score).
#[derive(Clone, Default)]
pub struct Graph {
    pub original: Option<Score>,
    pub now: Option<(u64, Score)>,
    pub live: Vec<(u64, Score)>, // while practising or playing with learning on
    pub checkpoints: Vec<(u64, Score)>,
}

/// Sits the exam for the current decoder and each checkpoint, remembering results.
struct Examiner {
    exam: Exam,
    saved: HashMap<String, Option<(u64, Score)>>,
    graph: Graph,
}

impl Examiner {
    fn update(&mut self, fly: &Fly, checkpoints: &[String]) -> Graph {
        let learned = fly.decoder.learned;
        let original = *self.graph.original.get_or_insert_with(|| self.exam.sit(&fly.brain.fresh_decoder()));
        // the exam is quick, but not quick enough to sit after every practice move
        let stale = self.graph.now.is_none_or(|(at, _)| learned < at || learned >= at + 250);
        if stale {
            let score = self.exam.sit(&fly.decoder);
            if self.graph.now.is_some_and(|(at, _)| learned < at) || learned == 0 {
                self.graph.live.clear(); // loaded an earlier checkpoint, or started over
            }
            self.graph.now = Some((learned, score));
            self.graph.live.push((learned, score));
            if learned == 0 {
                self.graph.live = vec![(0, original)];
            }
        }
        self.graph.checkpoints = checkpoints
            .iter()
            .filter_map(|name| {
                *self.saved.entry(name.clone()).or_insert_with(|| fly.open(name).map(|d| (d.learned, self.exam.sit(&d))))
            })
            .collect();
        self.graph.clone()
    }
}

pub enum Reply {
    Ready { dots: Vec<[f32; 2]> },
    Thought { id: (u64, usize), thought: Thought },
    Status(Status),
}

pub fn spawn(folder: PathBuf, ctx: Context) -> (Sender<Command>, Receiver<Reply>) {
    let (command_tx, command_rx) = channel();
    let (reply_tx, reply_rx) = channel();
    std::thread::spawn(move || run(folder, command_rx, reply_tx, ctx));
    (command_tx, reply_rx)
}

fn run(folder: PathBuf, commands: Receiver<Command>, replies: Sender<Reply>, ctx: Context) {
    let mut fly = Fly::new(folder, Teacher::start());
    let mut practising = false;
    let mut practice = Practice::new(); // kept while paused, so restarting resumes it
    let send = |r| {
        let _ = replies.send(r);
        ctx.request_repaint();
    };
    let mut examiner = Examiner { exam: Exam::read(BUILT_IN, fly.brain.outputs()), saved: HashMap::new(), graph: Graph::default() };
    let mut status = |fly: &Fly, practising| {
        let checkpoints = fly.checkpoints();
        Reply::Status(Status {
            graph: examiner.update(fly, &checkpoints),
            learning: fly.learning,
            practising,
            learned: fly.decoder.learned,
            games: fly.decoder.games,
            checkpoints,
            teacher: fly.teacher.is_some(),
        })
    };
    send(Reply::Ready { dots: fly.brain.dots.clone() });
    send(status(&fly, practising));
    loop {
        let command = if practising {
            match commands.try_recv() {
                Ok(c) => Some(c),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => break,
            }
        } else {
            match commands.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            }
        };
        match command {
            None => practice.one_move(&mut fly),
            Some(Command::Think { id, game, level }) => {
                if let Some(thought) = fly.think(&game, level) {
                    send(Reply::Thought { id, thought });
                }
            }
            Some(Command::Learning(on)) => {
                fly.learning = on;
                practising &= on;
            }
            Some(Command::Practise(on)) => {
                practising = on;
                fly.learning |= on;
            }
            Some(Command::Save) => {
                fly.save("manual");
            }
            Some(Command::Load(name)) => {
                practising = false;
                fly.load(&name);
            }
            Some(Command::Reset) => {
                practising = false;
                fly.reset();
            }
            Some(Command::Quit(done)) => {
                fly.save_if_changed();
                let _ = done.send(());
                break;
            }
        }
        send(status(&fly, practising));
    }
}

/// One move of a practice game. The fly's opponent is half random, half itself.
pub struct Practice {
    game: Game,
    fly_is_white: bool,
}

impl Practice {
    pub fn new() -> Practice {
        Practice { game: Game::new(), fly_is_white: true }
    }

    pub fn one_move(&mut self, fly: &mut Fly) {
    if self.game.result().is_some() || self.game.moves.len() >= 120 {
        fly.decoder.games += 1;
        *self = Practice { game: Game::new(), fly_is_white: fly.random() < 0.5 };
    }
    let Practice { game, fly_is_white } = self;
    let fly_turn = (game.pos().turn() == shakmaty::Color::White) == *fly_is_white;
    let legal: Vec<Move> = game.pos().legal_moves().into_iter().collect();
    // a few random opening moves, so games do not all study the same starting positions
    let opening = game.moves.len() < 6 && fly.random() < 0.6;
    let random_move = legal[(fly.random() * legal.len() as f32) as usize % legal.len()];
    let explore = opening || (!fly_turn && fly.random() < 0.5);
    let chosen = if explore { Some(random_move) } else { fly.think(game, Level::Fly).map(|t| t.mv) };
    if let Some(m) = chosen {
        game.push(m);
    }
}
}

/// Work for the second Stockfish, which never holds up the fly.
pub enum Study {
    /// Rate the last move of this game.
    Rate((u64, usize), Game),
    /// Go through every position of this game.
    Review(u64, Game),
}

pub enum Studied {
    Rating((u64, usize), Rating),
    Position { number: u64, ply: usize, analysis: Analysis },
}

/// `current` is the game on screen; a review of any other game is abandoned.
pub fn spawn_rater(ctx: Context, current: Arc<AtomicU64>) -> (Sender<Study>, Receiver<Studied>) {
    let (tx, rx) = channel::<Study>();
    let (out, results) = channel();
    std::thread::spawn(move || {
        let Some(mut teacher) = Teacher::start() else { return };
        for job in rx {
            match job {
                Study::Rate(id, game) => {
                    let ply = game.moves.len().saturating_sub(1);
                    if let Some(rating) = review::analyse(&mut teacher, &game, ply).and_then(|a| a.rating) {
                        let _ = out.send(Studied::Rating(id, rating));
                        ctx.request_repaint();
                    }
                }
                Study::Review(number, game) => {
                    for ply in 0..game.positions.len() {
                        if current.load(Ordering::Relaxed) != number {
                            break;
                        }
                        let Some(analysis) = review::analyse(&mut teacher, &game, ply) else { break };
                        let _ = out.send(Studied::Position { number, ply, analysis });
                        ctx.request_repaint();
                    }
                }
            }
        }
    });
    (tx, results)
}
