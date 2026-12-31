#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// Forward, up, right, in metres from the aircraft's origin.
    pub turret: [f64; 3],
    pub gain_step: f64,
    pub level_step: f64,
    pub sharpness: f64,
}

impl Default for Tuning {
    fn default() -> Tuning {
        Tuning { turret: [6.5, -1.2, 0.0], gain_step: 4.0, level_step: 4.0, sharpness: 0.0002 }
    }
}

impl Tuning {
    pub fn checked(
        turret: [Option<f64>; 3],
        gain_step: Option<f64>,
        level_step: Option<f64>,
        sharpness: Option<f64>,
    ) -> Tuning {
        let pick = |value: Option<f64>, low: f64, high: f64, default: f64| {
            value.filter(|v| *v >= low && *v <= high).unwrap_or(default)
        };
        let d = Tuning::default();
        Tuning {
            turret: std::array::from_fn(|i| pick(turret[i], -30.0, 30.0, d.turret[i])),
            gain_step: pick(gain_step, 0.0, 9.0, d.gain_step),
            level_step: pick(level_step, 0.0, 9.0, d.level_step),
            sharpness: pick(sharpness, 0.0, 1.0, d.sharpness),
        }
    }
}

pub fn params(t: &Tuning, black_hot: bool) -> [(usize, f32); 6] {
    let step = |s: f64| ((s - 4.0) / 9.0) as f32;
    [
        (0, t.sharpness as f32),
        (2, step(t.gain_step)),
        (3, step(t.level_step)),
        (4, 0.0), // defocus: none
        (5, if black_hot { 1.0 } else { 0.0 }),
        (6, 0.0), // extra sharpening: none
    ]
}

pub fn fov_rad(deg: f64) -> Option<f32> {
    (deg > 0.0 && deg < 180.0).then(|| deg.to_radians() as f32)
}
