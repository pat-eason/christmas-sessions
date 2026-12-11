//! Synthesised fireplace: no samples, just filtered noise and small pops.

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, atomic::{AtomicU32, Ordering::Relaxed}};

/// Levels the app sets and the audio thread reads.
#[derive(Default)]
pub struct Mix {
    /// Fire strength times volume, as `f32` bits.
    fire: AtomicU32,
    wind: AtomicU32,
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
        let mut synth = Fire::new(config.sample_rate() as f32);
        let stream = device.build_output_stream(
            config.into(),
            move |out: &mut [f32], _: &_| {
                let fire = f32::from_bits(shared.fire.load(Relaxed));
                let wind = f32::from_bits(shared.wind.load(Relaxed));
                for frame in out.chunks_mut(channels) {
                    let (l, r) = synth.sample(fire, wind);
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
    pub fn set(&mut self, volume: f32, fire: f32, snowfall: f32) {
        self.mix.fire.store((volume * fire).to_bits(), Relaxed);
        self.mix.wind.store((volume * snowfall).to_bits(), Relaxed);
        let wanted = volume > 0.001 && (fire > 0.001 || snowfall > 0.001);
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

struct Fire {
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
    level: [f32; 2],
    /// Samples left in a burst of crackles.
    burst: f32,
}

impl Fire {
    fn new(rate: f32) -> Self {
        Self { rate, seed: 0x1234_5678, rumble: [0.0; 2], hiss: 0.0, hiss_slow: 0.0, gust: 0.5, gust_to: 0.5, pops: Vec::with_capacity(24), wind: [0.0; 2], howl: 0.0, level: [0.0; 2], burst: 0.0 }
    }
    fn rnd(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    fn sample(&mut self, fire: f32, wind: f32) -> (f32, f32) {
        let dt = 1.0 / self.rate;
        // Glide to new levels so toggles never click.
        self.level[0] += (fire - self.level[0]) * dt * 5.0;
        self.level[1] += (wind - self.level[1]) * dt * 1.5;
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
            // Noise burst through a damped resonator: a dry wooden tick.
            let f = 2.0 * (std::f32::consts::PI * (p.freq * dt).min(0.24)).sin();
            let x = white * p.level;
            p.b += f * p.a;
            p.a += f * (x - p.b - 0.55 * p.a);
            p.level *= p.decay;
            l += p.a * (1.0 - p.pan) * 1.5;
            r += p.a * p.pan * 1.5;
        }
        self.pops.retain(|p| p.level > 1e-4 || p.a.abs() > 1e-4);

        // Storm outside: band-passed noise with a wandering pitch.
        self.howl += (self.gust * 260.0 + 130.0 - self.howl) * dt * 0.8;
        let f = 2.0 * (std::f32::consts::PI * self.howl * dt).sin();
        self.wind[1] += f * self.wind[0];
        self.wind[0] += f * (white * 0.05 - self.wind[1] - 0.14 * self.wind[0]);
        let w = self.wind[0] * self.level[1] * (0.25 + self.gust) * 0.9;

        let k = self.level[0] * 0.8;
        ((l * k + w).clamp(-0.9, 0.9), (r * k + w).clamp(-0.9, 0.9))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(fire: f32, wind: f32) -> (f32, f32) {
        let mut f = Fire::new(48_000.0);
        // Skip the fade-in.
        (0..96_000).for_each(|_| drop(f.sample(fire, wind)));
        let (mut sum, mut peak) = (0.0, 0f32);
        for _ in 0..480_000 {
            let (l, r) = f.sample(fire, wind);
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
}
