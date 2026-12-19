//! Vector icons, designed on a 24 x 24 grid and drawn at any size.

use crate::geom::R;
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Speaker(f32),
    SpeakerMuted,
    Bolt,
    Bell,
    CapsLock(bool),
    Note,
    Clipboard,
    /// Filled when pinned.
    Pin(bool),
    Back,
    Check,
}

fn paint(rgba: [u8; 4], alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(rgba[0], rgba[1], rgba[2], (rgba[3] as f32 * alpha.clamp(0.0, 1.0)).round() as u8);
    p.anti_alias = true;
    p
}

fn poly(pb: &mut PathBuilder, pts: &[(f32, f32)]) {
    pb.move_to(pts[0].0, pts[0].1);
    for p in &pts[1..] {
        pb.line_to(p.0, p.1);
    }
    pb.close();
}

/// Rounded rectangle path (circular corners).
pub fn rounded(r: R, rad: f32) -> Option<Path> {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let k = 0.552_284_8 * rad;
    let (l, t, rr, b) = (r.x, r.y, r.right(), r.bottom());
    let mut pb = PathBuilder::new();
    pb.move_to(l + rad, t);
    pb.line_to(rr - rad, t);
    pb.cubic_to(rr - rad + k, t, rr, t + rad - k, rr, t + rad);
    pb.line_to(rr, b - rad);
    pb.cubic_to(rr, b - rad + k, rr - rad + k, b, rr - rad, b);
    pb.line_to(l + rad, b);
    pb.cubic_to(l + rad - k, b, l, b - rad + k, l, b - rad);
    pb.line_to(l, t + rad);
    pb.cubic_to(l, t + rad - k, l + rad - k, t, l + rad, t);
    pb.close();
    pb.finish()
}

fn arc(pb: &mut PathBuilder, cx: f32, cy: f32, rad: f32, a0: f32, a1: f32) {
    let steps = 6;
    for i in 0..=steps {
        let a = a0 + (a1 - a0) * i as f32 / steps as f32;
        let (x, y) = (cx + rad * a.cos(), cy + rad * a.sin());
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
}

fn speaker_body(pb: &mut PathBuilder) {
    pb.move_to(3.0, 9.2);
    pb.line_to(6.8, 9.2);
    pb.line_to(11.2, 5.0);
    pb.quad_to(12.4, 4.2, 12.4, 5.6);
    pb.line_to(12.4, 18.4);
    pb.quad_to(12.4, 19.8, 11.2, 19.0);
    pb.line_to(6.8, 14.8);
    pb.line_to(3.0, 14.8);
    pb.quad_to(2.0, 14.8, 2.0, 13.8);
    pb.line_to(2.0, 10.2);
    pb.quad_to(2.0, 9.2, 3.0, 9.2);
    pb.close();
}

/// Draws an icon into `r` (device pixels).
pub fn draw(pix: &mut Pixmap, icon: Icon, r: R, rgba: [u8; 4], alpha: f32, mask: Option<&Mask>) {
    let s = r.w.min(r.h) / 24.0;
    let tf = Transform::from_row(s, 0.0, 0.0, s, r.cx() - 12.0 * s, r.cy() - 12.0 * s);
    let p = paint(rgba, alpha);
    let mut fill = PathBuilder::new();
    let mut line = PathBuilder::new();
    let mut stroke_w = 1.9;
    match icon {
        Icon::Play => {
            fill.move_to(8.0, 5.2);
            fill.quad_to(8.0, 4.0, 9.1, 4.6);
            fill.line_to(19.4, 11.0);
            fill.quad_to(20.4, 12.0, 19.4, 13.0);
            fill.line_to(9.1, 19.4);
            fill.quad_to(8.0, 20.0, 8.0, 18.8);
            fill.close();
        }
        Icon::Pause => {
            if let Some(a) = rounded(R::new(6.0, 4.5, 4.2, 15.0), 1.2) {
                fill.push_path(&a);
            }
            if let Some(b) = rounded(R::new(13.8, 4.5, 4.2, 15.0), 1.2) {
                fill.push_path(&b);
            }
        }
        Icon::Next | Icon::Prev => {
            let m = |x: f32| if icon == Icon::Prev { 24.0 - x } else { x };
            poly(&mut fill, &[(m(2.5), 6.0), (m(12.0), 12.0), (m(2.5), 18.0)]);
            poly(&mut fill, &[(m(11.5), 6.0), (m(21.0), 12.0), (m(11.5), 18.0)]);
        }
        Icon::Speaker(level) => {
            speaker_body(&mut fill);
            let a = 0.85;
            if level > 0.0 {
                arc(&mut line, 12.4, 12.0, 3.6, -a, a);
            }
            if level > 0.34 {
                arc(&mut line, 12.4, 12.0, 6.9, -a, a);
            }
            if level > 0.67 {
                arc(&mut line, 12.4, 12.0, 10.2, -a, a);
            }
        }
        Icon::SpeakerMuted => {
            speaker_body(&mut fill);
            line.move_to(15.5, 9.0);
            line.line_to(21.5, 15.0);
            line.move_to(21.5, 9.0);
            line.line_to(15.5, 15.0);
        }
        Icon::Bolt => {
            poly(&mut fill, &[(13.8, 1.5), (4.5, 13.6), (11.0, 13.6), (9.8, 22.5), (19.5, 10.2), (12.8, 10.2)]);
        }
        Icon::Bell => {
            fill.move_to(12.0, 2.5);
            fill.cubic_to(8.0, 2.5, 5.8, 5.6, 5.8, 9.4);
            fill.line_to(5.8, 13.6);
            fill.line_to(3.6, 16.6);
            fill.quad_to(3.2, 17.6, 4.4, 17.6);
            fill.line_to(19.6, 17.6);
            fill.quad_to(20.8, 17.6, 20.4, 16.6);
            fill.line_to(18.2, 13.6);
            fill.line_to(18.2, 9.4);
            fill.cubic_to(18.2, 5.6, 16.0, 2.5, 12.0, 2.5);
            fill.close();
            fill.push_circle(12.0, 19.6, 2.4);
        }
        Icon::CapsLock(on) => {
            let pts = [(12.0, 2.8), (20.6, 11.6), (15.6, 11.6), (15.6, 15.6), (8.4, 15.6), (8.4, 11.6), (3.4, 11.6)];
            if on {
                poly(&mut fill, &pts);
            } else {
                poly(&mut line, &pts);
                stroke_w = 1.7;
            }
            if let Some(b) = rounded(R::new(8.4, 18.0, 7.2, 2.6), 0.8) {
                fill.push_path(&b);
            }
        }
        Icon::Note => {
            fill.push_circle(7.5, 17.5, 3.5);
            fill.push_circle(17.5, 15.5, 3.5);
            poly(&mut fill, &[(9.2, 17.5), (9.2, 6.0), (21.0, 3.0), (21.0, 15.5), (19.2, 15.5), (19.2, 7.2), (11.0, 9.2), (11.0, 17.5)]);
        }
        Icon::Clipboard => {
            if let Some(b) = rounded(R::new(5.0, 4.5, 14.0, 17.0), 2.6) {
                line.push_path(&b);
            }
            if let Some(t) = rounded(R::new(8.5, 2.5, 7.0, 4.2), 1.4) {
                fill.push_path(&t);
            }
            line.move_to(8.6, 11.5);
            line.line_to(15.4, 11.5);
            line.move_to(8.6, 15.5);
            line.line_to(13.2, 15.5);
            stroke_w = 1.7;
        }
        Icon::Pin(on) => {
            let target = if on { &mut fill } else { &mut line };
            poly(target, &[(8.0, 3.0), (16.0, 3.0), (14.6, 5.4), (15.4, 11.6), (18.2, 14.6), (5.8, 14.6), (8.6, 11.6), (9.4, 5.4)]);
            line.move_to(12.0, 14.8);
            line.line_to(12.0, 21.0);
            stroke_w = 1.6;
        }
        Icon::Back => {
            line.move_to(14.5, 5.5);
            line.line_to(8.0, 12.0);
            line.line_to(14.5, 18.5);
            stroke_w = 2.3;
        }
        Icon::Check => {
            line.move_to(5.0, 12.5);
            line.line_to(10.0, 17.0);
            line.line_to(19.0, 7.0);
            stroke_w = 2.4;
        }
    }
    if let Some(path) = fill.finish() {
        pix.fill_path(&path, &p, FillRule::Winding, tf, mask);
    }
    if let Some(path) = line.finish() {
        let st = Stroke { width: stroke_w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        pix.stroke_path(&path, &p, &st, tf, mask);
    }
}

/// Battery: outline, fill for the level, and a bolt when charging.
pub fn battery(pix: &mut Pixmap, r: R, percent: u8, charging: bool, fill_rgba: [u8; 4], alpha: f32, mask: Option<&Mask>) {
    let s = r.h / 12.0; // design: 26 x 12
    let tf = Transform::from_row(s, 0.0, 0.0, s, r.x, r.y);
    let outline = paint([255, 255, 255, 110], alpha);
    if let Some(o) = rounded(R::new(0.6, 0.6, 22.8, 10.8), 3.2) {
        let st = Stroke { width: 1.2, ..Stroke::default() };
        pix.stroke_path(&o, &outline, &st, tf, mask);
    }
    if let Some(t) = rounded(R::new(24.4, 4.0, 1.6, 4.0), 0.8) {
        pix.fill_path(&t, &outline, FillRule::Winding, tf, mask);
    }
    let lvl = (percent.min(100) as f32 / 100.0).max(0.06);
    if let Some(f) = rounded(R::new(2.2, 2.2, 19.6 * lvl, 7.6), 1.8) {
        pix.fill_path(&f, &paint(fill_rgba, alpha), FillRule::Winding, tf, mask);
    }
    if charging {
        let bolt_r = R::new(r.x + 6.0 * s, r.y - 1.0 * s, 13.0 * s, 14.0 * s);
        draw(pix, Icon::Bolt, bolt_r, [255, 255, 255, 255], alpha, mask);
    }
}
