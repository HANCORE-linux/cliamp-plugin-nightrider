use crate::config::PaletteKind;
use cliamp_plugin::Value;

/// 7 foreground SGR stops per palette (index 1..=7; 0 = unstyled).
/// Stops 1..=6 form the cool-to-hot gradient; stop 7 is the hot beat/core spark.
/// No background color is ever emitted so the terminal/theme background stays transparent.
pub const RESET: &str = "\x1b[0m";

const KITT: [&str; 7] = [
    "\x1b[38;5;52m",  // deep ember
    "\x1b[38;5;88m",  // dark crimson
    "\x1b[38;5;124m", // crimson
    "\x1b[38;5;160m", // bright red
    "\x1b[38;5;196m", // laser scarlet
    "\x1b[38;5;208m", // hot orange-red core
    "\x1b[38;5;222m", // incandescent beat spark
];

const EMBER: [&str; 7] = [
    "\x1b[38;5;238m", // charcoal
    "\x1b[38;5;244m", // warm stone
    "\x1b[38;5;172m", // muted amber
    "\x1b[38;5;208m", // vivid orange
    "\x1b[38;5;203m", // coral crimson
    "\x1b[38;5;196m", // hot red
    "\x1b[38;5;223m", // warm glow highlight
];

/// Standard 16-color ANSI palette matching cliamp's built-in `PaletteFor(theme.Default())`:
/// ANSI 8 (Dim), ANSI 2 (SpectrumLow), ANSI 11 (SpectrumMid/Accent), ANSI 9 (SpectrumHigh),
/// and default foreground (ColorText). Automatically follows terminal / Omarchy themes live.
const TERMINAL_ANSI: [&str; 7] = [
    "\x1b[90m", // ANSI 8  - cliamp ColorDim
    "\x1b[32m", // ANSI 2  - cliamp SpectrumLow
    "\x1b[93m", // ANSI 11 - cliamp SpectrumMid / Accent
    "\x1b[93m", // ANSI 11 - cliamp SpectrumMid / Accent
    "\x1b[91m", // ANSI 9  - cliamp SpectrumHigh (hot accent)
    "\x1b[91m", // ANSI 9  - cliamp SpectrumHigh (hot core)
    "\x1b[39m", // Default - cliamp ColorText
];

const CYBER: [&str; 7] = [
    "\x1b[38;5;238m", // cool slate
    "\x1b[38;5;24m",  // deep teal
    "\x1b[38;5;31m",  // ocean cyan
    "\x1b[38;5;39m",  // electric blue-cyan
    "\x1b[38;5;51m",  // neon cyan
    "\x1b[38;5;123m", // bright aqua
    "\x1b[38;5;231m", // ice white spark
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPalette {
    stops: [String; 7],
    fingerprint: String,
}

impl ResolvedPalette {
    pub fn from_kind(kind: PaletteKind) -> Self {
        let src = match kind {
            PaletteKind::Theme => &TERMINAL_ANSI,
            PaletteKind::Kitt => &KITT,
            PaletteKind::Ember => &EMBER,
            PaletteKind::Cyber => &CYBER,
        };
        Self {
            stops: src.map(str::to_string),
            fingerprint: String::new(),
        }
    }

    /// Updates the palette live from cliamp's `theme.get` JSON response.
    /// - If the active cliamp theme supplies hex colors (e.g. Tokyo Night, Catppuccin,
    ///   Gruvbox, Matte Black, Osaka Jade), builds a 7-stop TrueColor SGR gradient from them.
    /// - If cliamp is on "Default - Terminal colors" (empty hex values), uses the
    ///   16-color ANSI palette so terminal / Omarchy desktop themes apply live.
    pub fn apply_cliamp_theme(&mut self, v: &Value) {
        let name = pick_str(v, "Name", "name");
        let bg = pick_str(v, "BG", "bg");
        let fg = pick_str(v, "FG", "fg");
        let bright_fg = pick_str(v, "BrightFG", "bright_fg");
        let accent = pick_str(v, "Accent", "accent");
        let green = pick_str(v, "Green", "green");
        let yellow = pick_str(v, "Yellow", "yellow");
        let red = pick_str(v, "Red", "red");

        let fp = format!("{name}|{bg}|{fg}|{bright_fg}|{accent}|{green}|{yellow}|{red}");
        if fp == self.fingerprint {
            return;
        }
        self.fingerprint = fp;

        let parsed_fg = parse_hex(fg);
        let parsed_accent = parse_hex(accent);
        let parsed_red = parse_hex(red);
        let parsed_yellow = parse_hex(yellow);
        let parsed_green = parse_hex(green);
        let parsed_bright = parse_hex(bright_fg);
        let parsed_bg = parse_hex(bg);

        // Default terminal theme has empty hex strings -> use 16-color ANSI.
        if parsed_fg.is_none()
            && parsed_accent.is_none()
            && parsed_red.is_none()
            && parsed_yellow.is_none()
        {
            self.stops = TERMINAL_ANSI.map(str::to_string);
            return;
        }

        let c_fg = parsed_fg.or(parsed_bright).unwrap_or((180, 180, 180));
        let c_bg = parsed_bg.unwrap_or((18, 18, 18));
        let c_accent = parsed_accent
            .or(parsed_green)
            .or(parsed_yellow)
            .or(parsed_red)
            .unwrap_or(c_fg);
        let c_bright = parsed_bright.unwrap_or_else(|| mix_rgb(c_accent, (255, 255, 255), 0.55));
        let c_secondary = parsed_green
            .filter(|&g| color_distance(g, c_accent) > 35)
            .unwrap_or(c_fg);

        // Anchor the entire Nightrider gradient on the active theme's signature Accent color
        // so switching themes (e.g. Osaka Jade -> Tokyo Night -> Dracula -> Matte Black)
        // transforms the whole visualizer unmistakably on both dark and light themes.
        let c1 = mix_rgb(c_accent, c_bg, 0.72); // deep outer ember tinted by theme accent
        let c2 = mix_rgb(c_accent, c_bg, 0.44); // muted outer wing
        let c3 = mix_rgb(c_accent, c_secondary, 0.30); // rich outer-mid transition
        let c4 = c_accent; // pure signature theme accent
        let c5 = mix_rgb(c_accent, c_bright, 0.30); // luminous inner body
        let c6 = mix_rgb(c_accent, c_bright, 0.62); // hot center spine & scanner core
        let c7 = c_bright; // high-contrast beat/peak spark

        self.stops = [
            rgb_sgr(c1),
            rgb_sgr(c2),
            rgb_sgr(c3),
            rgb_sgr(c4),
            rgb_sgr(c5),
            rgb_sgr(c6),
            rgb_sgr(c7),
        ];
    }

    pub fn sgr(&self, color_id: u8) -> &str {
        if color_id == 0 {
            return RESET;
        }
        let idx = (color_id as usize).saturating_sub(1).min(self.stops.len() - 1);
        &self.stops[idx]
    }
}

/// Maps normalized heat (0.0 = dimmest outer edge, 1.0 = hottest core) plus
/// optional transient boost into palette color ID 1..=7.
pub fn heat_to_color(heat: f32, spark: f32) -> u8 {
    let h = heat.clamp(0.0, 1.0);
    let base = 1.0 + h * 5.0; // 1.0..=6.0
    let boosted = (base + spark.clamp(0.0, 1.0) * 1.15).round();
    (boosted as i32).clamp(1, 7) as u8
}

fn pick_str<'a>(v: &'a Value, upper: &str, lower: &str) -> &'a str {
    v[upper]
        .as_str()
        .or_else(|| v[lower].as_str())
        .unwrap_or("")
}

fn parse_hex(s: &str) -> Option<(u8, u8, u8)> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some((r, g, b))
}

fn mix_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    (
        (a.0 as f32 * inv + b.0 as f32 * t).round().clamp(0.0, 255.0) as u8,
        (a.1 as f32 * inv + b.1 as f32 * t).round().clamp(0.0, 255.0) as u8,
        (a.2 as f32 * inv + b.2 as f32 * t).round().clamp(0.0, 255.0) as u8,
    )
}

fn color_distance(a: (u8, u8, u8), b: (u8, u8, u8)) -> u32 {
    let dr = a.0.abs_diff(b.0) as u32;
    let dg = a.1.abs_diff(b.1) as u32;
    let db = a.2.abs_diff(b.2) as u32;
    dr + dg + db
}

fn rgb_sgr((r, g, b): (u8, u8, u8)) -> String {
    format!("\x1b[38;2;{r};{g};{b}m")
}
