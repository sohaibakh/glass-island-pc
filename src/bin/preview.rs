//! Draws every island state to PNG files with the app's own drawing code,
//! using made-up music, battery and volume. Usage: preview <out-dir>

use glass_island_pc::render;
use glass_island_pc::settings::Settings;
use glass_island_pc::text::{FontSet, TextEngine};
use glass_island_pc::*;
use std::sync::Arc;
use tiny_skia::{Color, Paint, Pixmap, Rect, Shader, Transform};

const SCALE: f32 = 1.5;

fn fonts() -> FontSet {
    let rd = |p: &str| std::fs::read(p).ok().map(|d| (d, 0u32));
    let reg = ["/usr/share/fonts/opentype/inter/Inter-Regular.otf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"];
    let semi = ["/usr/share/fonts/opentype/inter/Inter-SemiBold.otf"];
    FontSet::new(reg.iter().filter_map(|p| rd(p)).collect(), semi.iter().filter_map(|p| rd(p)).collect())
}

/// Made-up album art: a colourful gradient with circles.
fn art(c1: [u8; 3], c2: [u8; 3]) -> Arc<Pixmap> {
    let mut p = Pixmap::new(96, 96).unwrap();
    let grad = tiny_skia::LinearGradient::new(
        tiny_skia::Point::from_xy(0.0, 0.0),
        tiny_skia::Point::from_xy(96.0, 96.0),
        vec![
            tiny_skia::GradientStop::new(0.0, Color::from_rgba8(c1[0], c1[1], c1[2], 255)),
            tiny_skia::GradientStop::new(1.0, Color::from_rgba8(c2[0], c2[1], c2[2], 255)),
        ],
        tiny_skia::SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    let mut paint = Paint { shader: grad, ..Paint::default() };
    p.fill_rect(Rect::from_xywh(0.0, 0.0, 96.0, 96.0).unwrap(), &paint, Transform::identity(), None);
    paint.shader = Shader::SolidColor(Color::from_rgba8(255, 255, 255, 70));
    paint.anti_alias = true;
    for (x, y, r) in [(30.0, 62.0, 22.0), (66.0, 34.0, 14.0), (72.0, 72.0, 8.0)] {
        let path = tiny_skia::PathBuilder::from_circle(x, y, r).unwrap();
        p.fill_path(&path, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
    }
    Arc::new(p)
}

fn song(title: &str, artist: &str, playing: bool, art_img: Option<Arc<Pixmap>>) -> MediaInfo {
    let accent = art_img.as_ref().and_then(|a| accent_from_rgba(a.data()));
    MediaInfo {
        title: title.into(),
        artist: artist.into(),
        app: "Spotify".into(),
        playing,
        position: 83.0,
        duration: 214.0,
        position_at: 0.0,
        art: art_img,
        accent,
        can_prev: true,
        can_next: true,
    }
}

/// Dark desktop-like background so the black pill and glow read as on a screen.
fn backdrop(w: u32, h: u32) -> Pixmap {
    let mut p = Pixmap::new(w, h).unwrap();
    let grad = tiny_skia::LinearGradient::new(
        tiny_skia::Point::from_xy(0.0, 0.0),
        tiny_skia::Point::from_xy(w as f32, h as f32),
        vec![
            tiny_skia::GradientStop::new(0.0, Color::from_rgba8(38, 52, 96, 255)),
            tiny_skia::GradientStop::new(0.55, Color::from_rgba8(70, 62, 120, 255)),
            tiny_skia::GradientStop::new(1.0, Color::from_rgba8(150, 92, 120, 255)),
        ],
        tiny_skia::SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    let paint = Paint { shader: grad, ..Paint::default() };
    p.fill_rect(Rect::from_xywh(0.0, 0.0, w as f32, h as f32).unwrap(), &paint, Transform::identity(), None);
    p
}

/// The desktop with a Windows 11 style taskbar along the bottom.
fn snap_taskbar(island: &Island, text: &mut TextEngine, name: &'static str) -> Shot {
    let (w, h) = ((WIN_W * SCALE) as u32, (WIN_H * SCALE) as u32);
    let mut layer = Pixmap::new(w, h).unwrap();
    render::Renderer::new().draw(island, &mut layer, SCALE, text);
    let mut out = backdrop(w, h);
    let tb = 48.0 * SCALE;
    let mut paint = Paint::default();
    paint.set_color_rgba8(28, 30, 40, 240);
    out.fill_rect(Rect::from_xywh(0.0, h as f32 - tb, w as f32, tb).unwrap(), &paint, Transform::identity(), None);
    paint.set_color_rgba8(255, 255, 255, 30);
    out.fill_rect(Rect::from_xywh(0.0, h as f32 - tb, w as f32, 1.0).unwrap(), &paint, Transform::identity(), None);
    // A few app icons to the right, as on a real taskbar.
    for k in 0..4 {
        paint.set_color_rgba8([90, 160, 230, 120][k % 4], [160, 120, 200, 200][k % 4], 220, 255);
        let x = w as f32 - (40.0 + 44.0 * k as f32) * SCALE;
        let r = Rect::from_xywh(x, h as f32 - tb + 12.0 * SCALE, 24.0 * SCALE, 24.0 * SCALE).unwrap();
        out.fill_rect(r, &paint, Transform::identity(), None);
    }
    out.draw_pixmap(0, 0, layer.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    Shot { name, img: out }
}

struct Shot {
    name: &'static str,
    img: Pixmap,
}

fn snap(island: &Island, text: &mut TextEngine, name: &'static str) -> Shot {
    let (w, h) = ((WIN_W * SCALE) as u32, (WIN_H * SCALE) as u32);
    let mut layer = Pixmap::new(w, h).unwrap();
    render::Renderer::new().draw(island, &mut layer, SCALE, text);
    let mut out = backdrop(w, h);
    out.draw_pixmap(0, 0, layer.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    Shot { name, img: out }
}

fn base(text: &TextEngine) -> Island {
    let mut i = Island::new(Settings::default(), 0.0);
    i.set_clock(Clock {
        time: "4:52".into(),
        suffix: "PM".into(),
        date: "Sun 13 Dec".into(),
        long_date: "Sunday, 13 December".into(),
    });
    i.set_volume(0.45, false, false);
    i.set_battery(Some(BatteryInfo { percent: 64, plugged_in: false, saver: false }), false);
    i.set_caps(false, false);
    i.settle(text);
    i
}

fn run(i: &mut Island, text: &TextEngine, secs: f64) {
    let end = i.now + secs;
    while i.now < end {
        let n = i.now + 1.0 / 60.0;
        i.update(n, text);
    }
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "screenshots".into());
    std::fs::create_dir_all(&out).unwrap();
    let mut text = TextEngine::new(fonts());
    let t = &mut text;
    if std::env::var("MEM").is_ok() {
        // Roughly what the app holds: one island, one renderer, one image at 200% scaling.
        let mut b = base(t);
        b.set_media(Some(song("Blinding Lights", "The Weeknd", true, Some(art([255, 94, 98], [255, 195, 113])))));
        for n in 0..25 {
            b.add_clip(&format!("copied text number {n} with a few words in it"));
        }
        let mut layer = Pixmap::new((WIN_W * 2.0) as u32, (WIN_H * 2.0) as u32).unwrap();
        let mut rd = render::Renderer::new();
        for k in 0..600 {
            if k % 60 == 0 {
                b.set_expanded((k / 60) % 2 == 0);
            }
            if k % 120 == 30 {
                b.open_clips(true);
            }
            let now = b.now + 1.0 / 60.0;
            b.update(now, t);
            rd.draw(&b, &mut layer, 2.0, t);
        }
        return;
    }
    let mut shots = Vec::new();
    let blue_art = art([255, 94, 98], [255, 195, 113]);

    let mut i = base(t);
    shots.push(snap(&i, t, "01-idle-clock"));

    let mut i2 = base(t);
    i2.settings.show_date = true;
    i2.settings.clock_24h = Some(true);
    i2.set_clock(Clock { time: "16:52".into(), suffix: "".into(), date: "Sun 13 Dec".into(), long_date: "Sunday, 13 December".into() });
    i2.settle(t);
    shots.push(snap(&i2, t, "02-idle-date-24h"));

    i.set_media(Some(song("Blinding Lights", "The Weeknd", true, Some(blue_art.clone()))));
    run(&mut i, t, 0.6);
    shots.push(snap(&i, t, "03-new-song"));
    run(&mut i, t, 3.5);
    shots.push(snap(&i, t, "04-music-playing"));

    i.set_volume(0.68, false, true);
    run(&mut i, t, 0.6);
    shots.push(snap(&i, t, "05-volume"));
    i.set_volume(0.68, true, true);
    run(&mut i, t, 0.6);
    shots.push(snap(&i, t, "06-muted"));
    run(&mut i, t, 2.0);

    i.set_expanded(true);
    i.settle(t);
    run(&mut i, t, 0.3);
    shots.push(snap(&i, t, "07-expanded-music"));
    {
        let (w, h) = ((WIN_W * SCALE) as u32, (WIN_H * SCALE) as u32);
        let mut layer = Pixmap::new(w, h).unwrap();
        render::Renderer::new().draw_with(&i, &mut layer, SCALE, t, Some(render::Hud { text: "60 fps · slowest 2.4 ms" }));
        let mut out = backdrop(w, h);
        out.draw_pixmap(0, 0, layer.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        shots.push(Shot { name: "17-frame-rate", img: out });
    }

    let mut h = base(t);
    h.set_battery(Some(BatteryInfo { percent: 64, plugged_in: true, saver: false }), false);
    h.set_expanded(true);
    h.settle(t);
    shots.push(snap(&h, t, "08-expanded-home"));

    // Clipboard list.
    let clips = [
        "Muhammad Sohaib Akhtar",
        "https://github.com/rust-lang/rust",
        "Meet at the SEECS lab, room 3, at 3 pm",
        "cargo build --release --target x86_64-pc-windows-gnu",
        "Thanks, I'll send the report tonight",
        "0300 1234567",
        "fn main() { println!(\"hi\"); }",
    ];
    let mut k = base(t);
    k.set_media(Some(song("Blinding Lights", "The Weeknd", true, Some(blue_art.clone()))));
    run(&mut k, t, 4.0);
    for c in clips {
        k.add_clip(c);
    }
    k.toggle_pin(k.clips.iter().position(|c| c.text.starts_with("0300")).unwrap());
    k.set_expanded(true);
    k.settle(t);
    shots.push(snap(&k, t, "18-clipboard-strip-music"));
    k.set_media(None);
    k.settle(t);
    shots.push(snap(&k, t, "19-clipboard-strip-home"));
    k.open_clips(true);
    k.settle(t);
    shots.push(snap(&k, t, "20-clipboard-list"));
    let second = k.clip_page_layout().rows[2].2;
    k.clip_copied(second);
    run(&mut k, t, 0.1);
    shots.push(snap(&k, t, "21-clipboard-copied"));
    let mut e = base(t);
    e.set_expanded(true);
    e.open_clips(true);
    e.settle(t);
    shots.push(snap(&e, t, "22-clipboard-empty"));

    // Mouse over a button lights it up.
    let mut hv = base(t);
    hv.set_media(Some(song("Blinding Lights", "The Weeknd", true, Some(blue_art.clone()))));
    run(&mut hv, t, 4.0);
    hv.add_clip("Meet at the SEECS lab, room 3, at 3 pm");
    hv.set_expanded(true);
    hv.settle(t);
    let l = render::music_layout(hv.main_rect(View::ExpandedMusic), true);
    hv.set_hover(Some(l.play), false);
    shots.push(snap(&hv, t, "23-hover-play"));
    hv.open_clips(true);
    hv.settle(t);
    let row = hv.clip_page_layout().rows[0].0;
    hv.set_hover(Some((row.cx(), row.cy())), false);
    shots.push(snap(&hv, t, "24-hover-clip"));

    // Sitting on the taskbar, growing upwards.
    let dock = |i: &mut Island| {
        i.dock_bottom = true;
        i.gap = 9.0;
    };
    let mut tb = base(t);
    dock(&mut tb);
    tb.settle(t);
    shots.push(snap_taskbar(&tb, t, "25-taskbar-idle"));
    tb.set_media(Some(song("Blinding Lights", "The Weeknd", true, Some(blue_art.clone()))));
    run(&mut tb, t, 4.0);
    shots.push(snap_taskbar(&tb, t, "26-taskbar-music"));
    tb.add_clip("0300 1234567");
    tb.add_clip("Thanks, I'll send the report tonight");
    tb.set_expanded(true);
    tb.settle(t);
    shots.push(snap_taskbar(&tb, t, "27-taskbar-open"));
    let mut tg = base(t);
    dock(&mut tg);
    tg.settle(t);
    tg.set_media(Some(song("Blinding Lights", "The Weeknd", true, Some(blue_art.clone()))));
    run(&mut tg, t, 4.0);
    tg.set_expanded(true);
    run(&mut tg, t, 0.09);
    shots.push(snap_taskbar(&tg, t, "28-taskbar-growing"));

    let mut c = base(t);
    c.set_battery(Some(BatteryInfo { percent: 64, plugged_in: true, saver: false }), true);
    run(&mut c, t, 0.7);
    shots.push(snap(&c, t, "09-charging"));

    let mut lb = base(t);
    lb.set_battery(Some(BatteryInfo { percent: 21, plugged_in: false, saver: false }), false);
    lb.set_battery(Some(BatteryInfo { percent: 15, plugged_in: false, saver: false }), true);
    run(&mut lb, t, 0.7);
    shots.push(snap(&lb, t, "10-low-battery"));

    let mut cp = base(t);
    cp.set_caps(true, true);
    run(&mut cp, t, 0.7);
    shots.push(snap(&cp, t, "11-caps-lock"));

    let mut n = base(t);
    n.settings.show_notifications = true;
    n.notify("WhatsApp", "Ali", "Are we still on for the lab at 3?");
    run(&mut n, t, 0.7);
    shots.push(snap(&n, t, "12-notification"));

    let mut u = base(t);
    u.set_media(Some(song("دل دل پاکستان", "Vital Signs", true, Some(art([30, 140, 90], [10, 60, 40])))));
    run(&mut u, t, 4.0);
    u.set_expanded(true);
    u.settle(t);
    shots.push(snap(&u, t, "13-urdu-title-expanded"));

    // Mid-animation frames, to show the spring.
    let mut g = base(t);
    g.set_media(Some(song("Blinding Lights", "The Weeknd", true, Some(blue_art.clone()))));
    run(&mut g, t, 4.0);
    g.set_expanded(true);
    run(&mut g, t, 0.09);
    if std::env::var("DBG").is_ok() { for l in &g.layers { eprintln!("{:?} a={} pill={:?}", l.view, l.alpha.value, g.pill_rect()); } }
    shots.push(snap(&g, t, "14-growing-1"));
    run(&mut g, t, 0.08);
    shots.push(snap(&g, t, "15-growing-2"));

    let mut p = base(t);
    p.set_media(Some(song("Blinding Lights", "The Weeknd", false, None)));
    p.set_expanded(true);
    p.settle(t);
    shots.push(snap(&p, t, "16-paused-no-art"));

    if std::env::var("BENCH").is_ok() {
        let mut b = base(t);
        b.set_media(Some(song("Blinding Lights", "The Weeknd", true, Some(blue_art.clone()))));
        run(&mut b, t, 4.0);
        for (name, exp) in [("music compact", false), ("expanded", true)] {
            b.set_expanded(exp);
            b.settle(t);
            let mut layer = Pixmap::new((WIN_W * SCALE) as u32, (WIN_H * SCALE) as u32).unwrap();
            let mut rd = render::Renderer::new();
            let st = std::time::Instant::now();
            for k in 0..300 {
                let n = b.now + 1.0 / 30.0;
                b.update(n, t);
                let _ = k;
                rd.draw(&b, &mut layer, SCALE, t);
            }
            eprintln!("{name}: {:.2} ms per frame", st.elapsed().as_secs_f64() * 1000.0 / 300.0);
        }
    }
    if std::env::var("ANIM").is_ok() {
        for (scale, docked) in [(1.0f32, false), (1.5, false), (2.0, false), (1.5, true)] {
            let mut b = base(t);
            b.dock_bottom = docked;
            b.gap = if docked { 9.0 } else { 8.0 };
            b.set_media(Some(song("Blinding Lights", "The Weeknd", true, Some(blue_art.clone()))));
            run(&mut b, t, 4.0);
            for c in ["alpha", "a longer copied line of text", "0300 1234567", "https://example.com/page"] {
                b.add_clip(c);
            }
            let mut layer = Pixmap::new((WIN_W * scale) as u32, (WIN_H * scale) as u32).unwrap();
            let mut rd = render::Renderer::new();
            let (mut worst, mut total, mut n, mut tu) = (0.0f64, 0.0f64, 0, 0.0f64);
            for k in 0..600 {
                if k % 60 == 0 {
                    b.set_expanded((k / 60) % 2 == 0);
                }
                if k % 100 == 50 {
                    b.set_expanded(false);
                    let title = if k % 200 == 50 { "Levitating" } else { "Blinding Lights" };
                    b.set_media(Some(song(title, "Someone", true, Some(blue_art.clone()))));
                }
                if k == 330 {
                    b.set_visible(false);
                }
                if k == 380 {
                    b.set_visible(true);
                }
                if k == 450 {
                    b.set_volume(0.4, false, true);
                }
                if k == 125 {
                    b.open_clips(true);
                }
                if k == 140 {
                    b.clip_copied(1);
                }
                if k == 160 {
                    b.add_clip(&format!("new clip {scale}"));
                }
                if k == 170 {
                    b.open_clips(false);
                }
                if k == 250 {
                    b.clip_copied(0);
                }
                let now = b.now + 1.0 / 60.0;
                let st = std::time::Instant::now();
                b.update(now, t);
                tu += st.elapsed().as_secs_f64();
                rd.draw(&b, &mut layer, scale, t);
                let d = st.elapsed().as_secs_f64() * 1000.0;
                if k % 7 == 3 {
                    // The frame drawn bit by bit must match one drawn from scratch.
                    let mut fresh = Pixmap::new(layer.width(), layer.height()).unwrap();
                    render::Renderer::new().draw(&b, &mut fresh, scale, t);
                    let diff = layer.data().iter().zip(fresh.data()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
                    if diff > 2 {
                        eprintln!("frame {k} differs from a fresh draw by {diff}");
                        layer.save_png(format!("/tmp/bad-{k}-inc.png")).unwrap();
                        fresh.save_png(format!("/tmp/bad-{k}-fresh.png")).unwrap();
                    }
                }
                worst = worst.max(d);
                total += d;
                n += 1;
            }
            eprintln!("scale {scale}{}: avg {:.2} ms, worst {:.2} ms, update {:.3} ms", if docked { " on taskbar" } else { "" }, total / n as f64, worst, tu * 1000.0 / n as f64);
        }
    }
    for s in &shots {
        s.img.save_png(format!("{}/{}.png", out, s.name)).unwrap();
    }

    // Overview sheet: all shots in a grid, cropped to the top part.
    let crop_h = (WIN_H * SCALE) as u32;
    let cw = (WIN_W * SCALE) as u32;
    let cols = 3u32;
    let rows = (shots.len() as u32).div_ceil(cols);
    let gap = 12u32;
    let mut sheet = Pixmap::new(cols * cw + (cols + 1) * gap, rows * crop_h + (rows + 1) * gap).unwrap();
    sheet.fill(Color::from_rgba8(18, 18, 22, 255));
    for (k, s) in shots.iter().enumerate() {
        let (cx, cy) = (k as u32 % cols, k as u32 / cols);
        sheet.draw_pixmap(
            (gap + cx * (cw + gap)) as i32,
            (gap + cy * (crop_h + gap)) as i32,
            s.img.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    sheet.save_png(format!("{}/00-overview.png", out)).unwrap();
    println!("wrote {} screenshots to {}", shots.len() + 1, out);
}
