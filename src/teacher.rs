//! Stockfish, spoken to over UCI. Used as teacher, move rater and helper for the top difficulty.
use crate::chess_game::{fen, uci};
use shakmaty::{Chess, Move, Position};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub struct Teacher {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

fn find() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.parent()?.join(if cfg!(windows) { "stockfish.exe" } else { "stockfish" });
    [std::env::var_os("STOCKFISH").map(PathBuf::from), Some(beside), Some("/usr/games/stockfish".into())]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
}

impl Teacher {
    pub fn start() -> Option<Teacher> {
        let mut cmd = Command::new(find()?);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000); // no console window
        let mut child = cmd.spawn().ok()?;
        let input = child.stdin.take()?;
        let output = BufReader::new(child.stdout.take()?);
        let mut t = Teacher { child, input, output };
        t.send("uci");
        t.wait_for("uciok")?;
        t.send("setoption name MultiPV value 256");
        t.send("isready");
        t.wait_for("readyok")?;
        Some(t)
    }

    fn send(&mut self, line: &str) {
        let _ = writeln!(self.input, "{line}");
        let _ = self.input.flush();
    }

    fn line(&mut self) -> Option<String> {
        let mut s = String::new();
        (self.output.read_line(&mut s).ok()? > 0).then(|| s.trim().to_string())
    }

    fn wait_for(&mut self, word: &str) -> Option<()> {
        while self.line()? != word {}
        Some(())
    }

    /// Every legal move with its score in centipawns for the side to move.
    pub fn scores(&mut self, pos: &Chess, depth: u32) -> Option<Vec<(Move, i32)>> {
        let legal = pos.legal_moves();
        let mut found: Vec<Option<i32>> = vec![None; legal.len()];
        self.send(&format!("position fen {}", fen(pos)));
        self.send(&format!("go depth {depth}"));
        loop {
            let line = self.line()?;
            if line.starts_with("bestmove") {
                break;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            let at = |key: &str| words.iter().position(|w| *w == key);
            let (Some(score), Some(pv)) = (at("score"), at("pv")) else { continue };
            let (Some(kind), Some(value), Some(first)) = (words.get(score + 1), words.get(score + 2), words.get(pv + 1)) else { continue };
            let Ok(value) = value.parse::<i32>() else { continue };
            let cp = if *kind == "mate" { if value > 0 { 3000 - value } else { -3000 - value } } else { value };
            if let Some(i) = legal.iter().position(|m| uci(*m) == *first) {
                found[i] = Some(cp);
            }
        }
        Some(legal.iter().zip(found).filter_map(|(m, s)| s.map(|s| (*m, s))).collect())
    }
}

impl Drop for Teacher {
    fn drop(&mut self) {
        self.send("quit");
        let _ = self.child.wait();
    }
}
