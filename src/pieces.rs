//! The piece pictures (see assets/pieces/CREDITS.txt), drawn once at start-up.
use eframe::egui::{self, pos2, Color32, Rect, TextureHandle, TextureOptions};
use resvg::{tiny_skia, usvg};
use shakmaty::{Color, Piece, Role};

macro_rules! svg {
    ($($name:literal),*) => { [$(include_bytes!(concat!("../assets/pieces/", $name, ".svg")) as &[u8]),*] };
}
static SVGS: [&[u8]; 12] = svg!("wP", "wN", "wB", "wR", "wQ", "wK", "bP", "bN", "bB", "bR", "bQ", "bK");
const PIXELS: u32 = 180;

pub fn rasterise(data: &[u8]) -> Option<egui::ColorImage> {
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(PIXELS, PIXELS)?;
    let scale = PIXELS as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(egui::ColorImage::from_rgba_premultiplied([PIXELS as usize; 2], pixmap.data()))
}

pub fn all_render() -> bool {
    SVGS.iter().all(|s| rasterise(s).is_some_and(|i| i.pixels().iter().any(|p| p.a() > 0)))
}

pub struct Pieces(Vec<TextureHandle>);

impl Pieces {
    pub fn load(ctx: &egui::Context) -> Pieces {
        let options = TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };
        Pieces(SVGS.iter().enumerate().map(|(i, s)| ctx.load_texture(format!("piece{i}"), rasterise(s).expect("built-in picture"), options)).collect())
    }

    /// Draws a piece in a square of the given size.
    pub fn draw(&self, painter: &egui::Painter, centre: egui::Pos2, size: f32, piece: Piece) {
        let role = match piece.role {
            Role::Pawn => 0,
            Role::Knight => 1,
            Role::Bishop => 2,
            Role::Rook => 3,
            Role::Queen => 4,
            Role::King => 5,
        };
        let texture = &self.0[role + if piece.color == Color::White { 0 } else { 6 }];
        let area = Rect::from_center_size(centre, egui::vec2(size, size));
        painter.image(texture.id(), area, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
}
