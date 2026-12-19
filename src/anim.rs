//! Damped springs, stepped with a fixed small sub-step so they behave the
//! same at any frame rate.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    stiffness: f32,
    damping: f32,
    epsilon: f32,
}

impl Spring {
    /// `response` is roughly the time in seconds to get most of the way there,
    /// `damping_ratio` below 1.0 gives a small overshoot.
    pub fn new(value: f32, response: f32, damping_ratio: f32, epsilon: f32) -> Self {
        let omega = 2.0 * std::f32::consts::PI / response.max(0.01);
        Spring {
            value,
            velocity: 0.0,
            target: value,
            stiffness: omega * omega,
            damping: 2.0 * damping_ratio * omega,
            epsilon,
        }
    }

    pub fn set_target(&mut self, t: f32) {
        self.target = t;
    }

    pub fn snap(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    pub fn step(&mut self, dt: f32) {
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return;
        }
        let mut left = dt.clamp(0.0, 0.1);
        const SUB: f32 = 1.0 / 240.0;
        while left > 0.0 {
            let h = left.min(SUB);
            let a = -self.stiffness * (self.value - self.target) - self.damping * self.velocity;
            self.velocity += a * h;
            self.value += self.velocity * h;
            left -= h;
        }
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }

    pub fn settled(&self) -> bool {
        (self.value - self.target).abs() < self.epsilon && self.velocity.abs() < self.epsilon * 4.0
    }
}

/// Smoothly eases a value toward a target, for meters and colours.
pub fn approach(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    current + (target - current) * (1.0 - (-rate * dt).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_reaches_target_and_settles() {
        let mut s = Spring::new(0.0, 0.4, 0.8, 0.05);
        s.set_target(100.0);
        let mut t = 0.0;
        while !s.settled() && t < 5.0 {
            s.step(1.0 / 60.0);
            t += 1.0 / 60.0;
        }
        assert!(s.settled());
        assert_eq!(s.value, 100.0);
        assert!(t < 1.5, "took {t}s");
    }

    #[test]
    fn underdamped_spring_overshoots_a_little() {
        let mut s = Spring::new(0.0, 0.4, 0.7, 0.05);
        s.set_target(100.0);
        let mut max: f32 = 0.0;
        for _ in 0..200 {
            s.step(1.0 / 60.0);
            max = max.max(s.value);
        }
        assert!(max > 100.5 && max < 115.0, "max {max}");
    }

    #[test]
    fn same_result_at_different_frame_rates() {
        let mut a = Spring::new(0.0, 0.4, 0.8, 0.01);
        let mut b = a;
        a.set_target(50.0);
        b.set_target(50.0);
        for _ in 0..30 {
            a.step(1.0 / 60.0);
        }
        for _ in 0..72 {
            b.step(1.0 / 144.0);
        }
        assert!((a.value - b.value).abs() < 0.5, "{} vs {}", a.value, b.value);
    }

    #[test]
    fn approach_moves_partway() {
        let v = approach(0.0, 1.0, 10.0, 0.1);
        assert!(v > 0.5 && v < 1.0);
    }
}
