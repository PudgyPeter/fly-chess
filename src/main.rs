#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod brain;
mod chess_game;
mod clock;
mod coach;
mod fly;
mod pieces;
mod review;
mod selftest;
mod sound;
mod teacher;
mod ui;
mod worker;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--selftest") {
        selftest::run(args.get(2).map_or("selftest.txt", |s| s));
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1180.0, 800.0]).with_min_inner_size([900.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native("Fly Chess", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc)))))
}
