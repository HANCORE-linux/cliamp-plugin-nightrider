use crate::config::{BarStyle, Config, PaletteKind};
use crate::palette::{RESET, ResolvedPalette, heat_to_color};
use cliamp_plugin::{Frame, Value};
use std::f32::consts::PI;

const SILENCE_THRESH: f32 = 0.018;
const IDLE_DELAY_SECS: f32 = 0.65;
const IDLE_FADE_IN_SECS: f32 = 0.45;
const IDLE_FADE_OUT_SECS: f32 = 0.08;

const BAR_ATTACK_RATE: f32 = 38.0;
const BAR_DECAY_RATE: f32 = 6.2;
const EXP_ATTACK_RATE: f32 = 24.0;
const EXP_DECAY_RATE: f32 = 4.2;

const PEAK_HOLD_SECS: f32 = 0.14;
const PEAK_FALL_RATE: f32 = 1.45;

const IDLE_PHOSPHOR_ATTACK: f32 = 9.0;
const IDLE_PHOSPHOR_DECAY: f32 = 2.2;
const IDLE_BASE_HEIGHT: f32 = 0.22;
const IDLE_BUMP_HEIGHT: f32 = 0.36;
const LOW_FPS_DT_THRESH: f32 = 0.115;

#[derive(Clone, Copy)]
struct Cell {
    ch: char,
    color: u8,
}

impl Default for Cell {
    fn default() -> Self {
        Self { ch: ' ', color: 0 }
    }
}

pub struct Engine {
    config: Config,
    palette: ResolvedPalette,
    last_theme_poll_ms: Option<u64>,
    last_ms: Option<u64>,
    avg_dt: f32,
    silent_secs: f32,
    idle_mix: f32,
    sweep_phase: f32,
    smooth_expansion: f32,
    prev_low_peak: f32,
    flash: f32,
    beat_cooldown: f32,
    // Per-column state (sized to cols)
    bar_levels: Vec<f32>,
    bar_peaks: Vec<f32>,
    peak_hold: Vec<f32>,
    idle_glow: Vec<f32>,
    // Reusable scratch buffers (zero per-frame allocations after warmup)
    grid: Vec<Cell>,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            palette: ResolvedPalette::from_kind(config.palette),
            last_theme_poll_ms: None,
            last_ms: None,
            avg_dt: 0.05,
            silent_secs: 0.0,
            idle_mix: 0.0,
            sweep_phase: 0.0,
            smooth_expansion: 0.0,
            prev_low_peak: 0.0,
            flash: 0.0,
            beat_cooldown: 0.0,
            bar_levels: Vec::new(),
            bar_peaks: Vec::new(),
            peak_hold: Vec::new(),
            idle_glow: Vec::new(),
            grid: Vec::new(),
        }
    }

    pub fn render(&mut self, frame: &Frame, now_ms: u64) -> Vec<u8> {
        let rows = frame.rows;
        let cols = frame.cols;
        if rows == 0 || cols == 0 {
            return Vec::new();
        }
        if cols < 16 || rows < 3 {
            return small_window_notice(rows, cols);
        }

        let dt = self.step_dt(now_ms);
        self.ensure_buffers(rows, cols);

        // 1. Analyze incoming spectrum (64 bands in cliamp 3, works with any count).
        let (peak, mean, bass, low_peak) = analyze_spectrum(&frame.bands);

        // 2. Beat / transient onset detection for crisp center spine pulse.
        self.beat_cooldown = (self.beat_cooldown - dt).max(0.0);
        if low_peak > self.prev_low_peak * 1.24 + 0.075 && self.beat_cooldown <= 0.0 {
            self.flash = (0.65 + 0.35 * low_peak).min(1.0);
            self.beat_cooldown = 0.16;
        }
        self.flash = (self.flash - dt * 3.8).max(0.0);
        self.prev_low_peak = low_peak;

        // 3. Silence & smooth active <-> idle crossfade.
        if peak < SILENCE_THRESH {
            self.silent_secs = (self.silent_secs + dt).min(10.0);
        } else {
            self.silent_secs = 0.0;
        }

        if self.config.idle && self.silent_secs >= IDLE_DELAY_SECS {
            self.idle_mix = (self.idle_mix + dt / IDLE_FADE_IN_SECS).min(1.0);
        } else {
            self.idle_mix = (self.idle_mix - dt / IDLE_FADE_OUT_SECS).max(0.0);
        }

        // 4. Horizontal voice-box expansion envelope.
        let wp = self.config.reactivity.width_peak();
        let raw_energy = (wp * peak + (1.0 - wp) * mean).clamp(0.0, 1.0);
        let target_exp = if raw_energy < SILENCE_THRESH {
            0.0
        } else {
            raw_energy.powf(0.82)
        };
        let exp_rate = if target_exp > self.smooth_expansion {
            EXP_ATTACK_RATE
        } else {
            EXP_DECAY_RATE
        };
        self.smooth_expansion = approach(self.smooth_expansion, target_exp, dt, exp_rate);

        // 5. Idle K.I.T.T. scanner with directional phosphor comet tail.
        self.update_idle_scanner(cols, dt);

        // 6. Update per-column active bars & peak-hold dots, then draw into grid.
        let mid_x = cols / 2;
        let mid_y = rows / 2;
        let half_cols = (cols as f32 * 0.5).max(1.0);
        let max_half = ((rows.saturating_sub(1)) as f32 * 0.5).max(1.0);
        let expansion_cols = self.smooth_expansion * half_cols;

        self.grid.fill(Cell::default());

        let idle_mix = self.idle_mix;
        let active_mix = 1.0 - idle_mix;

        for x in 0..cols {
            let dist = x.abs_diff(mid_x);
            if dist % 2 != 0 {
                continue;
            }

            let u = (dist as f32 / half_cols).clamp(0.0, 1.0);

            // Sample high-resolution spectrum smoothly around u.
            let mut target_val = sample_band(&frame.bands, u);
            // Anchor the central voice-box core with bass/presence energy.
            if u < 0.14 {
                let core_w = 1.0 - u / 0.14;
                target_val = target_val.max(bass * (0.72 + 0.28 * core_w));
            }
            // Subtle beat lift near the center spine.
            target_val = (target_val + self.flash * 0.14 * (1.0 - u).powi(2)).clamp(0.0, 1.0);

            // Soft radial feathering at the moving horizontal expansion edge.
            let feather = (half_cols * 0.12).max(2.0);
            let edge_gate = if expansion_cols <= 0.01 {
                0.0
            } else {
                ((expansion_cols + feather * 0.35 - dist as f32) / feather).clamp(0.0, 1.0)
            };

            let gated_target = target_val * edge_gate;

            let bar_rate = if gated_target > self.bar_levels[x] {
                BAR_ATTACK_RATE
            } else {
                BAR_DECAY_RATE
            };
            let level = approach(self.bar_levels[x], gated_target, dt, bar_rate);
            self.bar_levels[x] = level;

            // Peak-hold tracker.
            if level >= self.bar_peaks[x] {
                self.bar_peaks[x] = level;
                self.peak_hold[x] = PEAK_HOLD_SECS;
            } else if self.peak_hold[x] > 0.0 {
                self.peak_hold[x] = (self.peak_hold[x] - dt).max(0.0);
            } else {
                self.bar_peaks[x] = (self.bar_peaks[x] - dt * PEAK_FALL_RATE).max(level);
            }

            // Active presence & heat (hot center -> cool outer wings).
            let active_visible = edge_gate > 0.04 || level > 0.025;
            let active_height = level * max_half * 0.94;
            let active_heat = if expansion_cols > 1.0 {
                (1.0 - (dist as f32 / expansion_cols).clamp(0.0, 1.0)).powf(0.85)
            } else {
                1.0
            };

            // Idle scanner presence & heat (phosphor comet).
            let glow = self.idle_glow[x];
            let idle_height = max_half * (IDLE_BASE_HEIGHT + IDLE_BUMP_HEIGHT * glow);
            let idle_heat = (0.08 + 0.92 * glow).clamp(0.0, 1.0);

            let visible = (active_mix > 0.02 && active_visible) || idle_mix > 0.02;
            if !visible {
                continue;
            }

            // Composite active + idle smoothly.
            let (final_height, final_heat, spark) = if idle_mix <= 0.001 {
                let s = self.flash * (1.0 - u).powi(2) * (0.4 + 0.6 * level);
                (active_height, active_heat, s)
            } else if idle_mix >= 0.999 {
                let s = ((glow - 0.82) / 0.18).clamp(0.0, 1.0) * 0.85;
                (idle_height, idle_heat, s)
            } else {
                let a_h = if active_visible { active_height } else { 0.0 };
                let h = a_h * active_mix + idle_height * idle_mix;
                let heat = active_heat * active_mix + idle_heat * idle_mix;
                let s = self.flash * (1.0 - u).powi(2) * active_mix
                    + ((glow - 0.82) / 0.18).clamp(0.0, 1.0) * 0.85 * idle_mix;
                (h, heat, s)
            };

            self.draw_column(
                x,
                rows,
                cols,
                mid_y,
                max_half,
                final_height,
                final_heat,
                spark,
                self.bar_peaks[x] * max_half * 0.94,
                active_visible && idle_mix < 0.25,
            );
        }

        self.encode_sgr(rows, cols)
    }

    pub fn wants_theme_poll(&self, now_ms: u64) -> bool {
        if self.config.palette != PaletteKind::Theme {
            return false;
        }
        match self.last_theme_poll_ms {
            None => true,
            Some(prev) => now_ms < prev || now_ms - prev >= 100,
        }
    }

    pub fn update_theme(&mut self, theme: &Value, now_ms: u64) {
        self.last_theme_poll_ms = Some(now_ms);
        if self.config.palette == PaletteKind::Theme {
            self.palette.apply_cliamp_theme(theme);
        }
    }

    fn step_dt(&mut self, now_ms: u64) -> f32 {
        let raw_dt = match self.last_ms {
            None => 0.05,
            Some(prev) if now_ms >= prev => (now_ms - prev) as f32 / 1000.0,
            Some(_) => 0.05,
        };
        self.last_ms = Some(now_ms);
        let tracked = raw_dt.clamp(0.008, 0.50);
        self.avg_dt = self.avg_dt * 0.72 + tracked * 0.28;
        raw_dt.clamp(0.0, 0.25)
    }

    fn ensure_buffers(&mut self, rows: usize, cols: usize) {
        if self.bar_levels.len() != cols {
            self.bar_levels.resize(cols, 0.0);
            self.bar_peaks.resize(cols, 0.0);
            self.peak_hold.resize(cols, 0.0);
            self.idle_glow.resize(cols, 0.0);
        }
        let needed = rows * cols;
        if self.grid.len() != needed {
            self.grid.resize(needed, Cell::default());
        }
    }

    fn update_idle_scanner(&mut self, cols: usize, dt: f32) {
        if !self.config.idle {
            for g in &mut self.idle_glow {
                *g = 0.0;
            }
            return;
        }

        if self.idle_mix <= 0.001 && self.silent_secs < IDLE_DELAY_SECS {
            let decay = (-dt * IDLE_PHOSPHOR_DECAY * 2.0).exp();
            for g in &mut self.idle_glow {
                *g *= decay;
            }
            return;
        }

        // When cliamp throttles ticks to low-FPS pause/idle mode (~5 FPS -> 0.7 FPS),
        // settle gracefully into a centered K.I.T.T. standby glow instead of teleporting.
        if self.avg_dt > LOW_FPS_DT_THRESH {
            let mid_x = (cols as f32 - 1.0) * 0.5;
            let reach = (cols as f32 * 0.28).max(5.0);
            for x in 0..cols {
                let d = ((x as f32 - mid_x).abs() / reach).clamp(0.0, 1.0);
                let target = (1.0 - d) * (1.0 - d) * 0.75;
                self.idle_glow[x] = approach(self.idle_glow[x], target, dt, 4.0);
            }
            return;
        }

        let sweep_secs = self.config.sweep_secs.max(0.8);
        self.sweep_phase = (self.sweep_phase + dt / sweep_secs) % 2.0;

        let moving_right = self.sweep_phase < 1.0;
        let tri = if moving_right {
            self.sweep_phase
        } else {
            2.0 - self.sweep_phase
        };
        // Gentle turnaround easing (28% cosine, 72% linear) avoids the 1.57x mid-screen
        // velocity spike so the beam advances cleanly at ~1 bar per tick at 17-20 FPS.
        let smooth_tri = 0.28 * (0.5 - 0.5 * (tri * PI).cos()) + 0.72 * tri;
        let sweep_x = smooth_tri * (cols.saturating_sub(1)) as f32;

        let dir = if moving_right { 1.0 } else { -1.0 };
        let lead_width = (cols as f32 * 0.20).max(4.0);
        let trail_width = (cols as f32 * 0.48).max(8.0);

        for x in 0..cols {
            let signed = (x as f32 - sweep_x) * dir;
            let dist_norm = if signed > 0.0 {
                signed / lead_width
            } else {
                (-signed) / trail_width
            };
            // Smoothstep bell falloff so neighboring columns swell gradually without popping.
            let t = (1.0 - dist_norm).clamp(0.0, 1.0);
            let beam = t * t * (3.0 - 2.0 * t);

            let rate = if beam > self.idle_glow[x] {
                IDLE_PHOSPHOR_ATTACK
            } else {
                IDLE_PHOSPHOR_DECAY
            };
            self.idle_glow[x] = approach(self.idle_glow[x], beam, dt, rate);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_column(
        &mut self,
        x: usize,
        rows: usize,
        cols: usize,
        mid_y: usize,
        max_half: f32,
        height: f32,
        heat: f32,
        spark: f32,
        peak_height: f32,
        show_peak: bool,
    ) {
        let base_color = heat_to_color(heat, spark);
        let spine_color = heat_to_color((heat + 0.10).min(1.0), spark);

        // Center spine (h = 0) is always a solid LED block.
        self.set_cell(mid_y, x, cols, '█', spine_color);

        match self.config.style {
            BarStyle::Needle => {
                let stride = if max_half >= 6.0 { 3 } else { 2 };
                let bar_rows = height.floor().max(0.0) as usize;
                let tip_frac = height - bar_rows as f32;
                for h in 1..=bar_rows {
                    let frac = h as f32 / max_half.max(1.0);
                    let is_rib = h % stride == 0;
                    let ch = if is_rib { '█' } else { '·' };
                    // Subtle vertical gradient: ribs stay vivid, dots slightly deeper for 3D depth.
                    let row_heat = if is_rib {
                        (heat + 0.04 * (1.0 - frac)).min(1.0)
                    } else {
                        (heat - 0.10 * frac).max(0.0)
                    };
                    let color = heat_to_color(row_heat, if is_rib { spark * 0.7 } else { 0.0 });
                    self.plot_symmetric(mid_y, h, x, rows, cols, ch, ch, color);
                }

                // Soft fractional tip glyph so bar heights glide smoothly between integer rows.
                let mut tip_limit = bar_rows;
                if tip_frac >= 0.35 {
                    let h = bar_rows + 1;
                    let ch = if h % stride == 0 && tip_frac >= 0.72 {
                        '▪'
                    } else {
                        '·'
                    };
                    let tip_color = heat_to_color((heat - 0.12).max(0.0), 0.0);
                    self.plot_symmetric(mid_y, h, x, rows, cols, ch, ch, tip_color);
                    tip_limit = h;
                }

                if self.config.peaks && show_peak && max_half >= 4.0 {
                    let peak_row = peak_height.round() as usize;
                    if peak_row > tip_limit && peak_row >= 2 {
                        let tip_color = heat_to_color((heat + 0.18).min(1.0), 0.35);
                        self.plot_symmetric(mid_y, peak_row, x, rows, cols, '·', '·', tip_color);
                    }
                }
            }
            BarStyle::Bars => {
                let full_rows = height.floor().max(0.0) as usize;
                let frac_tip = height - full_rows as f32;
                for h in 1..=full_rows {
                    let frac = h as f32 / max_half.max(1.0);
                    let row_heat = (heat - 0.12 * frac).max(0.0);
                    let color = heat_to_color(row_heat, spark * (1.0 - frac));
                    self.plot_symmetric(mid_y, h, x, rows, cols, '█', '█', color);
                }
                if frac_tip >= 0.32 {
                    let h = full_rows + 1;
                    // Outward-pointing half-blocks for 2x vertical smoothness.
                    self.plot_symmetric(mid_y, h, x, rows, cols, '▄', '▀', base_color);
                }

                if self.config.peaks && show_peak && max_half >= 4.0 {
                    let tip_limit = if frac_tip >= 0.32 {
                        full_rows + 1
                    } else {
                        full_rows
                    };
                    let peak_row = peak_height.round() as usize;
                    if peak_row > tip_limit && peak_row >= 2 {
                        let tip_color = heat_to_color((heat + 0.22).min(1.0), 0.45);
                        self.plot_symmetric(mid_y, peak_row, x, rows, cols, '·', '·', tip_color);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn plot_symmetric(
        &mut self,
        mid_y: usize,
        h: usize,
        x: usize,
        rows: usize,
        cols: usize,
        upper_ch: char,
        lower_ch: char,
        color: u8,
    ) {
        if mid_y >= h {
            self.set_cell(mid_y - h, x, cols, upper_ch, color);
        }
        if mid_y + h < rows {
            self.set_cell(mid_y + h, x, cols, lower_ch, color);
        }
    }

    #[inline]
    fn set_cell(&mut self, y: usize, x: usize, cols: usize, ch: char, color: u8) {
        if let Some(cell) = self.grid.get_mut(y * cols + x) {
            cell.ch = ch;
            cell.color = color;
        }
    }

    fn encode_sgr(&self, rows: usize, cols: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(rows * (cols * 4 + 16));

        for y in 0..rows {
            if y > 0 {
                out.push(b'\n');
            }
            let row = &self.grid[y * cols..(y + 1) * cols];
            let mut active_color: u8 = 0;

            for cell in row {
                if cell.color == 0 {
                    if active_color != 0 {
                        out.extend_from_slice(RESET.as_bytes());
                        active_color = 0;
                    }
                    out.push(b' ');
                } else {
                    if cell.color != active_color {
                        out.extend_from_slice(self.palette.sgr(cell.color).as_bytes());
                        active_color = cell.color;
                    }
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(cell.ch.encode_utf8(&mut buf).as_bytes());
                }
            }

            if active_color != 0 {
                out.extend_from_slice(RESET.as_bytes());
            }
        }

        out
    }
}

#[inline]
fn approach(current: f32, target: f32, dt: f32, rate: f32) -> f32 {
    let alpha = 1.0 - (-rate * dt).exp();
    current + (target - current) * alpha
}

fn analyze_spectrum(bands: &[f32]) -> (f32, f32, f32, f32) {
    if bands.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let n = bands.len();
    let mut peak: f32 = 0.0;
    let mut sum: f32 = 0.0;
    let bass_end = ((n as f32 * 0.18).ceil() as usize).clamp(1, n);
    let low_end = ((n as f32 * 0.25).ceil() as usize).clamp(1, n);
    let mut bass_sum: f32 = 0.0;
    let mut low_peak: f32 = 0.0;

    for (i, &raw) in bands.iter().enumerate() {
        let v = if raw.is_finite() {
            raw.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if v > peak {
            peak = v;
        }
        sum += v;
        if i < bass_end {
            bass_sum += v;
        }
        if i < low_end && v > low_peak {
            low_peak = v;
        }
    }

    (peak, sum / n as f32, bass_sum / bass_end as f32, low_peak)
}

/// Samples the frequency spectrum smoothly at normalized radial distance u in [0, 1].
/// Uses a gentle perceptual curve + 3-tap smoothing so 64 bands map cleanly across any terminal width.
fn sample_band(bands: &[f32], u: f32) -> f32 {
    let n = bands.len();
    if n == 0 {
        return 0.0;
    }
    if n == 1 {
        return bands[0].clamp(0.0, 1.0);
    }

    let pos = u.clamp(0.0, 1.0).powf(1.12) * (n - 1) as f32;
    let i0 = (pos.floor() as usize).min(n - 1);
    let i1 = (i0 + 1).min(n - 1);
    let frac = pos - i0 as f32;

    let at = |idx: usize| -> f32 {
        let v = bands[idx];
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };

    let center = at(i0) * (1.0 - frac) + at(i1) * frac;
    if n >= 32 {
        let left = at(i0.saturating_sub(1));
        let right = at((i1 + 1).min(n - 1));
        (0.20 * left + 0.60 * center + 0.20 * right).clamp(0.0, 1.0)
    } else {
        center
    }
}

fn small_window_notice(rows: usize, cols: usize) -> Vec<u8> {
    let msg = "Expand Window";
    let mut lines = Vec::with_capacity(rows);
    let mid_y = rows / 2;
    for y in 0..rows {
        if y == mid_y {
            if cols >= msg.len() {
                let pad = (cols - msg.len()) / 2;
                let mut line = String::with_capacity(cols);
                for _ in 0..pad {
                    line.push(' ');
                }
                line.push_str(msg);
                lines.push(line);
            } else {
                lines.push(msg.chars().take(cols).collect());
            }
        } else {
            lines.push(String::new());
        }
    }
    lines.join("\n").into_bytes()
}
