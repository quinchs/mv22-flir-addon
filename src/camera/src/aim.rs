/// Azimuth (right positive) and elevation (up positive) from the nose, degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Angles {
    pub az: f64,
    pub el: f64,
}

/// Three axes as DCS keeps them: forward, up, right.
pub type Rows = [[f32; 3]; 3];

pub const PERIOD_S: f64 = 0.05;
const AZ_LIMIT: f64 = 110.0;
const EL_DOWN: f64 = -80.0;
const EL_UP: f64 = 25.0;
const RATE_DEG_S: f64 = 60.0;
const LONGEST_MOVE_S: f64 = 0.2;

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn blend(x: f32, a: [f32; 3], y: f32, b: [f32; 3]) -> [f32; 3] {
    [x * a[0] + y * b[0], x * a[1] + y * b[1], x * a[2] + y * b[2]]
}

pub fn rows(body: Rows, a: Angles) -> Rows {
    let [forward, up, right] = body;
    let (sin_az, cos_az) = (a.az.to_radians().sin() as f32, a.az.to_radians().cos() as f32);
    let (sin_el, cos_el) = (a.el.to_radians().sin() as f32, a.el.to_radians().cos() as f32);
    let flat = blend(cos_az, forward, sin_az, right);
    let look = blend(cos_el, flat, sin_el, up);
    let side = blend(-sin_az, forward, cos_az, right);
    [look, cross(side, look), side]
}

fn clamped(a: Angles) -> Angles {
    Angles { az: a.az.clamp(-AZ_LIMIT, AZ_LIMIT), el: a.el.clamp(EL_DOWN, EL_UP) }
}

/// Positive is up from the horizon, right of the heading, nose up and right bank.
pub fn flight_path(gamma_deg: f64, drift_deg: f64, pitch_deg: f64, roll_rad: f64) -> Angles {
    let (sin_g, cos_g) = gamma_deg.to_radians().sin_cos();
    let (sin_d, cos_d) = drift_deg.to_radians().sin_cos();
    let (sin_p, cos_p) = pitch_deg.to_radians().sin_cos();
    let (sin_r, cos_r) = roll_rad.sin_cos();
    let (ahead, up, right) = (cos_g * cos_d, sin_g, cos_g * sin_d);
    let nose = ahead * cos_p + up * sin_p;
    let above = up * cos_p - ahead * sin_p;
    let wing = right * cos_r - above * sin_r;
    let roof = above * cos_r + right * sin_r;
    clamped(Angles { az: wing.atan2(nose).to_degrees(), el: roof.clamp(-1.0, 1.0).asin().to_degrees() })
}

fn angles_to(body: Rows, at: [f32; 3], spot: [f64; 3]) -> Option<Angles> {
    let way: [f64; 3] = std::array::from_fn(|i| spot[i] - f64::from(at[i]));
    let [ahead, above, right] = body.map(|axis| (0..3).map(|i| way[i] * f64::from(axis[i])).sum::<f64>());
    let level = ahead.hypot(right);
    (level.hypot(above) > 0.01)
        .then(|| Angles { az: right.atan2(ahead).to_degrees(), el: above.atan2(level).to_degrees() })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    Turret(Angles),
    Spot([f64; 3]),
}

impl Goal {
    fn angles(self, body: Rows, at: [f32; 3], last: Option<Angles>) -> Angles {
        match self {
            Goal::Turret(angles) => angles,
            Goal::Spot(spot) => {
                let last = last.unwrap_or_default();
                let mut angles = angles_to(body, at, spot).unwrap_or(last);
                // Behind us, stay at the stop we're at until it's back in reach: the turret can't
                // pass through the tail.
                if angles.az.abs() > AZ_LIMIT && last.az != 0.0 {
                    angles.az = angles.az.abs().copysign(last.az);
                }
                clamped(angles)
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Aim {
    goal: Option<Goal>,
    since_s: f64,
    /// Still to go to the goal when it was set.
    behind: Angles,
    move_s: f64,
    next: Option<(f64, Goal)>,
    shown: Option<(f64, Angles)>,
}

impl Aim {
    pub fn push(&mut self, now_s: f64, goal: Goal) {
        self.next = Some((now_s, goal));
    }

    fn left(&self, now_s: f64) -> f64 {
        if self.move_s > 0.0 { (1.0 - (now_s - self.since_s) / self.move_s).clamp(0.0, 1.0) } else { 0.0 }
    }

    pub fn frame(&mut self, now_s: f64, body: Rows, at: [f32; 3]) -> Angles {
        let last = self.shown.map(|(_, angles)| angles);
        if let Some((then_s, goal)) = self.next.take() {
            if let Some(old) = self.goal.filter(|_| last.is_some()) {
                let left = self.left(then_s);
                let (old, new) = (old.angles(body, at, last), goal.angles(body, at, last));
                self.behind = Angles {
                    az: old.az + self.behind.az * left - new.az,
                    el: old.el + self.behind.el * left - new.el,
                };
                self.move_s = (then_s - self.since_s).clamp(0.001, LONGEST_MOVE_S);
            }
            self.goal = Some(goal);
            self.since_s = then_s;
        }
        let Some(goal) = self.goal else { return Angles::default() };
        let left = self.left(now_s);
        let to = goal.angles(body, at, last);
        let mut view = Angles { az: to.az + self.behind.az * left, el: to.el + self.behind.el * left };
        if let Some((then_s, last)) = self.shown {
            let step = RATE_DEG_S * (now_s - then_s).max(0.0);
            view.az = last.az + (view.az - last.az).clamp(-step, step);
            view.el = last.el + (view.el - last.el).clamp(-step, step);
        }
        self.shown = Some((now_s, view));
        view
    }
}
