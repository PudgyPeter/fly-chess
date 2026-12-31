//! Developer commands: build the exams, and measure whether practice helps.
use crate::exam::Exam;
use crate::fly::Fly;
use crate::teacher::Teacher;

pub fn make_exam(path: &str, count: usize) {
    let mut fly = Fly::new(std::env::temp_dir().join("flychess-lab"), None);
    let mut teacher = Teacher::start().expect("Stockfish is needed");
    std::fs::write(path, Exam::make(&mut fly, &mut teacher, count)).expect("write exam");
}

/// Practises from the original decoder and sits the given exams along the way.
pub fn study(total: u64, exams: &[String]) {
    let mut fly = Fly::new(std::env::temp_dir().join("flychess-lab"), Teacher::start());
    assert!(fly.teacher.is_some(), "Stockfish is needed");
    fly.learning = true;
    let outputs = fly.brain.outputs();
    let exams: Vec<Exam> = exams.iter().map(|p| Exam::read(&std::fs::read(p).expect("exam"), outputs)).collect();
    let mut practice = crate::worker::Practice::new();
    let mut next = 0;
    while fly.decoder.learned <= total {
        if fly.decoder.learned >= next {
            let marks: Vec<String> = exams.iter().map(|e| { let s = e.sit(&fly.decoder); format!("lost {:.3} blunders {:.3}", s.lost, s.blunders) }).collect();
            println!("studied {:6}: {}", fly.decoder.learned, marks.join(" | "));
            next += total / 10;
        }
        practice.one_move(&mut fly);
    }
}
