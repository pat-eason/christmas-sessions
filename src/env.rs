//! Time of day and weather, turned into the colours the renderer needs.

use chrono::{Local, Timelike};
use glam::{Vec3, vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Weather {
    Clear,
    Overcast,
    #[default]
    LightSnow,
    HeavySnow,
}

impl Weather {
    pub const ALL: [Weather; 4] = [Weather::Clear, Weather::Overcast, Weather::LightSnow, Weather::HeavySnow];
    pub fn label(self) -> &'static str {
        match self {
            Weather::Clear => "Clear",
            Weather::Overcast => "Overcast",
            Weather::LightSnow => "Light snow",
            Weather::HeavySnow => "Heavy snow",
        }
    }
    /// Cloud cover and snowfall, both 0 to 1.
    fn amounts(self) -> (f32, f32) {
        match self {
            Weather::Clear => (0.06, 0.0),
            Weather::Overcast => (0.92, 0.0),
            Weather::LightSnow => (0.62, 0.22),
            Weather::HeavySnow => (1.0, 1.0),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EnvSettings {
    /// Hours, 0 to 24. Ignored while `sync_clock` is on.
    pub hour: f32,
    pub sync_clock: bool,
    pub weather: Weather,
    pub aurora: bool,
    pub fire: bool,
}

impl Default for EnvSettings {
    fn default() -> Self {
        Self { hour: 19.5, sync_clock: false, weather: Weather::default(), aurora: true, fire: true }
    }
}

impl EnvSettings {
    pub fn current_hour(&self) -> f32 {
        if self.sync_clock { local_hour() } else { self.hour }
    }
}

pub fn local_hour() -> f32 {
    let now = Local::now();
    now.num_seconds_from_midnight() as f32 / 3600.0
}

pub fn is_night(hour: f32) -> bool {
    sun_direction(hour).y < -0.06
}

pub fn clock_label(hour: f32) -> String {
    let minutes = (hour * 60.0).round() as u32 % 1440;
    let (h, m) = (minutes / 60, minutes % 60);
    format!("{}:{m:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "am" } else { "pm" })
}

/// Everything eases towards its target, so weather rolls in and the fire
/// catches instead of snapping.
#[derive(Clone, Debug)]
pub struct Environment {
    cover: f32,
    snow: f32,
    aurora: f32,
    fire: f32,
    hour: f32,
    flicker: f32,
    started: bool,
}

/// Values consumed by the shaders. See `Globals` in `common.wgsl`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sky {
    pub light_dir: Vec3,
    pub light: Vec3,
    pub is_moon: bool,
    pub angular: f32,
    pub zenith: Vec3,
    pub horizon: Vec3,
    pub glow: Vec3,
    pub ground: Vec3,
    pub stars: f32,
    pub cover: f32,
    pub aurora: f32,
    pub snow: f32,
    pub fire: f32,
    pub fire_level: f32,
    pub night: f32,
    pub hour: f32,
}

impl Environment {
    pub fn new() -> Self {
        Self { cover: 0.0, snow: 0.0, aurora: 0.0, fire: 0.0, hour: 0.0, flicker: 1.0, started: false }
    }

    /// Returns the sky and how abruptly the lighting is changing, 0 to 1.
    pub fn step(&mut self, s: &EnvSettings, time: f32, dt: f32) -> (Sky, f32) {
        let (cover, snow) = s.weather.amounts();
        let want = (cover, snow, if s.aurora { 1.0 } else { 0.0 }, if s.fire { 1.0 } else { 0.0 });
        let mut target = s.current_hour();
        if !self.started {
            self.started = true;
            (self.cover, self.snow, self.aurora, self.fire) = want;
            self.hour = target;
        }
        let ease = |a: f32, b: f32, rate: f32| a + (b - a) * (1.0 - (-dt * rate).exp());
        let before = (self.cover, self.fire, self.hour);
        self.cover = ease(self.cover, want.0, 0.9);
        self.snow = ease(self.snow, want.1, 0.7);
        self.aurora = ease(self.aurora, want.2, 0.8);
        self.fire = ease(self.fire, want.3, 1.6);
        if self.fire < 0.004 && want.3 == 0.0 {
            self.fire = 0.0;
        }
        // Take the short way round midnight.
        if target - self.hour > 12.0 { target -= 24.0 } else if self.hour - target > 12.0 { target += 24.0 }
        self.hour = ease(self.hour, target, 4.0).rem_euclid(24.0);
        let rate = dt.max(1e-3);
        let change = ((self.cover - before.0).abs() * 0.8
            + (self.fire - before.1).abs()
            + ((self.hour - before.2).abs() % 23.0) * 0.6)
            / rate;

        // Sum of a few incommensurate wobbles plus the odd gust.
        let n = |f: f32, p: f32| (time * f + p).sin();
        let gust = (n(0.73, 0.0) * n(1.31, 2.0)).max(0.0) * 0.16;
        let raw = 1.0 + 0.055 * n(7.3, 0.0) + 0.05 * n(11.9, 1.7) + 0.04 * n(17.1, 4.0) + 0.05 * n(3.1, 0.6) + gust;
        self.flicker = ease(self.flicker, raw, 18.0);
        (self.sky(), change.min(1.0))
    }

    fn sky(&self) -> Sky {
        let sun = sun_direction(self.hour);
        let el = sun.y.asin().to_degrees();
        let c = keyed(el);
        let night = smooth(2.0, -9.0, el);
        let is_moon = el < -4.0;
        let cover = self.cover;

        // Cloud greys the sky, hides the sun and lifts the night a little,
        // because snow clouds catch light from the ground.
        let grey = |v: Vec3| Vec3::splat(v.dot(vec3(0.25, 0.5, 0.25)));
        let cool = vec3(0.94, 0.99, 1.07);
        let mean = (c.zenith + c.horizon) * 0.5;
        let lid = grey(mean) * cool * mix(0.66, 1.5, night);
        let zenith = c.zenith.lerp(lid * 0.92, cover * 0.94);
        let horizon = c.horizon.lerp(lid * 1.05, cover * 0.9);
        let clear = (1.0 - cover * 0.97).powf(1.3);
        let (light_dir, light) = if is_moon {
            let m = smooth(-4.0, -10.0, el);
            (moon_direction(self.hour), vec3(0.20, 0.27, 0.42) * 0.62 * m * clear)
        } else {
            (sun, c.sun * clear * smooth(-0.8, 1.5, el))
        };
        let bounce = 0.86 * (std::f32::consts::PI * (zenith * 0.55 + horizon * 0.45) + light * light_dir.y.max(0.0)) / std::f32::consts::PI;
        let aurora = self.aurora * smooth(-7.0, -13.0, el);
        Sky {
            light_dir,
            light,
            is_moon,
            angular: if is_moon { 0.016 } else { 0.0065 },
            zenith,
            horizon,
            glow: c.glow * clear + if is_moon { vec3(0.10, 0.13, 0.19) * clear } else { Vec3::ZERO },
            // Northern lights tint the snow very slightly.
            ground: bounce + vec3(0.004, 0.022, 0.012) * aurora * (1.0 - cover),
            stars: smooth(-5.0, -13.0, el),
            cover,
            aurora,
            snow: self.snow,
            fire: self.fire * self.flicker,
            fire_level: self.fire,
            night,
            hour: self.hour,
        }
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Midwinter sun at 46°N. South is -Z, the wall behind the tree, so low
/// afternoon light comes in through the right-hand window.
pub fn sun_direction(hour: f32) -> Vec3 {
    let (lat, dec) = (46f32.to_radians(), (-22f32).to_radians());
    let h = ((hour - 12.0) * 15.0).to_radians();
    let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos();
    let west = dec.cos() * h.sin();
    let north = dec.sin() * lat.cos() - dec.cos() * h.cos() * lat.sin();
    vec3(west, up, north).normalize()
}

/// A moon that crosses from the right-hand window to the back one overnight.
pub fn moon_direction(hour: f32) -> Vec3 {
    let t = (hour - 16.0).rem_euclid(24.0) / 16.0;
    let az = mix(0.95, -0.75, t.min(1.0));
    let el = 0.42 + 0.22 * (t.min(1.0) * std::f32::consts::PI).sin();
    vec3(az.sin() * el.cos(), el.sin(), -az.cos() * el.cos()).normalize()
}

struct Key {
    el: f32,
    zenith: Vec3,
    horizon: Vec3,
    glow: Vec3,
    sun: Vec3,
}

fn keyed(el: f32) -> Key {
    let k = |el, zenith: [f32; 3], horizon: [f32; 3], glow: [f32; 3], sun: [f32; 3]| Key {
        el,
        zenith: zenith.into(),
        horizon: horizon.into(),
        glow: glow.into(),
        sun: sun.into(),
    };
    let keys = [
        k(-16.0, [0.0085, 0.0145, 0.040], [0.020, 0.030, 0.064], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        k(-9.0, [0.018, 0.032, 0.095], [0.085, 0.085, 0.155], [0.06, 0.03, 0.02], [0.0, 0.0, 0.0]),
        k(-4.0, [0.065, 0.11, 0.29], [0.52, 0.33, 0.33], [0.75, 0.28, 0.10], [0.0, 0.0, 0.0]),
        k(0.0, [0.22, 0.34, 0.72], [1.55, 0.86, 0.50], [2.4, 0.85, 0.24], [7.0, 2.1, 0.45]),
        k(5.0, [0.55, 0.95, 1.95], [2.3, 1.75, 1.25], [2.5, 1.25, 0.52], [22.0, 11.5, 4.6]),
        k(12.0, [0.82, 1.50, 2.95], [2.7, 2.55, 2.35], [2.0, 1.45, 0.90], [34.0, 24.0, 14.5]),
        k(24.0, [0.95, 1.80, 3.60], [2.9, 3.10, 3.30], [1.6, 1.40, 1.10], [42.0, 34.0, 25.0]),
    ];
    if el <= keys[0].el {
        return k(el, keys[0].zenith.into(), keys[0].horizon.into(), [0.0; 3], [0.0; 3]);
    }
    for w in keys.windows(2) {
        if el <= w[1].el {
            let t = (el - w[0].el) / (w[1].el - w[0].el);
            return Key {
                el,
                zenith: w[0].zenith.lerp(w[1].zenith, t),
                horizon: w[0].horizon.lerp(w[1].horizon, t),
                glow: w[0].glow.lerp(w[1].glow, t),
                sun: w[0].sun.lerp(w[1].sun, t),
            };
        }
    }
    let [.., last] = keys;
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_keeps_winter_hours() {
        assert!(sun_direction(6.5).y < 0.0);
        assert!(sun_direction(9.0).y > 0.0);
        assert!(sun_direction(12.0).y > sun_direction(10.0).y);
        assert!(sun_direction(17.0).y < 0.0);
        assert!(sun_direction(15.5).x > 0.5, "afternoon sun reaches the right-hand window");
        assert!(sun_direction(8.5).x < -0.5, "morning sun reaches the left-hand window");
        assert!(sun_direction(12.0).z < -0.8, "noon sun comes in behind the tree");
    }

    #[test]
    fn aurora_only_shows_on_clear_enough_nights() {
        let mut e = Environment::new();
        let s = EnvSettings { hour: 12.0, ..Default::default() };
        assert_eq!(e.step(&s, 0.0, 0.016).0.aurora, 0.0);
        let mut e = Environment::new();
        let s = EnvSettings { hour: 23.0, ..Default::default() };
        assert!(e.step(&s, 0.0, 0.016).0.aurora > 0.9);
    }

    #[test]
    fn midnight_is_crossed_the_short_way() {
        let mut e = Environment::new();
        let mut s = EnvSettings { hour: 23.9, ..Default::default() };
        e.step(&s, 0.0, 0.016);
        s.hour = 0.1;
        let (sky, _) = e.step(&s, 0.0, 0.016);
        assert!(sky.hour > 23.8 || sky.hour < 0.2, "went through {}", sky.hour);
    }

    #[test]
    fn clock_labels() {
        assert_eq!(clock_label(0.0), "12:00 am");
        assert_eq!(clock_label(13.5), "1:30 pm");
        assert_eq!(clock_label(23.999), "12:00 am");
    }
}
