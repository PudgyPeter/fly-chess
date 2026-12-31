//! The window.
use crate::chess_game::{ends, Game};
use crate::clock::{Clock, CONTROLS};
use crate::coach;
use crate::fly::Level;
use crate::pieces::Pieces;
use crate::sound::{self, Sound};
use crate::review::{Analysis, Rating};
use crate::worker::{self, Command, Reply, Status, Studied, Study};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Rect, Sense, Stroke, StrokeKind};
use shakmaty::{Color, Move, Piece, Position, Role, Square};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

const LIGHT: Color32 = Color32::from_rgb(233, 220, 195);
const DARK: Color32 = Color32::from_rgb(143, 107, 78);
const ACCENT: Color32 = Color32::from_rgb(232, 197, 71);
const ARROW: Color32 = Color32::from_rgba_premultiplied(190, 120, 0, 200);


pub struct App {
    art: Pieces,
    clock: Clock,
    control: usize, // time control for the next game
    muted: bool,
    announced_end: bool,
    warned_low: bool,
    fly: Sender<Command>,
    replies: Receiver<Reply>,
    rater: Sender<Study>,
    studied: Receiver<Studied>,
    current: Arc<AtomicU64>, // lets the reviewer know which game is on screen
    review: Option<Vec<Option<Analysis>>>, // one entry per position
    status: Status,
    dots: Vec<[f32; 2]>,
    activity: Vec<f32>,
    opinion: f32,

    game: Game,
    number: u64,
    human: Color,
    level: Level,
    flipped: bool,
    resigned: bool,
    thinking: bool,
    viewing: Option<usize>, // looking back at an earlier position
    selected: Option<Square>,
    dragging: Option<Square>,
    premoves: Vec<(Square, Square)>,
    promoting: Option<(Square, Square)>,
    arrows: Vec<(Square, Square)>,
    marked: Vec<Square>,
    right_from: Option<Square>,
    ratings: HashMap<usize, Rating>,
    show_ratings: bool,
    checkpoint: String,
    show_graph: bool,
}

/// Chess symbols come from a font that Windows already has.
fn install_font(ctx: &egui::Context) {
    let paths = ["C:\\Windows\\Fonts\\seguisym.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"];
    let mut fonts = egui::FontDefinitions::default();
    let mut names = fonts.families[&FontFamily::Proportional].clone();
    if let Some(bytes) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
        fonts.font_data.insert("symbols".into(), egui::FontData::from_owned(bytes).into());
        names.insert(0, "symbols".into());
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().push("symbols".into());
    }
    fonts.families.insert(FontFamily::Name("chess".into()), names);
    ctx.set_fonts(fonts);
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> App {
        install_font(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, Into::into);
        let (fly, replies) = worker::spawn(base.join("FlyChess").join("checkpoints"), cc.egui_ctx.clone());
        let current = Arc::new(AtomicU64::new(0));
        let (rater, studied) = worker::spawn_rater(cc.egui_ctx.clone(), current.clone());
        App {
            art: Pieces::load(&cc.egui_ctx), clock: Clock::new(0), control: 0, muted: false, announced_end: false, warned_low: false,
            fly, replies, rater, studied, current, review: None,
            status: Status::default(), dots: Vec::new(), activity: Vec::new(), opinion: 0.0,
            game: Game::new(), number: 0, human: Color::White, level: Level::Fly, flipped: false,
            resigned: false, thinking: false, viewing: None, selected: None, dragging: None,
            premoves: Vec::new(), promoting: None, arrows: Vec::new(), marked: Vec::new(), right_from: None,
            ratings: HashMap::new(), show_ratings: true, checkpoint: String::new(), show_graph: false,
        }
    }

    fn over(&self) -> Option<String> {
        if self.resigned {
            return Some("You resigned".into());
        }
        if let Some(loser) = self.clock.flagged {
            // you cannot win on time with nothing that could ever give mate
            return Some(if self.game.pos().has_insufficient_material(!loser) {
                "Draw: time ran out, but mate was impossible".into()
            } else {
                format!("{} wins on time", if loser == Color::White { "Black" } else { "White" })
            });
        }
        self.game.result()
    }

    fn sound(&self, s: Sound) {
        if !self.muted {
            sound::play(s);
        }
    }

    /// Runs the clocks and announces the end of the game. Called every frame.
    fn keep_time(&mut self, ctx: &egui::Context) {
        let running = !self.game.moves.is_empty() && !self.resigned && self.game.result().is_none();
        self.clock.tick(self.game.pos().turn(), running);
        if running && self.clock.enabled() && self.clock.flagged.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            if !self.warned_low && self.clock.left(self.human) < std::time::Duration::from_secs(10) {
                self.warned_low = true;
                self.sound(Sound::LowTime);
            }
        }
        if self.over().is_some() && !self.announced_end {
            self.announced_end = true;
            self.thinking = false;
            self.premoves.clear();
            self.dragging = None;
            self.promoting = None;
            self.sound(Sound::End);
        }
    }

    fn ask_fly(&mut self) {
        if self.over().is_none() && self.game.pos().turn() != self.human && !self.thinking {
            self.thinking = true;
            let id = (self.number, self.game.moves.len());
            // short of time, the fly stops looking ahead
            let hurried = self.clock.enabled() && self.clock.left(!self.human) < std::time::Duration::from_secs(30);
            let level = if hurried && self.level == Level::Ahead { Level::Fly } else { self.level };
            let _ = self.fly.send(Command::Think { id, game: self.game.clone(), level });
        }
    }

    fn clear_marks(&mut self) {
        self.selected = None;
        self.dragging = None;
        self.premoves.clear();
        self.promoting = None;
        self.arrows.clear();
        self.marked.clear();
    }

    fn new_game(&mut self, human: Color) {
        self.number += 1;
        self.current.store(self.number, Ordering::Relaxed);
        self.review = None;
        self.human = human;
        self.flipped = human == Color::Black;
        self.game = Game::new();
        self.resigned = false;
        self.clock = Clock::new(self.control);
        self.announced_end = false;
        self.warned_low = false;
        self.thinking = false;
        self.viewing = None;
        self.ratings.clear();
        self.activity.clear();
        self.opinion = 0.0;
        self.clear_marks();
        self.ask_fly();
    }

    fn take_back(&mut self) {
        // back to before your last move
        let mut keep = self.game.moves.len();
        while keep > 0 {
            keep -= 1;
            if self.game.positions[keep].turn() == self.human {
                break;
            }
        }
        if self.game.positions[keep].turn() != self.human {
            return;
        }
        while self.game.moves.len() > keep {
            self.game.pop();
        }
        self.number += 1; // ignore any answer still on its way
        self.current.store(self.number, Ordering::Relaxed);
        self.review = None;
        self.ratings.retain(|&ply, _| ply <= keep);
        self.thinking = false;
        self.resigned = false;
        self.announced_end = false;
        self.viewing = None;
        self.clear_marks();
    }

    fn play(&mut self, m: Move) {
        let mover = self.game.pos().turn();
        self.clock.tick(mover, !self.game.moves.is_empty());
        if self.clock.flagged.is_some() {
            return; // the flag fell first
        }
        self.clock.add_increment(mover);
        let captured = m.is_capture();
        self.game.push(m);
        self.sound(if self.game.pos().is_check() { Sound::Check } else if captured { Sound::Capture } else { Sound::Move });
        let _ = self.rater.send(Study::Rate((self.number, self.game.moves.len()), self.game.clone()));
        self.arrows.clear();
        self.marked.clear();
    }

    fn legal(&self, from: Square, to: Square) -> Vec<Move> {
        self.game.pos().legal_moves().into_iter().filter(|&m| ends(m) == (from, to)).collect()
    }

    /// A click or drop: a real move on your turn, otherwise a premove.
    fn attempt(&mut self, from: Square, to: Square) {
        self.selected = None;
        if from == to || self.over().is_some() || self.viewing.is_some() {
            return;
        }
        if self.game.pos().turn() != self.human {
            self.premoves.push((from, to));
            return;
        }
        let moves = self.legal(from, to);
        match moves.len() {
            0 => {}
            1 => {
                self.play(moves[0]);
                self.ask_fly();
            }
            _ => self.promoting = Some((from, to)),
        }
    }

    fn receive(&mut self) {
        while let Ok(reply) = self.replies.try_recv() {
            match reply {
                Reply::Ready { dots } => self.dots = dots,
                Reply::Status(s) => self.status = s,
                Reply::Thought { id, thought } => {
                    if id != (self.number, self.game.moves.len()) || self.over().is_some() {
                        continue;
                    }
                    self.thinking = false;
                    self.opinion = thought.value;
                    self.activity = thought.activity;
                    self.play(thought.mv);
                    if !self.premoves.is_empty() {
                        let (from, to) = self.premoves.remove(0);
                        let queen = self.legal(from, to).into_iter().find(|m| matches!(m.promotion(), None | Some(Role::Queen)));
                        match queen {
                            Some(m) if self.over().is_none() => {
                                self.play(m);
                                self.ask_fly();
                            }
                            _ => self.premoves.clear(),
                        }
                    }
                }
            }
        }
        while let Ok(result) = self.studied.try_recv() {
            match result {
                Studied::Rating((number, ply), rating) if number == self.number && self.review.is_none() => {
                    self.ratings.insert(ply, rating);
                }
                Studied::Position { number, ply, analysis } if number == self.number => {
                    if let Some(review) = &mut self.review {
                        // the review's verdicts replace the quick ones given during play
                        if let Some(r) = &analysis.rating {
                            self.ratings.insert(ply + 1, r.clone());
                        }
                        review[ply] = Some(analysis);
                    }
                }
                _ => {}
            }
        }
    }

    fn start_review(&mut self) {
        self.review = Some(vec![None; self.game.positions.len()]);
        self.show_ratings = true;
        self.clear_marks();
        self.go_to(0);
        let _ = self.rater.send(Study::Review(self.number, self.game.clone()));
    }

    fn go_to(&mut self, ply: usize) {
        self.viewing = (ply < self.game.moves.len()).then_some(ply);
        self.selected = None;
        self.dragging = None;
    }

    /// Positions (before the move) where you went wrong.
    fn your_mistakes(&self) -> Vec<usize> {
        (0..self.game.moves.len())
            .filter(|&i| self.game.positions[i].turn() == self.human)
            .filter(|&i| self.ratings.get(&(i + 1)).is_some_and(|r| r.better.is_some()))
            .collect()
    }

    fn review_panel(&mut self, ui: &mut egui::Ui) {
        let Some(review) = &self.review else { return };
        let shown = self.viewing.unwrap_or(self.game.moves.len());
        let done = review.iter().flatten().count();
        let total = review.len();
        let evals: Vec<Option<f32>> = review.iter().map(|a| a.as_ref().map(|a| a.eval)).collect();
        ui.strong("Game review");
        if done < total {
            ui.add(egui::ProgressBar::new(done as f32 / total as f32).text(format!("Stockfish is checking position {done} of {total}")));
        }
        // the graph: White's advantage above the middle line, Black's below; click to jump
        let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::click_and_drag());
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 6.0, Color32::from_gray(45));
        let step = r.width() / (total.max(2) - 1) as f32;
        let point = |i: usize, v: f32| pos2(r.left() + i as f32 * step, r.center().y - v * (r.height() / 2.0 - 6.0));
        for i in 1..total {
            if let (Some(a), Some(b)) = (evals[i - 1], evals[i]) {
                // shade White's share of the board under the line
                let (p, q) = (point(i - 1, a), point(i, b));
                let shade = vec![p, q, pos2(q.x, r.bottom()), pos2(p.x, r.bottom())];
                painter.add(egui::Shape::convex_polygon(shade, Color32::from_gray(150), Stroke::NONE));
                painter.line_segment([p, q], Stroke::new(2.0, Color32::WHITE));
            }
        }
        painter.line_segment([pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)], Stroke::new(1.0, ACCENT));
        for (&ply, rating) in &self.ratings {
            let colour = match rating.mark {
                "?!" => Color32::from_rgb(230, 190, 30),
                "?" => Color32::from_rgb(230, 125, 30),
                "??" => Color32::from_rgb(215, 45, 40),
                _ => continue,
            };
            if let Some(Some(v)) = evals.get(ply) {
                painter.circle_filled(point(ply, *v), 4.0, colour);
            }
        }
        let x = r.left() + shown as f32 * step;
        painter.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(2.0, Color32::from_rgb(70, 170, 240)));
        let clicked = response.interact_pointer_pos().map(|p| (((p.x - r.left()) / step).round().max(0.0) as usize).min(total - 1));

        // summary
        egui::Grid::new("summary").num_columns(3).min_col_width(100.0).show(ui, |ui| {
            let side = |mine: bool| -> Vec<&Rating> {
                self.ratings.iter().filter(|(ply, _)| (self.game.positions[**ply - 1].turn() == self.human) == mine).map(|(_, r)| r).collect()
            };
            let (you, fly) = (side(true), side(false));
            ui.label("");
            ui.strong("You");
            ui.strong("Fly");
            ui.end_row();
            ui.label("Accuracy");
            for list in [&you, &fly] {
                let mean = list.iter().map(|r| r.accuracy).sum::<f32>() / list.len().max(1) as f32;
                ui.label(if list.is_empty() { "-".into() } else { format!("{mean:.0}%") });
            }
            ui.end_row();
            for (name, mark) in [("Best", "★"), ("Inaccuracies", "?!"), ("Mistakes", "?"), ("Blunders", "??")] {
                ui.label(name);
                for list in [&you, &fly] {
                    ui.label(list.iter().filter(|r| r.mark == mark).count().to_string());
                }
                ui.end_row();
            }
        });

        // what happened from the position on the board
        let next = self.ratings.get(&(shown + 1)).map(|rating| {
            let who = if self.game.positions[shown].turn() == self.human { "You" } else { "The fly" };
            let better = rating.better.as_ref().map_or(String::new(), |b| format!(" {b} was better."));
            format!("{who} played {}: {}.{better}", self.game.san[shown], rating.label.to_lowercase())
        });
        ui.label(next.unwrap_or_default());
        ui.small("Green arrow: Stockfish's choice here. Orange arrow: a move that fell short.");
        let mistakes = self.your_mistakes();
        let before = mistakes.iter().rev().find(|&&p| p < shown).copied();
        let after = mistakes.iter().find(|&&p| p > shown).copied();
        let mut jump = clicked;
        ui.horizontal(|ui| {
            if ui.add_enabled(before.is_some(), egui::Button::new("Previous mistake")).clicked() {
                jump = before;
            }
            if ui.add_enabled(after.is_some(), egui::Button::new("Next mistake")).clicked() {
                jump = after;
            }
            if ui.button("Close review").clicked() {
                jump = Some(self.game.moves.len());
                self.review = None;
            }
        });
        if let Some(ply) = jump {
            self.go_to(ply);
        }
    }

    /// The pieces to draw, with queued premoves shown as if played.
    fn pieces(&self) -> Vec<Option<Piece>> {
        let ply = self.viewing.unwrap_or(self.game.moves.len());
        let mut board: Vec<Option<Piece>> = Square::ALL.iter().map(|&s| self.game.positions[ply].board().piece_at(s)).collect();
        if self.viewing.is_none() {
            for &(from, to) in &self.premoves {
                board[to as usize] = board[from as usize].take();
            }
        }
        board
    }

    fn square_rect(&self, board: Rect, sq: Square) -> Rect {
        let (file, rank) = (sq as usize % 8, sq as usize / 8);
        let (col, row) = if self.flipped { (7 - file, rank) } else { (file, 7 - rank) };
        let s = board.width() / 8.0;
        Rect::from_min_size(board.min + vec2(col as f32 * s, row as f32 * s), vec2(s, s))
    }

    fn square_at(&self, board: Rect, p: egui::Pos2) -> Option<Square> {
        board.contains(p).then(|| Square::ALL.into_iter().find(|&sq| self.square_rect(board, sq).contains(p))).flatten()
    }

    fn board(&mut self, ui: &mut egui::Ui) {
        let room = ui.available_size();
        let side = (room.x - 26.0).min(room.y - 84.0).max(320.0);
        self.player_line(ui, self.flipped, side);
        ui.horizontal(|ui| {
            // evaluation bar: the fly's opinion
            let (bar, _) = ui.allocate_exact_size(vec2(14.0, side), Sense::hover());
            ui.painter().rect_filled(bar, 3.0, Color32::from_gray(30));
            let ply = self.viewing.unwrap_or(self.game.moves.len());
            let reviewed = self.review.as_ref().and_then(|r| r[ply].as_ref()).map(|a| a.eval);
            let h = side * (0.5 + 0.5 * reviewed.unwrap_or(self.opinion));
            let filled = if self.flipped {
                Rect::from_min_size(bar.min, vec2(14.0, h))
            } else {
                Rect::from_min_size(pos2(bar.min.x, bar.max.y - h), vec2(14.0, h))
            };
            ui.painter().rect_filled(filled, 3.0, Color32::from_gray(225));
            let (board, response) = ui.allocate_exact_size(vec2(side, side), Sense::click_and_drag());
            self.board_input(ui, board, &response);
            self.paint_board(ui, board);
            self.promotion_picker(ui, board);
        });
        self.player_line(ui, !self.flipped, side);
    }

    /// Name and captured pieces for one side.
    fn player_line(&self, ui: &mut egui::Ui, white: bool, width: f32) {
        let colour = if white { Color::White } else { Color::Black };
        let pos = &self.game.positions[self.viewing.unwrap_or(self.game.moves.len())];
        let mut taken = Vec::new();
        let mut lead = 0;
        for (role, start) in [(Role::Pawn, 8), (Role::Knight, 2), (Role::Bishop, 2), (Role::Rook, 2), (Role::Queen, 1)] {
            let count = |c| (pos.board().by_piece(Piece { color: c, role })).count() as i32;
            for _ in 0..(start - count(!colour)).max(0) {
                taken.push(role);
            }
            lead += coach::value(role) / 100 * (count(colour) - count(!colour));
        }
        let name = if colour == self.human { "You".to_string() } else { format!("Fly Chess ({})", self.level.name()) };
        ui.allocate_ui(vec2(width + 22.0, 30.0), |ui| {
            ui.set_width(width + 22.0);
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                ui.strong(name);
                let (r, _) = ui.allocate_exact_size(vec2(taken.len() as f32 * 13.0 + 10.0, 24.0), Sense::hover());
                for (i, role) in taken.iter().enumerate() {
                    let centre = r.left_center() + vec2(12.0 + i as f32 * 13.0, 0.0);
                    ui.painter().circle_filled(centre, 9.0, Color32::from_gray(if colour == Color::White { 130 } else { 70 }));
                    self.art.draw(ui.painter(), centre, 22.0, Piece { color: !colour, role: *role });
                }
                if lead > 0 {
                    ui.label(format!("+{lead}"));
                }
                if self.clock.enabled() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let active = !self.game.moves.is_empty() && self.over().is_none() && self.game.pos().turn() == colour;
                        let low = self.clock.left(colour) < std::time::Duration::from_secs(20);
                        let text = egui::RichText::new(self.clock.show(colour)).monospace().size(20.0);
                        let (fill, ink) = match (active, low) {
                            (_, true) => (Color32::from_rgb(170, 40, 35), Color32::WHITE),
                            (true, false) => (Color32::from_gray(225), Color32::BLACK),
                            _ => (Color32::from_gray(45), Color32::from_gray(170)),
                        };
                        egui::Frame::new().fill(fill).corner_radius(4).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| ui.label(text.color(ink)));
                    });
                }
            });
        });
    }

    fn board_input(&mut self, ui: &egui::Ui, board: Rect, response: &egui::Response) {
        if self.promoting.is_some() {
            return;
        }
        // Handle every button event in order, at the position where it happened, so that
        // quick clicks are never merged or misplaced.
        let events: Vec<(egui::Pos2, egui::PointerButton, bool)> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::PointerButton { pos, button, pressed, .. } => Some((*pos, *button, *pressed)),
                    _ => None,
                })
                .collect()
        });
        for (pos, button, pressed) in events {
            let square = self.square_at(board, pos);
            // ignore presses on anything floating above the board, such as an open menu
            if pressed && !response.contains_pointer() {
                continue;
            }
            match (button, pressed) {
                // right button: cancel premoves, or draw arrows and highlights
                (egui::PointerButton::Secondary, true) => {
                    if !self.premoves.is_empty() {
                        self.premoves.clear();
                    } else {
                        self.right_from = square;
                    }
                    self.selected = None;
                    self.dragging = None;
                }
                (egui::PointerButton::Secondary, false) => {
                    if let (Some(a), Some(b)) = (self.right_from.take(), square) {
                        if a == b {
                            match self.marked.iter().position(|&s| s == a) {
                                Some(i) => { self.marked.remove(i); }
                                None => self.marked.push(a),
                            }
                        } else {
                            match self.arrows.iter().position(|&x| x == (a, b)) {
                                Some(i) => { self.arrows.remove(i); }
                                None => self.arrows.push((a, b)),
                            }
                        }
                    }
                }
                (egui::PointerButton::Primary, true) if self.viewing.is_none() && self.over().is_none() => {
                    self.arrows.clear();
                    self.marked.clear();
                    let Some(s) = square else { continue };
                    if self.pieces()[s as usize].is_some_and(|p| p.color == self.human) {
                        self.selected = Some(s);
                        self.dragging = Some(s);
                    } else if let Some(from) = self.selected {
                        self.attempt(from, s);
                    }
                }
                (egui::PointerButton::Primary, false) => {
                    if let (Some(from), Some(to)) = (self.dragging.take(), square) {
                        if from != to {
                            self.attempt(from, to);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn paint_board(&self, ui: &egui::Ui, board: Rect) {
        let painter = ui.painter();
        let pieces = self.pieces();
        let s = board.width() / 8.0;
        let ply = self.viewing.unwrap_or(self.game.moves.len());
        let last = ply.checked_sub(1).map(|i| ends(self.game.moves[i]));
        let pos = &self.game.positions[ply];
        for sq in Square::ALL {
            let r = self.square_rect(board, sq);
            let light = (sq as usize % 8 + sq as usize / 8) % 2 == 1;
            painter.rect_filled(r, 0.0, if light { LIGHT } else { DARK });
            let tint = |c: Color32| {
                painter.rect_filled(r, 0.0, c);
            };
            if last.is_some_and(|(a, b)| a == sq || b == sq) {
                tint(Color32::from_rgba_unmultiplied(232, 197, 71, 110));
            }
            if pos.is_check() && pos.board().king_of(pos.turn()) == Some(sq) {
                tint(Color32::from_rgba_unmultiplied(220, 40, 30, 150));
            }
            if self.viewing.is_none() && self.premoves.iter().any(|&(a, b)| a == sq || b == sq) {
                tint(Color32::from_rgba_unmultiplied(200, 60, 60, 140));
            }
            if self.marked.contains(&sq) {
                tint(Color32::from_rgba_unmultiplied(230, 80, 60, 170));
            }
            if self.selected == Some(sq) {
                tint(Color32::from_rgba_unmultiplied(47, 158, 119, 150));
            }
            // coordinates
            let ink = if light { DARK } else { LIGHT };
            let font = FontId::proportional(s * 0.16);
            let (file, rank) = (sq as usize % 8, sq as usize / 8);
            if rank == if self.flipped { 7 } else { 0 } {
                painter.text(r.right_bottom() - vec2(3.0, 2.0), Align2::RIGHT_BOTTOM, &"abcdefgh"[file..file + 1], font.clone(), ink);
            }
            if file == if self.flipped { 7 } else { 0 } {
                painter.text(r.left_top() + vec2(3.0, 2.0), Align2::LEFT_TOP, (rank + 1).to_string(), font, ink);
            }
        }
        for sq in Square::ALL {
            if let Some(p) = pieces[sq as usize] {
                if self.dragging != Some(sq) {
                    self.art.draw(painter, self.square_rect(board, sq).center(), s * 0.94, p);
                }
            }
        }
        // where the selected piece can go
        if let (Some(from), None) = (self.selected, self.viewing) {
            if pos.turn() == self.human {
                for m in pos.legal_moves() {
                    let (a, to) = ends(m);
                    if a == from {
                        let c = Color32::from_rgba_unmultiplied(20, 90, 60, 130);
                        let centre = self.square_rect(board, to).center();
                        if pieces[to as usize].is_some() {
                            painter.circle_stroke(centre, s * 0.45, Stroke::new(s * 0.07, c));
                        } else {
                            painter.circle_filled(centre, s * 0.15, c);
                        }
                    }
                }
            }
        }
        let arrow = |a: Square, b: Square, colour: Color32| {
            let (from, to) = (self.square_rect(board, a).center(), self.square_rect(board, b).center());
            let dir = (to - from).normalized();
            let side = vec2(-dir.y, dir.x);
            let neck = to - dir * s * 0.36;
            painter.line_segment([from + dir * s * 0.25, neck], Stroke::new(s * 0.16, colour));
            painter.add(egui::Shape::convex_polygon(vec![to - dir * s * 0.05, neck + side * s * 0.24, neck - side * s * 0.24], colour, Stroke::NONE));
        };
        if let Some(analysis) = self.review.as_ref().and_then(|r| r[ply].as_ref()) {
            if analysis.rating.as_ref().is_some_and(|r| r.better.is_some()) {
                let (a, b) = ends(self.game.moves[ply]);
                arrow(a, b, Color32::from_rgba_unmultiplied(230, 125, 30, 190));
            }
            if let Some(best) = analysis.best {
                let (a, b) = ends(best);
                arrow(a, b, Color32::from_rgba_unmultiplied(70, 160, 60, 190));
            }
        }
        for &(a, b) in &self.arrows {
            arrow(a, b, ARROW);
        }
        // the move's rating, as a badge on the square it landed on
        if self.show_ratings {
            if let (Some(rating), Some((_, to))) = (self.ratings.get(&ply), last) {
                if !rating.mark.is_empty() {
                    let c = self.square_rect(board, to).right_top() + vec2(-s * 0.14, s * 0.14);
                    let fill = match rating.mark {
                        "★" => Color32::from_rgb(60, 140, 60),
                        "?!" => Color32::from_rgb(190, 150, 20),
                        "?" => Color32::from_rgb(220, 120, 30),
                        _ => Color32::from_rgb(200, 45, 40),
                    };
                    painter.circle_filled(c, s * 0.17, fill);
                    painter.text(c, Align2::CENTER_CENTER, rating.mark, FontId::new(s * 0.2, FontFamily::Name("chess".into())), Color32::WHITE);
                }
            }
        }
        if let (Some(from), Some(p)) = (self.dragging, ui.input(|i| i.pointer.interact_pos())) {
            if let Some(piece) = pieces[from as usize] {
                self.art.draw(painter, p, s * 1.05, piece);
            }
        }
        painter.rect_stroke(board, 0.0, Stroke::new(1.0, Color32::BLACK), StrokeKind::Outside);
    }

    fn promotion_picker(&mut self, ui: &mut egui::Ui, board: Rect) {
        let Some((from, to)) = self.promoting else { return };
        let s = board.width() / 8.0;
        ui.painter().rect_filled(board, 0.0, Color32::from_black_alpha(150));
        let colour = self.human;
        for (i, role) in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight].into_iter().enumerate() {
            let r = Rect::from_min_size(board.center() + vec2((i as f32 - 2.0) * s, -s / 2.0), vec2(s, s));
            let response = ui.interact(r, ui.scope_id().with(("promote", i)), Sense::click());
            ui.painter().rect_filled(r.shrink(3.0), 6.0, if response.hovered() { ACCENT } else { LIGHT });
            self.art.draw(ui.painter(), r.center(), s * 0.9, Piece { color: colour, role });
            if response.clicked() {
                self.promoting = None;
                if let Some(m) = self.legal(from, to).into_iter().find(|m| m.promotion() == Some(role)) {
                    self.play(m);
                    self.ask_fly();
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.promoting = None;
        }
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        let headline = match self.over() {
            Some(r) => r,
            None if self.dots.is_empty() => "Waking the fly…".into(),
            None if self.viewing.is_some() => "Looking back (press End to return)".into(),
            None if self.thinking => "The fly is thinking… you can premove".into(),
            None => "Your move".into(),
        };
        ui.heading(headline);
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("level").selected_text(self.level.name()).show_ui(ui, |ui| {
                for l in Level::ALL {
                    ui.selectable_value(&mut self.level, l, l.name()).on_hover_text(l.explain());
                }
            });
            if ui.button("New as White").clicked() {
                self.new_game(Color::White);
            }
            if ui.button("New as Black").clicked() {
                self.new_game(Color::Black);
            }
        });
        ui.small(self.level.explain());
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("clock").selected_text(CONTROLS[self.control].0).show_ui(ui, |ui| {
                for (i, c) in CONTROLS.iter().enumerate() {
                    ui.selectable_value(&mut self.control, i, c.0);
                }
            });
            if self.control != self.clock.control {
                ui.small("applies to the next game");
            }
            let mut sounds = !self.muted;
            if ui.checkbox(&mut sounds, "Sounds").changed() {
                self.muted = !sounds;
            }
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.clock.enabled(), egui::Button::new("Take back")).clicked() {
                self.take_back();
            }
            if ui.button("Flip").clicked() {
                self.flipped = !self.flipped;
            }
            if ui.add_enabled(self.over().is_none() && !self.game.moves.is_empty(), egui::Button::new("Resign")).clicked() {
                self.resigned = true;
                self.premoves.clear();
            }
            if ui.button("Copy moves").clicked() {
                let text: Vec<String> = self.game.san.chunks(2).enumerate().map(|(i, p)| format!("{}. {}", i + 1, p.join(" "))).collect();
                ui.ctx().copy_text(text.join(" "));
            }
            ui.checkbox(&mut self.show_ratings, "Ratings");
        });
        if self.over().is_some() && !self.game.moves.is_empty() && self.review.is_none() {
            let button = egui::Button::new(egui::RichText::new("Review game").strong().color(Color32::BLACK)).fill(ACCENT);
            if ui.add_enabled(self.status.teacher, button).clicked() {
                self.start_review();
            }
        }
        ui.separator();
        self.move_list(ui);
        ui.separator();
        if self.review.is_some() {
            return self.review_panel(ui);
        }
        self.learning_panel(ui);
        ui.separator();
        self.brain_view(ui);
    }

    fn move_list(&mut self, ui: &mut egui::Ui) {
        let shown = self.viewing.unwrap_or(self.game.moves.len());
        let mut goto = None;
        egui::ScrollArea::vertical().max_height(170.0).min_scrolled_height(170.0).auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            egui::Grid::new("moves").num_columns(3).min_col_width(90.0).show(ui, |ui| {
                for (n, pair) in self.game.san.chunks(2).enumerate() {
                    ui.label(format!("{}.", n + 1));
                    for (i, san) in pair.iter().enumerate() {
                        let ply = n * 2 + i + 1;
                        let mark = if self.show_ratings { self.ratings.get(&ply).map_or("", |r| r.mark) } else { "" };
                        if ui.selectable_label(ply == shown, format!("{san} {mark}")).clicked() {
                            goto = Some(ply);
                        }
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(r) = self.ratings.get(&shown).filter(|_| self.show_ratings && self.review.is_none()) {
            let better = r.better.as_ref().map_or(String::new(), |b| format!(". {b} was better"));
            ui.label(format!("{}: {}{better}", self.game.san[shown - 1], r.label));
        }
        let count = |mark: &str, mine: bool| {
            self.ratings.iter().filter(|(ply, r)| r.mark == mark && (self.game.positions[**ply - 1].turn() == self.human) == mine).count()
        };
        if self.over().is_some() && self.show_ratings && self.review.is_none() {
            for (who, mine) in [("You", true), ("Fly", false)] {
                ui.label(format!("{who}: {} best, {} inaccuracies, {} mistakes, {} blunders", count("★", mine), count("?!", mine), count("?", mine), count("??", mine)));
            }
        }
        let (left, right, home, end) = ui.input(|i| {
            use egui::Key;
            (i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::Home), i.key_pressed(Key::End))
        });
        if left { goto = Some(shown.saturating_sub(1)); }
        if right { goto = Some(shown + 1); }
        if home { goto = Some(0); }
        if end { goto = Some(self.game.moves.len()); }
        if let Some(ply) = goto {
            self.go_to(ply);
        }
    }

    fn learning_panel(&mut self, ui: &mut egui::Ui) {
        let teacher = if self.status.teacher { "Teacher: Stockfish" } else { "Teacher: simple coach (Stockfish not found)" };
        ui.strong(format!("Learning (experimental). {teacher}"));
        ui.horizontal(|ui| {
            let mut learning = self.status.learning;
            if ui.checkbox(&mut learning, "Learn while playing").changed() {
                self.status.learning = learning;
                let _ = self.fly.send(Command::Learning(learning));
            }
            let label = if self.status.practising { "Stop practice" } else { "Start practice" };
            if ui.button(label).clicked() {
                self.status.practising = !self.status.practising;
                let _ = self.fly.send(Command::Practise(self.status.practising));
            }
            if ui.button("Learning graph").clicked() {
                self.show_graph = !self.show_graph;
            }
        });
        ui.label(format!("{} positions studied, {} practice games", self.status.learned, self.status.games));
        ui.horizontal(|ui| {
            let pretty = |n: &str| {
                let mut parts = n.trim_end_matches(".fly").split('-');
                let kind = parts.next().unwrap_or("");
                let studied = parts.nth(1).unwrap_or("?");
                format!("{kind}, {studied} studied")
            };
            let selected = if self.checkpoint.is_empty() { "Choose checkpoint".into() } else { pretty(&self.checkpoint) };
            egui::ComboBox::from_id_salt("ck").width(200.0).selected_text(selected).show_ui(ui, |ui| {
                for (i, name) in self.status.checkpoints.iter().enumerate() {
                    ui.selectable_value(&mut self.checkpoint, name.clone(), format!("{}. {}", i + 1, pretty(name)));
                }
            });
            if ui.add_enabled(!self.checkpoint.is_empty(), egui::Button::new("Load")).clicked() {
                let _ = self.fly.send(Command::Load(self.checkpoint.clone()));
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Save checkpoint").clicked() {
                let _ = self.fly.send(Command::Save);
            }
            if ui.button("Original fly").clicked() {
                let _ = self.fly.send(Command::Reset);
            }
        });
    }

    fn graph_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_graph;
        egui::Window::new("Learning graph").open(&mut open).collapsible(false).resizable(false).default_pos(pos2(60.0, 80.0)).show(ctx, |ui| {
            let graph = &self.status.graph;
            let (Some(original), Some((studied, now))) = (graph.original, graph.now) else {
                ui.label("Waking the fly…");
                return;
            };
            let per100 = |s: f32| s * 100.0;
            ui.label("Blunders per 100 moves in a fixed 200-position exam. Lower is better.");
            let (r, _) = ui.allocate_exact_size(vec2(600.0, 320.0), Sense::hover());
            let painter = ui.painter_at(r);
            painter.rect_filled(r, 6.0, Color32::from_gray(22));
            let plot = Rect::from_min_max(r.min + vec2(42.0, 12.0), r.max - vec2(14.0, 28.0));
            let points = graph.live.iter().chain(&graph.checkpoints);
            let most = points.clone().map(|p| p.0).max().unwrap_or(0).max(1000) as f32;
            let top = points.map(|p| per100(p.1.blunders)).fold(per100(original.blunders) + 10.0, f32::max).ceil() + 2.0;
            let bottom = graph.live.iter().chain(&graph.checkpoints).map(|p| per100(p.1.blunders)).fold(per100(original.blunders) - 10.0, f32::min).floor().max(2.0) - 2.0;
            let at = |x: u64, y: f32| pos2(plot.left() + x as f32 / most * plot.width(), plot.bottom() - (y - bottom) / (top - bottom) * plot.height());
            let font = FontId::proportional(12.0);
            let ink = Color32::from_gray(160);
            // changes inside this band could easily be chance
            let base = per100(original.blunders);
            painter.rect_filled(Rect::from_min_max(pos2(plot.left(), at(0, base + 6.0).y), pos2(plot.right(), at(0, base - 6.0).y)), 0.0, Color32::from_gray(48));
            painter.add(egui::Shape::dashed_line(&[at(0, base), pos2(plot.right(), at(0, base).y)], Stroke::new(1.5, ink), 6.0, 4.0));
            for i in 0..=4 {
                let v = bottom + (top - bottom) * i as f32 / 4.0;
                painter.text(pos2(plot.left() - 6.0, at(0, v).y), Align2::RIGHT_CENTER, format!("{v:.0}"), font.clone(), ink);
            }
            painter.text(pos2(plot.left(), r.bottom() - 6.0), Align2::LEFT_BOTTOM, "0", font.clone(), ink);
            painter.text(pos2(plot.right(), r.bottom() - 6.0), Align2::RIGHT_BOTTOM, format!("{most:.0} positions studied"), font.clone(), ink);
            for pair in graph.live.windows(2) {
                painter.line_segment([at(pair[0].0, per100(pair[0].1.blunders)), at(pair[1].0, per100(pair[1].1.blunders))], Stroke::new(2.0, ACCENT));
            }
            for p in &graph.checkpoints {
                painter.circle_filled(at(p.0, per100(p.1.blunders)), 3.5, Color32::from_rgb(70, 170, 240));
            }
            painter.circle_filled(at(studied, per100(now.blunders)), 5.0, ACCENT);
            ui.label(format!("Original fly: {base:.0}.  Now: {:.0}, after {studied} positions.", per100(now.blunders)));
            ui.small("Gold: this session. Blue: saved checkpoints. Dashed: the original fly. Inside the grey band, a change may just be chance.");
            ui.small("In testing, practice did not make the fly better: its brain never changes, only a small decoder.");
        });
        self.show_graph = open;
    }

    fn brain_view(&self, ui: &mut egui::Ui) {
        ui.small("9,000 of the fly's neurons. Brighter means more active after its latest move.");
        let size = ui.available_size().max(vec2(200.0, 120.0));
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 8.0, Color32::from_rgb(7, 8, 11));
        let tall = self.dots.iter().map(|d| d[1]).fold(0.01, f32::max);
        let k = (r.width() - 16.0).min((r.height() - 16.0) / tall);
        let origin = r.center() - vec2(k, tall * k) / 2.0;
        let time = ui.input(|i| i.time) as f32;
        let mut mesh = egui::Mesh::default();
        for (i, d) in self.dots.iter().enumerate() {
            let mut a = self.activity.get(i).map_or(0.0, |v| (v * 3.0).min(1.0));
            if self.thinking {
                a = (a * 0.4).max((time * 6.0 - d[0] * 14.0).sin().powi(8) * 0.7);
            }
            let colour = Color32::from_rgb((60.0 + 195.0 * a) as u8, (70.0 + 130.0 * a) as u8, (100.0 - 40.0 * a) as u8);
            mesh.add_colored_rect(Rect::from_min_size(origin + vec2(d[0], d[1]) * k, vec2(1.5 + a, 1.5 + a)), colour);
        }
        painter.add(mesh);
        if self.thinking {
            ui.ctx().request_repaint();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.keep_time(ui.ctx());
        self.receive();
        egui::Panel::right("side").exact_size(420.0).show(ui, |ui| self.side_panel(ui));
        egui::CentralPanel::default().show(ui, |ui| self.board(ui));
        if self.show_graph {
            self.graph_window(ui.ctx());
        }
    }

    fn on_exit(&mut self) {
        // give the fly a moment to save what it learned
        let (done, finished) = std::sync::mpsc::channel();
        let _ = self.fly.send(Command::Quit(done));
        let _ = finished.recv_timeout(std::time::Duration::from_secs(3));
    }
}
