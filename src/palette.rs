use crate::config::PaletteKind;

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

const THEME: [&str; 7] = [
    "\x1b[90m", // muted / bright black
    "\x1b[37m", // white
    "\x1b[32m", // green (adapts to terminal theme)
    "\x1b[33m", // yellow / amber
    "\x1b[31m", // red
    "\x1b[91m", // bright red
    "\x1b[97m", // bright white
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

pub fn sgr(kind: PaletteKind, color_id: u8) -> &'static str {
    if color_id == 0 {
        return RESET;
    }
    let table = match kind {
        PaletteKind::Kitt => &KITT,
        PaletteKind::Ember => &EMBER,
        PaletteKind::Theme => &THEME,
        PaletteKind::Cyber => &CYBER,
    };
    let idx = (color_id as usize).saturating_sub(1).min(table.len() - 1);
    table[idx]
}

/// Maps normalized heat (0.0 = dimmest outer edge, 1.0 = hottest core) plus
/// optional transient boost into palette color ID 1..=7.
pub fn heat_to_color(heat: f32, spark: f32) -> u8 {
    let h = heat.clamp(0.0, 1.0);
    let base = 1.0 + h * 5.0; // 1.0..=6.0
    let boosted = (base + spark.clamp(0.0, 1.0) * 1.15).round();
    (boosted as i32).clamp(1, 7) as u8
}
