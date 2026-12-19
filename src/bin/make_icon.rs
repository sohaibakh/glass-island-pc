//! Draws the app icon (res/island.ico): a small pill for the tray sizes and
//! a glowing island tile for the larger sizes. Usage: make-icon <out.ico>

use tiny_skia::*;

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    glass_island_pc::icons::rounded(glass_island_pc::geom::R::new(x, y, w, h), r).unwrap()
}

fn draw(size: u32) -> Pixmap {
    let s = size as f32;
    let mut p = Pixmap::new(size, size).unwrap();
    let grad = |x0, y0, x1, y1, a: Color, b: Color| {
        LinearGradient::new(Point::from_xy(x0, y0), Point::from_xy(x1, y1), vec![GradientStop::new(0.0, a), GradientStop::new(1.0, b)], SpreadMode::Pad, Transform::identity()).unwrap()
    };
    let blue = Color::from_rgba8(110, 150, 255, 255);
    let pink = Color::from_rgba8(235, 110, 200, 255);
    if size <= 32 {
        // Tray: a pill with a coloured rim, readable on light and dark taskbars.
        let (w, h) = (s * 0.94, s * 0.5);
        let (x, y) = ((s - w) / 2.0, (s - h) / 2.0);
        let mut paint = Paint { shader: grad(x, y, x + w, y + h, blue, pink), anti_alias: true, ..Paint::default() };
        p.fill_path(&rounded(x, y, w, h, h / 2.0), &paint, FillRule::Winding, Transform::identity(), None);
        let k = (s / 16.0).max(1.0) * 1.3;
        paint.shader = Shader::SolidColor(Color::from_rgba8(0, 0, 0, 255));
        p.fill_path(&rounded(x + k, y + k, w - 2.0 * k, h - 2.0 * k, h / 2.0 - k), &paint, FillRule::Winding, Transform::identity(), None);
        paint.shader = Shader::SolidColor(Color::from_rgba8(255, 255, 255, 255));
        let d = h * 0.34;
        p.fill_path(&PathBuilder::from_circle(x + w - h / 2.0, y + h / 2.0, d / 2.0).unwrap(), &paint, FillRule::Winding, Transform::identity(), None);
    } else {
        // Tile: gradient rounded square with a black island and glow.
        let mut paint = Paint { shader: grad(0.0, 0.0, s, s, Color::from_rgba8(40, 58, 120, 255), Color::from_rgba8(140, 70, 150, 255)), anti_alias: true, ..Paint::default() };
        p.fill_path(&rounded(s * 0.04, s * 0.04, s * 0.92, s * 0.92, s * 0.22), &paint, FillRule::Winding, Transform::identity(), None);
        let (w, h) = (s * 0.66, s * 0.24);
        let (x, y) = ((s - w) / 2.0, s * 0.38);
        for i in (1..=10).rev() {
            let g = i as f32 * s * 0.012;
            paint.shader = Shader::SolidColor(Color::from_rgba8(150, 190, 255, (30.0 * (1.0 - i as f32 / 11.0)) as u8));
            p.fill_path(&rounded(x - g, y - g, w + 2.0 * g, h + 2.0 * g, h / 2.0 + g), &paint, FillRule::Winding, Transform::identity(), None);
        }
        paint.shader = Shader::SolidColor(Color::from_rgba8(0, 0, 0, 255));
        p.fill_path(&rounded(x, y, w, h, h / 2.0), &paint, FillRule::Winding, Transform::identity(), None);
        paint.shader = grad(0.0, 0.0, s, 0.0, blue, pink);
        let bw = h * 0.12;
        for (k, lv) in [0.45f32, 0.8, 0.6, 0.95].iter().enumerate() {
            let bh = h * 0.55 * lv;
            let bx = x + w - h * 0.5 - (3 - k) as f32 * bw * 1.7;
            p.fill_path(&rounded(bx, y + h / 2.0 - bh / 2.0, bw, bh, bw / 2.0), &paint, FillRule::Winding, Transform::identity(), None);
        }
        paint.shader = grad(x, y, x + h, y + h, Color::from_rgba8(255, 94, 98, 255), Color::from_rgba8(255, 195, 113, 255));
        let a = h * 0.62;
        p.fill_path(&rounded(x + h * 0.22, y + (h - a) / 2.0, a, a, a * 0.28), &paint, FillRule::Winding, Transform::identity(), None);
    }
    p
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "res/island.ico".into());
    let sizes = [16u32, 20, 24, 32, 48, 64, 128, 256];
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|&s| draw(s).encode_png().unwrap()).collect();
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, png) in sizes.iter().zip(&pngs) {
        let b = if *s >= 256 { 0 } else { *s as u8 };
        ico.extend_from_slice(&[b, b, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for png in &pngs {
        ico.extend_from_slice(png);
    }
    std::fs::write(&out, ico).unwrap();
    draw(256).save_png("/tmp/icon-256.png").unwrap();
    draw(32).save_png("/tmp/icon-32.png").unwrap();
    println!("wrote {out}");
}
