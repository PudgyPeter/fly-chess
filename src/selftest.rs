//! `FlyChess.exe --selftest report.txt`: checks the installed app without opening a window.
use crate::chess_game::{features, uci, Game};
use crate::fly::{Fly, Level};
use crate::teacher::Teacher;
use shakmaty::Position;
use std::fmt::Write;
use std::time::Instant;

pub fn run(report: &str) {
    let mut log = String::new();
    let ok = check(&mut log);
    let _ = writeln!(log, "{}", if ok.is_some() { "PASS" } else { "FAIL" });
    let _ = std::fs::write(report, &log);
    print!("{log}");
    std::process::exit(if ok.is_some() { 0 } else { 1 });
}

fn check(log: &mut String) -> Option<()> {
    let folder = std::env::temp_dir().join(format!("flychess-selftest-{}", std::process::id()));
    (crate::pieces::all_render() && crate::sound::bank().iter().all(|w| w.len() > 1000)).then_some(())?;
    writeln!(log, "piece pictures and sounds built").ok()?;
    let teacher = Teacher::start();
    writeln!(log, "Stockfish found: {}", teacher.is_some()).ok()?;
    teacher.as_ref()?;
    let mut fly = Fly::new(folder.clone(), teacher);
    let mut game = Game::new();
    game.push(game.pos().legal_moves().into_iter().find(|m| uci(*m) == "e2e4")?);

    // the Rust brain must agree with the original Python one
    let moves = game.pos().legal_moves();
    let boards: Vec<_> = moves.iter().map(|&m| { let mut p = game.pos().clone(); p.play_unchecked(m); features(&p) }).collect();
    let start = Instant::now();
    let (z, _) = fly.brain.read(&boards);
    let millis = start.elapsed().as_millis();
    let mut worst = 0.0f32;
    for line in include_str!("../tests/reference.txt").lines() {
        let (name, value) = line.split_once(' ')?;
        let i = moves.iter().position(|m| uci(*m) == name)?;
        worst = worst.max((fly.decoder.value(&z[i]) - value.parse::<f32>().ok()?).abs());
    }
    writeln!(log, "{} positions in {millis} ms; largest difference from Python {worst:.5}", boards.len()).ok()?;
    (worst < 0.01).then_some(())?;

    let score = crate::exam::Exam::read(crate::exam::BUILT_IN, fly.brain.outputs()).sit(&fly.decoder);
    writeln!(log, "exam: {:.0} blunders per 100", score.blunders * 100.0).ok()?;
    (score.blunders > 0.05 && score.blunders < 0.6).then_some(())?;
    fly.learning = true;
    for level in Level::ALL {
        let start = Instant::now();
        let t = fly.think(&game, level)?;
        writeln!(log, "{}: {} ({} ms)", level.name(), uci(t.mv), start.elapsed().as_millis()).ok()?;
    }
    (fly.decoder.learned > 0 && fly.save("manual")).then_some(())?;
    let name = fly.checkpoints().first()?.clone();
    fly.reset();
    (fly.load(&name) && fly.decoder.learned > 0).then_some(())?;
    // review the quickest possible loss
    let mut lost = Game::new();
    for name in ["f2f3", "e7e5", "g2g4", "d8h4"] {
        lost.push(lost.pos().legal_moves().into_iter().find(|m| uci(*m) == name)?);
    }
    let teacher = fly.teacher.as_mut()?;
    let all: Option<Vec<_>> = (0..lost.positions.len()).map(|ply| crate::review::analyse(teacher, &lost, ply)).collect();
    let all = all?;
    let blunder = all[2].rating.as_ref()?;
    (blunder.label == "Blunder" && all[4].eval == -1.0).then_some(())?;
    writeln!(log, "review calls g4 a {}; checkpoints work", blunder.label).ok()?;
    let _ = std::fs::remove_dir_all(folder);
    Some(())
}
