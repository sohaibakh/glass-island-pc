//! Draws the island into a transparent image. The same code makes the
//! Windows window and the preview screenshots.

use crate::geom::{IRect, R};
use crate::icons::{self, rounded, Icon};
use crate::island::*;
use crate::text::{TextEngine, Weight};
use tiny_skia::{FillRule, FilterQuality, Mask, Paint, Pattern, Pixmap, PixmapPaint, SpreadMode, Stroke, Transform};

pub const WHITE: [u8; 4] = [255, 255, 255, 255];
pub const GRAY: [u8; 4] = [255, 255, 255, 150];
pub const DIM: [u8; 4] = [255, 255, 255, 92];
pub const GREEN: [u8; 4] = [52, 211, 98, 255];
pub const RED: [u8; 4] = [255, 84, 72, 255];

pub struct MusicLayout {
    pub art: R,
    pub text_x: f32,
    pub text_right: f32,
    pub app_base: f32,
    pub title_base: f32,
    pub artist_base: f32,
    pub bars: R,
    pub progress: Option<R>,
    pub time_base: f32,
    pub prev: (f32, f32),
    pub play: (f32, f32),
    pub next: (f32, f32),
}

pub fn music_layout(c: R, timeline: bool) -> MusicLayout {
    let art = R::new(c.x + 20.0, c.y + 20.0, 66.0, 66.0);
    let controls_y = if timeline { c.y + 136.0 } else { c.y + 108.0 };
    MusicLayout {
        art,
        text_x: art.right() + 16.0,
        text_right: c.right() - 62.0,
        app_base: c.y + 35.0,
        title_base: c.y + 57.0,
        artist_base: c.y + 77.0,
        bars: R::new(c.right() - 46.0, c.y + 25.0, 24.0, 18.0),
        progress: if timeline { Some(R::new(c.x + 66.0, c.y + 104.0, c.w - 132.0, 5.0)) } else { None },
        time_base: c.y + 110.5,
        prev: (c.cx() - 66.0, controls_y),
        play: (c.cx(), controls_y),
        next: (c.cx() + 66.0, controls_y),
    }
}

pub struct HomeLayout {
    pub time_x: f32,
    pub time_base: f32,
    pub date_base: f32,
    pub battery: R,
    pub volume: R,
}

pub fn home_layout(c: R) -> HomeLayout {
    HomeLayout {
        time_x: c.x + 26.0,
        time_base: c.y + 55.0,
        date_base: c.y + 82.0,
        battery: R::new(c.right() - 120.0, c.y + 22.0, 96.0, 26.0),
        volume: R::new(c.right() - 120.0, c.y + 60.0, 96.0, 26.0),
    }
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

struct Ctx<'a> {
    pix: &'a mut Pixmap,
    mask: Option<&'a Mask>,
    s: f32,
    text: &'a mut TextEngine,
    a: f32,
    tf: Transform,
}

impl<'a> Ctx<'a> {
    fn dev(&self, r: R) -> R {
        R::new(r.x * self.s, r.y * self.s, r.w * self.s, r.h * self.s)
    }

    /// Draws text; returns its width in logical pixels.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, t: &str, x: f32, base: f32, size: f32, w: Weight, rgba: [u8; 4], max: f32, align: Align) -> f32 {
        if t.is_empty() || max <= 0.0 {
            return 0.0;
        }
        let img = self.text.image(t, size * self.s, w, rgba, max * self.s);
        let width = img.width / self.s;
        let Some(p) = img.pix.as_ref() else { return width };
        let x0 = match align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        let px = (x0 * self.s).round() as i32 - img.left;
        let py = (base * self.s).round() as i32 - img.baseline;
        let quality = if self.tf.is_identity() { FilterQuality::Nearest } else { FilterQuality::Bilinear };
        let paint = PixmapPaint { opacity: self.a, quality, ..PixmapPaint::default() };
        self.pix.draw_pixmap(px, py, p.as_ref(), &paint, self.tf, self.mask);
        width
    }

    fn width(&self, t: &str, size: f32, w: Weight) -> f32 {
        self.text.measure(t, size, w)
    }

    fn fill(&mut self, r: R, rad: f32, rgba: [u8; 4]) {
        let d = self.dev(r);
        if let Some(p) = rounded(d, rad * self.s) {
            let mut paint = Paint::default();
            paint.set_color_rgba8(rgba[0], rgba[1], rgba[2], (rgba[3] as f32 * self.a).round() as u8);
            paint.anti_alias = true;
            self.pix.fill_path(&p, &paint, FillRule::Winding, self.tf, self.mask);
        }
    }

    fn icon(&mut self, i: Icon, r: R, rgba: [u8; 4]) {
        let d = self.dev(r);
        // Icons are drawn straight in device space; the content transform is
        // only a small scale during cross-fades, which icons can skip.
        icons::draw(self.pix, i, d, rgba, self.a, self.mask);
    }

    fn battery(&mut self, r: R, pct: u8, charging: bool, rgba: [u8; 4]) {
        let d = self.dev(r);
        icons::battery(self.pix, d, pct, charging, rgba, self.a, self.mask);
    }

    fn art(&mut self, art: Option<&Pixmap>, r: R, rad: f32) {
        let d = self.dev(r);
        match art {
            Some(img) => {
                let sx = d.w / img.width() as f32;
                let sy = d.h / img.height() as f32;
                let pt = Transform::from_row(sx, 0.0, 0.0, sy, d.x, d.y);
                let mut paint = Paint::default();
                paint.anti_alias = true;
                paint.shader = Pattern::new(img.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, self.a, pt);
                if let Some(p) = rounded(d, rad * self.s) {
                    self.pix.fill_path(&p, &paint, FillRule::Winding, self.tf, self.mask);
                }
            }
            None => {
                self.fill(r, rad, [255, 255, 255, 38]);
                let k = r.w * 0.5;
                self.icon(Icon::Note, R::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k), [255, 255, 255, 170]);
            }
        }
    }

    fn bars(&mut self, r: R, levels: &[f32; 4], rgba: [u8; 4]) {
        let gap = r.w * 0.12;
        let bw = (r.w - gap * 3.0) / 4.0;
        for (i, l) in levels.iter().enumerate() {
            let h = (r.h * l.clamp(0.08, 1.0)).max(bw);
            let x = r.x + i as f32 * (bw + gap);
            self.fill(R::new(x, r.cy() - h / 2.0, bw, h), bw / 2.0, rgba);
        }
    }

    fn track(&mut self, r: R, frac: f32, on: [u8; 4]) {
        self.fill(r, r.h / 2.0, [255, 255, 255, 52]);
        let f = frac.clamp(0.0, 1.0);
        if f > 0.0 {
            self.fill(R::new(r.x, r.y, (r.w * f).max(r.h), r.h), r.h / 2.0, on);
        }
    }
}

/// The album colour, mostly white: for the played part of the song.
fn soft_accent(island: &Island) -> [u8; 4] {
    match island.media.as_ref().and_then(|m| m.accent) {
        Some(c) => {
            let mix = |v: u8| (v as f32 * 0.4 + 255.0 * 0.6) as u8;
            [mix(c[0]), mix(c[1]), mix(c[2]), 255]
        }
        None => WHITE,
    }
}

fn accent(island: &Island) -> [u8; 4] {
    let c = island.media.as_ref().and_then(|m| m.accent).unwrap_or(DEFAULT_ACCENT);
    let mix = |v: u8| (v as f32 * 0.75 + 255.0 * 0.25) as u8;
    [mix(c[0]), mix(c[1]), mix(c[2]), 255]
}

fn app_colour(name: &str) -> [u8; 4] {
    let palette = [[255, 99, 88], [255, 159, 10], [48, 209, 88], [64, 156, 255], [191, 90, 242], [255, 55, 95], [100, 210, 255]];
    let h = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let c = palette[(h % palette.len() as u32) as usize];
    [c[0], c[1], c[2], 255]
}

/// Draws frames fast enough for smooth animation at high DPI:
/// - only the area around the pill (plus last frame's area) is cleared and
///   redrawn, and that area is reported in `dirty` so the window only
///   uploads those pixels;
/// - the glow is worked out in one pass from the distance to the pill,
///   instead of a dozen stacked shapes;
/// - while the pill's shape stays the same (music bars, progress), the pill
///   and glow are copied from the last frame instead of drawn again.
#[derive(Default)]
pub struct Renderer {
    key: Vec<u32>,
    base: Option<Pixmap>,
    mask: Option<Mask>,
    prev: Option<IRect>,
    full: bool,
    /// The part of the image that changed in the last `draw`, in device pixels.
    pub dirty: IRect,
}

impl Default for IRect {
    fn default() -> IRect {
        IRect::EMPTY
    }
}

/// A small label in the corner of the window (the frame-rate readout).
pub struct Hud<'a> {
    pub text: &'a str,
}

fn copy_rows(src: &Pixmap, dst: &mut Pixmap, r: IRect) {
    let w = dst.width() as usize * 4;
    let (l, rr) = (r.l as usize * 4, r.r as usize * 4);
    let (s, d) = (src.data(), dst.data_mut());
    for y in r.t as usize..r.b as usize {
        d[y * w + l..y * w + rr].copy_from_slice(&s[y * w + l..y * w + rr]);
    }
}

fn clear_rows(pix: &mut Pixmap, r: IRect) {
    let w = pix.width() as usize * 4;
    let (l, rr) = (r.l as usize * 4, r.r as usize * 4);
    let d = pix.data_mut();
    for y in r.t as usize..r.b as usize {
        d[y * w + l..y * w + rr].fill(0);
    }
}

fn clear_mask_rows(m: &mut Mask, r: IRect) {
    let w = m.width() as usize;
    let d = m.data_mut();
    for y in r.t as usize..r.b as usize {
        d[y * w + r.l as usize..y * w + r.r as usize].fill(0);
    }
}

/// How strong the glow is at a distance from the pill's edge, as a share
/// of the glow's reach (0 at the edge, 1 at the far end).
fn glow_lut() -> &'static [f32; 257] {
    static LUT: std::sync::OnceLock<[f32; 257]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0.0f32; 257];
        for (i, v) in t.iter_mut().enumerate() {
            let x = i as f32 / 256.0;
            *v = 1.0 - (-1.02 * (1.0 - x).powf(2.6) / 2.6).exp();
        }
        t
    })
}

/// Paints the glow around a rounded rectangle straight into the pixels,
/// one pass over the area it can reach. Square roots are only needed near
/// the corners; along the straight sides each row is one colour.
fn paint_glow(pix: &mut Pixmap, pill: R, rad: f32, reach: f32, rgb: [u8; 3], strength: f32, area: IRect) {
    const N: usize = 1024;
    let lut = glow_lut();
    let mut table = [0u32; N + 1];
    for (i, v) in table.iter_mut().enumerate() {
        let f = i as f32 / N as f32 * 256.0;
        let j = (f as usize).min(255);
        let g = lut[j] + (lut[j + 1] - lut[j]) * (f - j as f32);
        let a = (g * strength * 255.0).clamp(0.0, 255.0);
        if a >= 0.5 {
            let k = a / 255.0;
            *v = u32::from_le_bytes([(rgb[0] as f32 * k) as u8, (rgb[1] as f32 * k) as u8, (rgb[2] as f32 * k) as u8, a as u8]);
        }
    }
    let scale = N as f32 / reach;
    let (cx, cy) = (pill.cx(), pill.cy());
    let (hx, hy) = ((pill.w / 2.0 - rad).max(0.0), (pill.h / 2.0 - rad).max(0.0));
    let qxs: Vec<f32> = (area.l..area.r).map(|x| (x as f32 + 0.5 - cx).abs() - hx).collect();
    let w = pix.width() as usize;
    let base = pix.data_mut().as_mut_ptr();
    let index = |dist: f32| -> usize { ((dist - rad).max(0.0) * scale) as usize };
    for y in area.t..area.b {
        let qy = (y as f32 + 0.5 - cy).abs() - hy;
        let row = y as usize * w + area.l as usize;
        let put = |i: usize, v: u32| unsafe { base.add((row + i) * 4).cast::<u32>().write_unaligned(v) };
        if qy > 0.0 {
            // Above or below the pill.
            let mid = index(qy);
            let mid_v = if mid < N { table[mid] } else { 0 };
            for (i, &qx) in qxs.iter().enumerate() {
                let v = if qx > 0.0 {
                    let k = index((qx * qx + qy * qy).sqrt());
                    if k < N { table[k] } else { continue }
                } else {
                    mid_v
                };
                if v != 0 {
                    put(i, v);
                }
            }
        } else {
            // Beside the pill: only the parts outside its sides matter, the
            // middle is painted black on top.
            for (i, &qx) in qxs.iter().enumerate() {
                if qx <= -rad - 1.0 {
                    continue;
                }
                let k = index(qx.max(qy));
                if k < N && table[k] != 0 {
                    put(i, table[k]);
                }
            }
        }
    }
}

const HUD: R = R::new(8.0, 236.0, 172.0, 22.0);

impl Renderer {
    pub fn new() -> Renderer {
        Renderer { full: true, ..Renderer::default() }
    }

    /// Makes the next frame redraw and report the whole image.
    pub fn invalidate(&mut self) {
        self.full = true;
        self.key.clear();
    }

    /// Draws the whole island. `scale` is device pixels per logical pixel.
    pub fn draw(&mut self, island: &Island, pix: &mut Pixmap, scale: f32, text: &mut TextEngine) {
        self.draw_with(island, pix, scale, text, None)
    }

    pub fn draw_with(&mut self, island: &Island, pix: &mut Pixmap, scale: f32, text: &mut TextEngine, hud: Option<Hud>) {
        let (pw, ph) = (pix.width() as i32, pix.height() as i32);
        let whole = IRect { l: 0, t: 0, r: pw, b: ph };
        if self.mask.as_ref().map(|m| (m.width(), m.height())) != Some((pix.width(), pix.height())) {
            self.mask = Mask::new(pix.width(), pix.height());
            self.base = Pixmap::new(pix.width(), pix.height());
            self.full = true;
            self.key.clear();
        }
        if self.full {
            pix.fill(tiny_skia::Color::TRANSPARENT);
            if let Some(m) = self.mask.as_mut() {
                m.clear();
            }
        }
        let prev = if self.full { whole } else { self.prev.unwrap_or(IRect::EMPTY) };
        let s = scale;
        let hud_box = hud_box(island);
        let hud_rect = hud.as_ref().map(|_| IRect::around(R::new(hud_box.x * s, hud_box.y * s, hud_box.w * s, hud_box.h * s)).clamp(pw, ph));

        let presence = island.presence.value.clamp(0.0, 1.0);
        let pill = island.pill_rect();
        let rad = island.r.value.min(pill.h / 2.0).max(4.0) * (0.55 + 0.45 * presence);
        let glow = island.glow.value.clamp(0.0, 1.0) * presence;
        let reach = 16.0 * s;
        let dpill = R::new(pill.x * s, pill.y * s, pill.w * s, pill.h * s);
        let visible = presence > 0.003;
        let now = if visible {
            let grow = if glow > 0.01 { reach + 2.0 } else { 2.0 };
            IRect::around(dpill.inflate(grow)).clamp(pw, ph)
        } else {
            IRect::EMPTY
        };
        let now_all = hud_rect.map(|h| now.union(h)).unwrap_or(now);
        let area = prev.union(now_all);
        self.dirty = area;
        self.prev = Some(now_all);
        self.full = false;
        if area.is_empty() {
            return;
        }
        // The HUD's spot is cleared and redrawn every frame.
        if let Some(h) = hud_rect {
            clear_rows(pix, h);
        }
        if !visible {
            clear_rows(pix, prev);
            self.key.clear();
        } else {
            let key: Vec<u32> = [pill.x, pill.w, pill.h, pill.y, rad, glow, presence, scale, island.glow_rgb[0], island.glow_rgb[1], island.glow_rgb[2], island.h.value]
                .iter()
                .map(|v| v.to_bits())
                .collect();
            let (Some(base), Some(mask)) = (self.base.as_mut(), self.mask.as_mut()) else { return };
            if key == self.key {
                // Same pill as last frame: restore it from the copy.
                clear_rows(pix, prev);
                copy_rows(base, pix, now);
            } else {
                clear_rows(pix, prev.union(now));
                if glow > 0.01 {
                    let [r, g, b] = island.glow_rgb;
                    paint_glow(pix, dpill, rad * s, reach, [r as u8, g as u8, b as u8], glow * 0.95, now);
                }
                if !draw_pill(island, pix, s, dpill, rad, presence) {
                    return;
                }
                clear_mask_rows(mask, prev.union(now));
                if let Some(p) = rounded(dpill, rad * s) {
                    mask.fill_path(&p, FillRule::Winding, true, Transform::identity());
                }
                draw_sheen(island, pix, mask, s, dpill, rad, presence);
                copy_rows(pix, base, now);
                self.key = key;
            }
            let mask = self.mask.as_ref();
            for layer in &island.layers {
                let a = layer.alpha.value.clamp(0.0, 1.0);
                if a * a * presence < 0.03 {
                    continue;
                }
                let k = 0.94 + 0.06 * a;
                let (ox, oy) = (WIN_W / 2.0 * s, island.anchor_edge() * s);
                let tf = if k > 0.999 {
                    Transform::identity()
                } else {
                    Transform::from_row(k, 0.0, 0.0, k, ox - ox * k, oy - oy * k)
                };
                let mut ctx = Ctx { pix, mask, s, text, a: a * a * presence, tf };
                draw_view(island, layer.view, &mut ctx);
            }
        }
        if let Some(h) = hud {
            let mut ctx = Ctx { pix, mask: None, s, text, a: 1.0, tf: Transform::identity() };
            ctx.fill(hud_box, 7.0, [0, 0, 0, 200]);
            ctx.text(h.text, hud_box.x + 8.0, hud_box.y + 15.5, 11.5, Weight::Semibold, [120, 255, 160, 255], HUD.w - 16.0, Align::Left);
        }
    }
}

/// Light on glass: a faint glow across the top of the open island and a
/// brighter line along its top edge. Plain bands inside the pill's mask, so
/// it costs almost nothing per frame.
fn draw_sheen(island: &Island, pix: &mut Pixmap, mask: &Mask, s: f32, dpill: R, rad: f32, presence: f32) {
    let open = ((island.h.value - 40.0) / 80.0).clamp(0.0, 1.0);
    if open < 0.02 || dpill.w < 4.0 {
        return;
    }
    let mut paint = Paint::default();
    let bands = 8;
    let depth = dpill.h * 0.5;
    for k in 0..bands {
        let t = k as f32 / bands as f32;
        let a = 20.0 * (1.0 - t) * (1.0 - t) * open * presence;
        if a < 0.5 {
            continue;
        }
        paint.set_color_rgba8(255, 255, 255, a.round() as u8);
        let y0 = (dpill.y + depth * t).round();
        let y1 = (dpill.y + depth * (t + 1.0 / bands as f32)).round();
        if let Some(r) = tiny_skia::Rect::from_ltrb(dpill.x, y0, dpill.right(), y1) {
            pix.fill_rect(r, &paint, Transform::identity(), Some(mask));
        }
    }
    // The top edge catches the light most, away from the corners.
    let inset = rad * s * 0.9;
    paint.set_color_rgba8(255, 255, 255, (34.0 * open * presence) as u8);
    if let Some(r) = tiny_skia::Rect::from_ltrb(dpill.x + inset, dpill.y, dpill.right() - inset, dpill.y + s.max(1.0)) {
        pix.fill_rect(r, &paint, Transform::identity(), Some(mask));
    }
}

/// The frame-rate box sits on the side away from the island.
fn hud_box(island: &Island) -> R {
    if island.dock_bottom {
        R::new(HUD.x, 4.0, HUD.w, HUD.h)
    } else {
        HUD
    }
}

/// The black pill and its thin rim. Returns false when there's no pill to draw.
fn draw_pill(island: &Island, pix: &mut Pixmap, s: f32, dpill: R, rad: f32, presence: f32) -> bool {
    let Some(pill_path) = rounded(dpill, rad * s) else { return false };
    let mut paint = Paint::default();
    paint.set_color_rgba8(0, 0, 0, (255.0 * presence) as u8);
    paint.anti_alias = true;
    pix.fill_path(&pill_path, &paint, FillRule::Winding, Transform::identity(), None);
    let expandedness = ((island.h.value - 40.0) / 80.0).clamp(0.0, 1.0);
    // The rim: a thin light edge all round.
    let rim = 18.0 + 22.0 * expandedness;
    paint.set_color_rgba8(255, 255, 255, (rim * presence) as u8);
    let st = Stroke { width: 1.0, ..Stroke::default() };
    if let Some(inner) = rounded(dpill.inflate(-0.5), rad * s - 0.5) {
        pix.stroke_path(&inner, &paint, &st, Transform::identity(), None);
    }
    true
}

fn draw_view(island: &Island, v: View, c: &mut Ctx) {
    let r = island.main_rect(v);
    if v == island.view() {
        if let Some((h, rad, k)) = island.highlight() {
            c.fill(h, rad, [255, 255, 255, (255.0 * k) as u8]);
        }
    }
    match v {
        View::Idle => draw_idle(island, r, c),
        View::Music => draw_music_compact(island, r, c),
        View::Peek(k) => draw_peek(island, k, r, c),
        View::ExpandedMusic => draw_music_expanded(island, r, c),
        View::ExpandedHome => draw_home(island, r, c),
        View::ExpandedClips => draw_clips(island, c),
    }
    if island.has_strip(v) {
        draw_strip(island, v, c);
    }
}

fn draw_idle(island: &Island, r: R, c: &mut Ctx) {
    if !island.settings.show_clock || island.clock.time.is_empty() {
        return;
    }
    let t = island.idle_text();
    let suffix = &island.clock.suffix;
    let tw = c.width(&t, 13.5, Weight::Semibold);
    let sw = if suffix.is_empty() { 0.0 } else { 4.0 + c.width(suffix, 10.5, Weight::Semibold) };
    let x = r.cx() - (tw + sw) / 2.0;
    let base = r.y + 19.8;
    c.text(&t, x, base, 13.5, Weight::Semibold, WHITE, 400.0, Align::Left);
    if !suffix.is_empty() {
        c.text(suffix, x + tw + 4.0, base, 10.5, Weight::Semibold, GRAY, 60.0, Align::Left);
    }
}

fn draw_music_compact(island: &Island, r: R, c: &mut Ctx) {
    let Some(m) = &island.media else { return };
    c.art(m.art.as_deref(), R::new(r.x + 6.0, r.y + 5.0, 24.0, 24.0), 7.0);
    let col = if m.playing { WHITE } else { GRAY };
    let title = if m.artist.is_empty() { m.title.clone() } else { format!("{}  ·  {}", m.title, m.artist) };
    c.text(&title, r.x + 39.0, r.y + 21.5, 13.0, Weight::Semibold, col, r.w - 39.0 - 48.0, Align::Left);
    let bars = island.bars;
    c.bars(R::new(r.right() - 36.0, r.y + 9.0, 22.0, 16.0), &bars, accent(island));
}

fn peek_data(island: &Island) -> Option<&PeekData> {
    island.peek.as_ref().map(|p| &p.data)
}

fn draw_peek(island: &Island, kind: PeekKind, r: R, c: &mut Ctx) {
    let icon_r = R::new(r.x + 12.0, r.y + 7.0, 20.0, 20.0);
    let base = r.y + 21.8;
    match kind {
        PeekKind::Volume => {
            let (level, muted) = match peek_data(island) {
                Some(PeekData::Volume { level, muted }) => (*level, *muted),
                _ => island.volume.unwrap_or((0.0, false)),
            };
            let icon = if muted || level <= 0.001 { Icon::SpeakerMuted } else { Icon::Speaker(level) };
            c.icon(icon, icon_r, if muted { GRAY } else { WHITE });
            let bar = R::new(r.x + 46.0, r.y + 14.5, r.w - 46.0 - 66.0, 5.0);
            c.track(bar, level, if muted { DIM } else { WHITE });
            let label = if muted { "Muted".to_string() } else { format!("{}", (level * 100.0).round() as u32) };
            c.text(&label, r.right() - 18.0, base, 13.0, Weight::Semibold, if muted { GRAY } else { WHITE }, 60.0, Align::Right);
        }
        PeekKind::Caps => {
            let on = matches!(peek_data(island), Some(PeekData::Caps(true)));
            c.icon(Icon::CapsLock(on), icon_r, WHITE);
            c.text("Caps Lock", r.x + 42.0, base, 13.0, Weight::Semibold, WHITE, 140.0, Align::Left);
            let (t, col) = if on { ("On", GREEN) } else { ("Off", GRAY) };
            c.text(t, r.right() - 18.0, base, 13.0, Weight::Semibold, col, 60.0, Align::Right);
        }
        PeekKind::Power | PeekKind::LowBattery => {
            let (pct, plugged, low) = match peek_data(island) {
                Some(PeekData::Power { percent, plugged_in }) => (*percent, *plugged_in, false),
                Some(PeekData::LowBattery(p)) => (*p, false, true),
                _ => (island.battery.map(|b| b.percent).unwrap_or(0), false, false),
            };
            let (label, col) = if low {
                ("Low battery", RED)
            } else if plugged {
                ("Charging", GREEN)
            } else {
                ("On battery", WHITE)
            };
            if plugged {
                c.icon(Icon::Bolt, icon_r, GREEN);
            }
            let tx = if plugged { r.x + 40.0 } else { r.x + 18.0 };
            c.text(label, tx, base, 13.0, Weight::Semibold, col, 150.0, Align::Left);
            let pct_t = format!("{pct}%");
            let pw = c.text(&pct_t, r.right() - 18.0, base, 13.0, Weight::Semibold, if low { RED } else { WHITE }, 60.0, Align::Right);
            let fill = if low || pct <= 10 { RED } else if plugged { GREEN } else { WHITE };
            c.battery(R::new(r.right() - 18.0 - pw - 34.0, r.y + 11.0, 26.0, 12.0), pct, false, fill);
        }
        PeekKind::Track => {
            let Some(m) = &island.media else { return };
            c.art(m.art.as_deref(), R::new(r.x + 9.0, r.y + 9.0, 40.0, 40.0), 11.0);
            let maxw = r.w - 60.0 - 52.0;
            c.text(&m.title, r.x + 61.0, r.y + 26.0, 14.0, Weight::Semibold, WHITE, maxw, Align::Left);
            let sub = if m.artist.is_empty() { m.app.clone() } else { m.artist.clone() };
            c.text(&sub, r.x + 61.0, r.y + 44.0, 12.5, Weight::Regular, GRAY, maxw, Align::Left);
            let bars = island.bars;
            c.bars(R::new(r.right() - 42.0, r.y + 20.0, 24.0, 18.0), &bars, accent(island));
        }
        PeekKind::Notification => {
            let Some(PeekData::Notification { app, title, body }) = peek_data(island) else { return };
            let circle = R::new(r.x + 13.0, r.y + 13.0, 40.0, 40.0);
            let initial: String = app.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
            if initial.is_empty() {
                c.fill(circle, 20.0, [255, 255, 255, 40]);
                c.icon(Icon::Bell, circle.inflate(-9.0), WHITE);
            } else {
                c.fill(circle, 20.0, app_colour(app));
                c.text(&initial, circle.cx(), circle.y + 27.0, 18.0, Weight::Semibold, WHITE, 40.0, Align::Center);
            }
            let x = r.x + 65.0;
            let maxw = r.right() - 22.0 - x;
            c.text(app, x, r.y + 22.0, 11.5, Weight::Semibold, GRAY, maxw - 40.0, Align::Left);
            c.text("now", r.right() - 22.0, r.y + 22.0, 11.0, Weight::Regular, DIM, 40.0, Align::Right);
            c.text(title, x, r.y + 40.0, 14.0, Weight::Semibold, WHITE, maxw, Align::Left);
            c.text(body, x, r.y + 56.5, 12.5, Weight::Regular, GRAY, maxw, Align::Left);
        }
        PeekKind::Message => {
            let Some(PeekData::Message { title, detail }) = peek_data(island) else { return };
            c.text(title, r.cx(), r.y + 22.0, 13.5, Weight::Semibold, WHITE, r.w - 36.0, Align::Center);
            c.text(detail, r.cx(), r.y + 39.0, 12.0, Weight::Regular, GRAY, r.w - 36.0, Align::Center);
        }
    }
}

fn draw_music_expanded(island: &Island, r: R, c: &mut Ctx) {
    let Some(m) = &island.media else { return };
    let l = music_layout(r, island.has_timeline());
    c.art(m.art.as_deref(), l.art, 14.0);
    let maxw = l.text_right - l.text_x;
    if !m.app.is_empty() {
        c.text(&m.app, l.text_x, l.app_base, 11.5, Weight::Semibold, DIM, maxw, Align::Left);
    }
    c.text(&m.title, l.text_x, l.title_base, 16.0, Weight::Semibold, WHITE, maxw, Align::Left);
    c.text(&m.artist, l.text_x, l.artist_base, 13.5, Weight::Regular, GRAY, maxw, Align::Left);
    let bars = island.bars;
    c.bars(l.bars, &bars, accent(island));
    if let Some(bar) = l.progress {
        let pos = m.position_now(island.now);
        c.track(bar, pos / m.duration.max(1.0), soft_accent(island));
        c.text(&fmt_time(pos), bar.x - 12.0, l.time_base, 11.5, Weight::Semibold, GRAY, 60.0, Align::Right);
        let left = format!("-{}", fmt_time(m.duration - pos));
        c.text(&left, bar.right() + 12.0, l.time_base, 11.5, Weight::Semibold, GRAY, 60.0, Align::Left);
    }
    let btn = |c: &mut Ctx, i: Icon, at: (f32, f32), size: f32, on: bool| {
        c.icon(i, R::new(at.0 - size / 2.0, at.1 - size / 2.0, size, size), if on { WHITE } else { DIM });
    };
    btn(c, Icon::Prev, l.prev, 26.0, m.can_prev);
    btn(c, if m.playing { Icon::Pause } else { Icon::Play }, l.play, 34.0, true);
    btn(c, Icon::Next, l.next, 26.0, m.can_next);
}

fn draw_home(island: &Island, r: R, c: &mut Ctx) {
    let l = home_layout(r);
    let mut x = l.time_x;
    if !island.clock.time.is_empty() {
        x += c.text(&island.clock.time, x, l.time_base, 36.0, Weight::Semibold, WHITE, 200.0, Align::Left);
        if !island.clock.suffix.is_empty() {
            c.text(&island.clock.suffix, x + 6.0, l.time_base, 15.0, Weight::Semibold, GRAY, 60.0, Align::Left);
        }
    }
    let date = if island.clock.long_date.is_empty() { &island.clock.date } else { &island.clock.long_date };
    c.text(date, l.time_x, l.date_base, 13.5, Weight::Regular, GRAY, 190.0, Align::Left);

    let right = l.battery.right();
    if let (Some(b), true) = (island.battery, island.settings.show_battery) {
        let base = l.battery.y + 18.0;
        let pw = c.text(&format!("{}%", b.percent), right, base, 14.0, Weight::Semibold, WHITE, 60.0, Align::Right);
        let low = !b.plugged_in && b.percent <= island.settings.low_battery_percent;
        let fill = if low { RED } else if b.plugged_in { GREEN } else { WHITE };
        c.battery(R::new(right - pw - 36.0, l.battery.y + 7.0, 26.0, 12.0), b.percent, b.plugged_in, fill);
    }
    if let Some((level, muted)) = island.volume {
        let base = l.volume.y + 18.0;
        let label = if muted { "Muted".to_string() } else { format!("{}%", (level * 100.0).round() as u32) };
        let pw = c.text(&label, right, base, 14.0, Weight::Semibold, if muted { GRAY } else { WHITE }, 60.0, Align::Right);
        let icon = if muted || level <= 0.001 { Icon::SpeakerMuted } else { Icon::Speaker(level) };
        c.icon(icon, R::new(right - pw - 30.0, l.volume.y + 3.0, 20.0, 20.0), if muted { GRAY } else { WHITE });
    }
}

fn draw_strip(island: &Island, v: View, c: &mut Ctx) {
    let st = island.strip_rect(v);
    c.fill(R::new(st.x + 18.0, st.y, st.w - 36.0, 1.0), 0.5, [255, 255, 255, 26]);
    let (icon, all) = island.strip_buttons(v);
    c.icon(Icon::Clipboard, R::new(icon.cx() - 10.0, icon.cy() - 10.0, 20.0, 20.0), GRAY);
    if island.clips.is_empty() {
        c.text("Copied text shows up here", st.x + 52.0, st.y + 24.5, 12.5, Weight::Regular, DIM, st.w - 70.0, Align::Left);
        return;
    }
    for chip in &island.chips {
        let flash = island.flashing(chip.clip);
        c.fill(chip.rect, 13.0, if flash { [52, 211, 98, 60] } else { [255, 255, 255, 30] });
        let mut x = chip.rect.x + 12.0;
        if island.clips.get(chip.clip).is_some_and(|k| k.pinned) {
            c.fill(R::new(x - 3.0, chip.rect.cy() - 2.5, 5.0, 5.0), 2.5, [255, 214, 10, 255]);
            x += 10.0;
        }
        c.text(&chip.label, x, chip.rect.y + 17.5, 12.5, Weight::Regular, if flash { GREEN } else { WHITE }, chip.rect.w, Align::Left);
    }
    c.text(&format!("All {}", island.clips.len()), all.right(), all.y + 19.5, 12.5, Weight::Semibold, GRAY, all.w, Align::Right);
}

fn draw_clips(island: &Island, c: &mut Ctx) {
    let l = island.clip_page_layout();
    c.icon(Icon::Back, R::new(l.back.cx() - 10.0, l.back.cy() - 10.0, 20.0, 20.0), WHITE);
    c.text("Clipboard", l.title.0, l.title.1, 15.0, Weight::Semibold, WHITE, 200.0, Align::Left);
    if island.clips.iter().any(|k| !k.pinned) {
        c.text("Clear", l.clear.right() - 6.0, l.clear.y + 20.0, 13.0, Weight::Semibold, GRAY, l.clear.w, Align::Right);
    }
    if island.clips.is_empty() {
        let y = l.back.bottom() + 4.0 + CLIP_ROW * 0.5 + 5.0;
        c.text("Copy some text and it shows up here", l.title.0, y, 13.0, Weight::Regular, DIM, 320.0, Align::Left);
        return;
    }
    for (row, pin, i) in &l.rows {
        let Some(clip) = island.clips.get(*i) else { continue };
        let base = row.y + 19.5;
        if island.flashing(*i) {
            c.icon(Icon::Check, R::new(row.x + 10.0, row.cy() - 8.0, 16.0, 16.0), GREEN);
            c.text("Copied", row.x + 34.0, base, 13.0, Weight::Semibold, GREEN, row.w - 40.0, Align::Left);
        } else {
            c.text(&clip.display, row.x + 10.0, base, 13.0, Weight::Regular, WHITE, row.w - 16.0, Align::Left);
        }
        c.icon(Icon::Pin(clip.pinned), R::new(pin.cx() - 8.0, pin.cy() - 8.0, 16.0, 16.0), if clip.pinned { [255, 214, 10, 255] } else { DIM });
    }
    // Hints that the list scrolls.
    if l.more_below {
        if let Some((row, _, _)) = l.rows.last() {
            c.fill(R::new(row.x + row.w / 2.0 + 10.0, row.bottom() + 1.0, 24.0, 3.0), 1.5, [255, 255, 255, 60]);
        }
    }
    if l.more_above {
        if let Some((row, _, _)) = l.rows.first() {
            c.fill(R::new(row.x + row.w / 2.0 + 10.0, row.y - 3.0, 24.0, 3.0), 1.5, [255, 255, 255, 60]);
        }
    }
}
