//! What the app remembers between launches.

use crate::{env::EnvSettings, world::{Decor, ProjectColors}};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Quality {
    /// Adjusts resolution to hold 60 frames a second.
    #[default]
    Auto,
    Low,
    High,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Auto, Quality::Low, Quality::High];
    pub fn label(self) -> &'static str {
        match self {
            Quality::Auto => "Auto",
            Quality::Low => "Cooler",
            Quality::High => "Sharper",
        }
    }
}

/// Typeface and colour scheme for everything drawn over the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Look {
    /// Chunky candy shapes in ice and berry, with springy motion.
    #[default]
    Frosted,
    /// Serif headings, humanist sans body; pine glass and brass.
    Evergreen,
    /// All serif, high contrast; cranberry glass and champagne.
    Velvet,
    /// All geometric sans; midnight glass and lingonberry.
    Frost,
    /// Slab-leaning serif throughout; espresso glass and candle flame.
    Hearth,
    /// The first look: New York over SF on smoked amber.
    Original,
}

impl Look {
    pub const ALL: [Look; 6] = [Look::Frosted, Look::Evergreen, Look::Velvet, Look::Frost, Look::Hearth, Look::Original];
    pub fn label(self) -> &'static str {
        match self {
            Look::Frosted => "Frosted",
            Look::Evergreen => "Evergreen",
            Look::Velvet => "Velvet",
            Look::Frost => "Frost",
            Look::Hearth => "Hearth",
            Look::Original => "Original",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub look: Look,
    pub env: EnvSettings,
    pub decor: Decor,
    pub colors: ProjectColors,
    pub sound: bool,
    pub volume: f32,
    pub quality: Quality,
    pub soft_focus: bool,
    /// Hang sessions that closed in the last few hours, dimmed.
    pub show_closed: bool,
    /// Made-up sessions instead of real ones.
    pub demo: bool,
    pub mode: crate::core::Mode,
    pub head_bob: bool,
    /// Index into the hand's skin tones.
    pub skin: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            look: Look::default(),
            env: EnvSettings::default(),
            decor: Decor::default(),
            colors: ProjectColors::default(),
            sound: true,
            volume: 0.6,
            quality: Quality::Auto,
            soft_focus: false,
            show_closed: true,
            demo: false,
            mode: crate::core::Mode::First,
            head_bob: true,
            skin: 2,
        }
    }
}

fn path() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let base = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from)
    };
    Some(base.join("Christmas Sessions/settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        let Some(p) = path() else { return Self::default() };
        let Ok(bytes) = fs::read(&p) else { return Self::default() };
        serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            // Keep the unreadable file: it may hold an afternoon of decorating.
            log::warn!("settings unreadable ({e}); starting fresh");
            let _ = fs::rename(&p, p.with_extension("json.broken"));
            Self::default()
        })
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(p.parent().expect("settings path has a parent"))?;
            // Write aside and swap, so a crash cannot leave half a file.
            let tmp = p.with_extension("json.tmp");
            fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
            fs::rename(tmp, &p)
        };
        if let Err(e) = write() {
            log::warn!("could not save settings: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip_and_missing_fields() {
        let s = Settings { volume: 0.2, demo: true, ..Default::default() };
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!((back.volume, back.demo), (0.2, true));
        assert_eq!(back.decor, s.decor);
        let sparse: Settings = serde_json::from_str(r#"{"sound":false,"env":{"hour":3}}"#).unwrap();
        assert!(!sparse.sound && sparse.env.hour == 3.0 && !sparse.decor.placed.is_empty());
    }
}
