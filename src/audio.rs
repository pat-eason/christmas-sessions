//! Synthesised fireplace and weather: no samples, just filtered noise and
//! small pops.

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, atomic::{AtomicU32, Ordering::Relaxed}};

/// How loud each weather layer is, 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ambience {
    /// Gusting storm wind.
    pub wind: f32,
    /// Soft breeze heard through the walls.
    pub breeze: f32,
    /// Snow tapping on the roof.
    pub taps: f32,
}

impl Ambience {
    /// Derived from the eased cloud cover and snowfall, so the sound rolls in
    /// with the weather. Heavy snow: wind and taps. Light snow: lighter wind
    /// and taps over a little breeze. Overcast: a muted breeze. Clear: quiet.
    pub fn of(cover: f32, snow: f32) -> Self {
        let snow = snow.clamp(0.0, 1.0);
        let fall = snow.sqrt();
        Self {
            wind: fall * 0.8,
            breeze: ((cover - 0.3) / 0.6).clamp(0.0, 1.0) * (1.0 - snow),
            taps: fall,
        }
    }
}

/// Levels the app sets and the audio thread reads, as `f32` bits, each
/// already multiplied by the volume.
#[derive(Default)]
pub struct Mix {
    fire: AtomicU32,
    wind: AtomicU32,
    breeze: AtomicU32,
    taps: AtomicU32,
}

pub struct Audio {
    mix: Arc<Mix>,
    stream: cpal::Stream,
    playing: bool,
}

impl Audio {
    pub fn new() -> Result<Self> {
        let device = cpal::default_host().default_output_device().context("no audio output")?;
        let config = device.default_output_config()?;
        anyhow::ensure!(config.sample_format() == cpal::SampleFormat::F32, "unsupported sample format {}", config.sample_format());
        let mix = Arc::new(Mix::default());
        let shared = mix.clone();
        let channels = config.channels() as usize;
        let mut synth = Synth::new(config.sample_rate() as f32);
        let stream = device.build_output_stream(
            config.into(),
            move |out: &mut [f32], _: &_| {
                let load = |a: &AtomicU32| f32::from_bits(a.load(Relaxed));
                let levels = [load(&shared.fire), load(&shared.wind), load(&shared.breeze), load(&shared.taps)];
                for frame in out.chunks_mut(channels) {
                    let (l, r) = synth.sample(levels);
                    for (i, s) in frame.iter_mut().enumerate() {
                        *s = match i { 0 => l, 1 => r, _ => 0.0 };
                    }
                }
            },
            |e| log::warn!("audio stream: {e}"),
            None,
        )?;
        stream.play()?;
        Ok(Self { mix, stream, playing: true })
    }

    /// `volume` zero suspends the stream, so a muted app uses no audio at all.
    pub fn set(&mut self, volume: f32, fire: f32, weather: Ambience) {
        let layers = [(&self.mix.fire, fire), (&self.mix.wind, weather.wind), (&self.mix.breeze, weather.breeze), (&self.mix.taps, weather.taps)];
        for (slot, level) in layers {
            slot.store((volume * level).to_bits(), Relaxed);
        }
        let wanted = volume > 0.001 && layers.iter().any(|(_, level)| *level > 0.001);
        if wanted != self.playing {
            let done = if wanted { self.stream.play() } else { self.stream.pause() };
            match done {
                Ok(()) => self.playing = wanted,
                Err(e) => log::warn!("audio: {e}"),
            }
        }
    }
}

struct Pop {
    /// Remaining energy and its decay per sample.
    level: f32,
    decay: f32,
    /// Resonator state.
    a: f32,
    b: f32,
    freq: f32,
    pan: f32,
}

impl Pop {
    /// Noise burst through a damped resonator: a dry tick.
    fn ring(&mut self, white: f32, dt: f32) -> f32 {
        let f = 2.0 * (std::f32::consts::PI * (self.freq * dt).min(0.24)).sin();
        let x = white * self.level;
        self.b += f * self.a;
        self.a += f * (x - self.b - 0.55 * self.a);
        self.level *= self.decay;
        self.a
    }
    fn done(&self) -> bool {
        self.level < 1e-4 && self.a.abs() < 1e-4
    }
}

struct Synth {
    rate: f32,
    seed: u32,
    rumble: [f32; 2],
    hiss: f32,
    hiss_slow: f32,
    gust: f32,
    gust_to: f32,
    pops: Vec<Pop>,
    wind: [f32; 2],
    howl: f32,
    /// Two low-passed noise channels per side for the breeze.
    breeze: [[f32; 2]; 2],
    swell: f32,
    swell_to: f32,
    taps: Vec<Pop>,
    /// The roof muffles the taps: one low-pass per side.
    roof: [f32; 2],
    /// Fire, wind, breeze and taps, gliding to their targets.
    level: [f32; 4],
    /// Samples left in a burst of crackles.
    burst: f32,
}

impl Synth {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            seed: 0x1234_5678,
            rumble: [0.0; 2],
            hiss: 0.0,
            hiss_slow: 0.0,
            gust: 0.5,
            gust_to: 0.5,
            pops: Vec::with_capacity(24),
            wind: [0.0; 2],
            howl: 0.0,
            breeze: [[0.0; 2]; 2],
            swell: 0.5,
            swell_to: 0.5,
            taps: Vec::with_capacity(32),
            roof: [0.0; 2],
            level: [0.0; 4],
            burst: 0.0,
        }
    }
    fn rnd(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    fn sample(&mut self, want: [f32; 4]) -> (f32, f32) {
        let dt = 1.0 / self.rate;
        // Glide to new levels so toggles never click.
        for (level, (want, speed)) in self.level.iter_mut().zip(want.into_iter().zip([5.0, 1.5, 1.0, 1.5])) {
            *level += (want - *level) * dt * speed;
        }
        let white = self.rnd() * 2.0 - 1.0;
        if self.rnd() < dt * 0.7 {
            self.gust_to = 0.35 + 0.65 * self.rnd();
        }
        self.gust += (self.gust_to - self.gust) * dt * 1.8;

        // Low roar of the draught and a faint hiss of sap.
        self.rumble[0] += (white - self.rumble[0]) * (dt * 620.0).min(1.0);
        self.rumble[1] += (self.rumble[0] - self.rumble[1]) * (dt * 900.0).min(1.0);
        self.hiss += (white - self.hiss) * (dt * 22_000.0).min(1.0);
        self.hiss_slow += (self.hiss - self.hiss_slow) * (dt * 9_000.0).min(1.0);
        let bed = self.rumble[1] * 1.15 * self.gust + (self.hiss - self.hiss_slow) * 0.010 * self.gust;

        // Crackles arrive in flurries with the odd loud snap.
        if self.burst > 0.0 {
            self.burst -= 1.0;
        } else if self.rnd() < dt * 0.55 {
            self.burst = self.rate * (0.15 + 0.7 * self.rnd());
        }
        let per_second = if self.burst > 0.0 { 24.0 } else { 3.2 };
        if self.pops.len() < 24 && self.rnd() < dt * per_second {
            let size = self.rnd().powi(5);
            let snap = self.rnd() < 0.03;
            let pop = Pop {
                level: if snap { 0.34 } else { 0.022 + 0.17 * size },
                decay: (-dt * (if snap { 120.0 } else { 260.0 + 900.0 * self.rnd() })).exp(),
                a: 0.0,
                b: 0.0,
                freq: if snap { 900.0 + 700.0 * self.rnd() } else { 1500.0 + 5200.0 * self.rnd() },
                pan: 0.3 + 0.4 * self.rnd(),
            };
            self.pops.push(pop);
        }
        let (mut l, mut r) = (bed, bed);
        for p in &mut self.pops {
            let a = p.ring(white, dt);
            l += a * (1.0 - p.pan) * 1.5;
            r += a * p.pan * 1.5;
        }
        self.pops.retain(|p| !p.done());

        // Storm outside: band-passed noise with a wandering pitch.
        self.howl += (self.gust * 260.0 + 130.0 - self.howl) * dt * 0.8;
        let f = 2.0 * (std::f32::consts::PI * self.howl * dt).sin();
        self.wind[1] += f * self.wind[0];
        self.wind[0] += f * (white * 0.05 - self.wind[1] - 0.14 * self.wind[0]);
        let w = self.wind[0] * self.level[1] * (0.25 + self.gust) * 0.9;

        // Breeze through the log walls: deep, slow, almost felt more than heard.
        if self.rnd() < dt * 0.25 {
            self.swell_to = 0.3 + 0.7 * self.rnd();
        }
        self.swell += (self.swell_to - self.swell) * dt * 0.6;
        let mut breeze = [0.0; 2];
        for (side, out) in breeze.iter_mut().enumerate() {
            let noise = if side == 0 { white } else { self.rnd() * 2.0 - 1.0 };
            let lp = &mut self.breeze[side];
            lp[0] += (noise - lp[0]) * (dt * 380.0).min(1.0);
            lp[1] += (lp[0] - lp[1]) * (dt * 520.0).min(1.0);
            *out = lp[1] * 0.16 * self.swell * self.level[2];
        }

        // Snow landing on the roof: soft ticks scattered across it, muffled
        // by the boards. Heavier snow means more of them, never louder ones.
        if self.level[3] > 0.002 && self.taps.len() < 32 && self.rnd() < dt * 18.0 * self.level[3] {
            let tap = Pop {
                level: 0.006 + 0.03 * self.rnd().powi(3),
                decay: (-dt * (700.0 + 900.0 * self.rnd())).exp(),
                a: 0.0,
                b: 0.0,
                freq: 900.0 + 2400.0 * self.rnd(),
                pan: 0.1 + 0.8 * self.rnd(),
            };
            self.taps.push(tap);
        }
        let mut tap = [0.0; 2];
        for p in &mut self.taps {
            let a = p.ring(white, dt);
            tap[0] += a * (1.0 - p.pan);
            tap[1] += a * p.pan;
        }
        self.taps.retain(|p| !p.done());
        for (side, out) in tap.iter_mut().enumerate() {
            self.roof[side] += (*out - self.roof[side]) * (dt * 9_000.0).min(1.0);
            *out = self.roof[side] * 8.0 * self.level[3];
        }

        let k = self.level[0] * 0.8;
        (
            (l * k + w + breeze[0] + tap[0]).clamp(-0.9, 0.9),
            (r * k + w + breeze[1] + tap[1]).clamp(-0.9, 0.9),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(fire: f32, wind: f32) -> (f32, f32) {
        measure([fire, wind, 0.0, 0.0])
    }

    fn weather(cover: f32, snow: f32) -> (f32, f32) {
        let a = Ambience::of(cover, snow);
        measure([0.0, a.wind, a.breeze, a.taps])
    }

    fn measure(levels: [f32; 4]) -> (f32, f32) {
        let mut f = Synth::new(48_000.0);
        // Skip the fade-in.
        (0..192_000).for_each(|_| { f.sample(levels); });
        let (mut sum, mut peak) = (0.0, 0f32);
        for _ in 0..480_000 {
            let (l, r) = f.sample(levels);
            assert!(l.is_finite() && r.is_finite());
            sum += l * l;
            peak = peak.max(l.abs());
        }
        ((sum / 480_000.0f32).sqrt(), peak)
    }

    #[test]
    fn crackle_is_audible_but_subtle() {
        let (level, peak) = rms(1.0, 0.0);
        assert!((0.002..0.08).contains(&level), "rms {level}");
        assert!(peak > 4.0 * level && peak < 0.9, "peak {peak} should stand out from rms {level}");
    }

    #[test]
    fn silence_is_silent() {
        assert!(rms(0.0, 0.0).1 < 1e-5);
    }

    #[test]
    fn wind_stays_bounded() {
        let (level, peak) = rms(0.0, 1.0);
        assert!(level > 0.0005 && peak < 0.5, "rms {level} peak {peak}");
    }

    #[test]
    fn weather_layers_follow_the_sky() {
        let clear = Ambience::of(0.06, 0.0);
        assert_eq!(clear, Ambience::default(), "clear is quiet");
        let overcast = Ambience::of(0.92, 0.0);
        assert!(overcast.breeze > 0.9 && overcast.wind == 0.0 && overcast.taps == 0.0);
        let light = Ambience::of(0.62, 0.22);
        let heavy = Ambience::of(1.0, 1.0);
        assert!(light.wind > 0.0 && light.taps > 0.0 && light.wind < heavy.wind && light.taps < heavy.taps);
    }

    #[test]
    fn weather_gets_louder_as_it_worsens() {
        let clear = weather(0.06, 0.0).0;
        let overcast = weather(0.92, 0.0).0;
        let light = weather(0.62, 0.22).0;
        let heavy = weather(1.0, 1.0).0;
        assert!(clear < 1e-5, "clear {clear}");
        assert!(overcast > 0.001, "overcast breeze is audible: {overcast}");
        assert!(overcast < light && light < heavy, "overcast {overcast} light {light} heavy {heavy}");
        assert!(heavy < 0.08, "heavy {heavy}");
    }

    #[test]
    fn taps_are_light_ticks() {
        let (level, peak) = measure([0.0, 0.0, 0.0, 1.0]);
        assert!(level > 0.0003 && level < 0.02, "rms {level}");
        assert!(peak > 3.0 * level && peak < 0.3, "peak {peak} vs rms {level}");
    }
}
