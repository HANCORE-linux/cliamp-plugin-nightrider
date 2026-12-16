use cliamp_plugin::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteKind {
    Theme,
    Kitt,
    Ember,
    Cyber,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarStyle {
    Needle,
    Bars,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reactivity {
    Balanced,
    Punchy,
    Broad,
}

impl Reactivity {
    /// Blend factor between loudest band (1.0) and mean energy (0.0) for width gating.
    pub fn width_peak(self) -> f32 {
        match self {
            Self::Balanced => 0.85,
            Self::Punchy => 1.00,
            Self::Broad => 0.45,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub palette: PaletteKind,
    pub style: BarStyle,
    pub reactivity: Reactivity,
    pub idle: bool,
    pub sweep_secs: f32,
    pub peaks: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            palette: PaletteKind::Theme,
            style: BarStyle::Needle,
            reactivity: Reactivity::Balanced,
            idle: true,
            sweep_secs: 2.20,
            peaks: true,
        }
    }
}

impl Config {
    pub fn from_value(v: &Value) -> Self {
        let mut cfg = Self::default();

        if let Some(p) = v["palette"].as_str() {
            cfg.palette = match p {
                "kitt" => PaletteKind::Kitt,
                "ember" => PaletteKind::Ember,
                "cyber" => PaletteKind::Cyber,
                _ => PaletteKind::Theme,
            };
        }

        if let Some(s) = v["style"].as_str() {
            cfg.style = match s {
                "bars" => BarStyle::Bars,
                _ => BarStyle::Needle,
            };
        }

        if let Some(r) = v["reactivity"].as_str() {
            cfg.reactivity = match r {
                "punchy" => Reactivity::Punchy,
                "broad" => Reactivity::Broad,
                _ => Reactivity::Balanced,
            };
        }

        if let Some(i) = v["idle"].as_str() {
            cfg.idle = i != "off";
        }

        if let Some(sp) = v["speed"].as_str() {
            cfg.sweep_secs = match sp {
                "slow" => 3.20,
                "fast" => 1.35,
                _ => 2.20,
            };
        }

        if let Some(pk) = v["peaks"].as_str() {
            cfg.peaks = pk != "off";
        }

        cfg
    }
}
