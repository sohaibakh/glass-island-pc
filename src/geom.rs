//! Small geometry helpers shared by drawing, hit testing and the full-screen check.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> R {
        R { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn inflate(&self, d: f32) -> R {
        R::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
}

/// Integer screen rectangle (left, top, right, bottom), as Windows uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IRect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl IRect {
    pub fn is_empty(&self) -> bool {
        self.r <= self.l || self.b <= self.t
    }
    pub fn union(self, o: IRect) -> IRect {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        IRect { l: self.l.min(o.l), t: self.t.min(o.t), r: self.r.max(o.r), b: self.b.max(o.b) }
    }
    pub fn clamp(self, w: i32, h: i32) -> IRect {
        IRect { l: self.l.clamp(0, w), t: self.t.clamp(0, h), r: self.r.clamp(0, w), b: self.b.clamp(0, h) }
    }
    /// The whole pixels a float rectangle touches.
    pub fn around(r: R) -> IRect {
        IRect { l: r.x.floor() as i32, t: r.y.floor() as i32, r: r.right().ceil() as i32, b: r.bottom().ceil() as i32 }
    }
    pub const EMPTY: IRect = IRect { l: 0, t: 0, r: 0, b: 0 };
}

/// True when a window rectangle covers the whole monitor, which is how
/// borderless full-screen games, videos and slideshows look. A maximised
/// window only covers the work area (the taskbar stays visible), so it does
/// not count.
pub fn covers_monitor(window: IRect, monitor: IRect) -> bool {
    window.l <= monitor.l && window.t <= monitor.t && window.r >= monitor.r && window.b >= monitor.b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_detection() {
        let mon = IRect { l: 0, t: 0, r: 1920, b: 1080 };
        assert!(covers_monitor(IRect { l: 0, t: 0, r: 1920, b: 1080 }, mon));
        // Some games overhang the screen by a few pixels.
        assert!(covers_monitor(IRect { l: -8, t: -8, r: 1928, b: 1088 }, mon));
        // Maximised window: taskbar visible.
        assert!(!covers_monitor(IRect { l: 0, t: 0, r: 1920, b: 1032 }, mon));
        // Window on another monitor.
        assert!(!covers_monitor(IRect { l: 1920, t: 0, r: 3840, b: 1080 }, mon));
    }

    #[test]
    fn rect_contains_and_inflate() {
        let r = R::new(10.0, 10.0, 20.0, 10.0);
        assert!(r.contains(10.0, 10.0));
        assert!(!r.contains(30.0, 10.0));
        assert!(r.inflate(2.0).contains(31.0, 21.0));
    }
}
