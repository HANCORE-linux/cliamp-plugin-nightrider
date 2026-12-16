use crate::config::{BarStyle, Config, PaletteKind, Reactivity};
use crate::engine::Engine;
use cliamp_plugin::{Frame, json};

fn make_frame(rows: usize, cols: usize, level: f32) -> Frame {
    Frame {
        rows,
        cols,
        number: 0,
        bands: vec![level; 64],
    }
}

#[test]
fn responds_to_audio_and_keeps_exact_row_count() {
    let mut engine = Engine::new(Config::default());
    let quiet = engine.render(&make_frame(11, 80, 0.0), 0);
    let loud = engine.render(&make_frame(11, 80, 0.85), 32);

    assert_ne!(quiet, loud);
    let text = String::from_utf8(loud).expect("valid utf-8");
    assert_eq!(text.lines().count(), 11);
    assert!(text.contains('█'));
    assert!(text.contains('·'));
    // Must never emit background SGR codes so terminal/theme background stays transparent.
    assert!(!text.contains("\x1b[48;"));
    assert!(!text.contains(";48;"));
}

#[test]
fn idle_scanner_activates_and_sweeps_over_time() {
    let mut engine = Engine::new(Config::default());
    let silent = make_frame(9, 60, 0.0);

    // Step across the idle threshold (~650ms) and fade-in at ~20 FPS.
    for step in 0..22 {
        let _ = engine.render(&silent, step * 50);
    }
    let a = engine.render(&silent, 1150);
    for step in 24..=30 {
        let _ = engine.render(&silent, step * 50);
    }
    let b = engine.render(&silent, 1550);
    for step in 32..=38 {
        let _ = engine.render(&silent, step * 50);
    }
    let c = engine.render(&silent, 1950);

    let text_a = String::from_utf8(a.clone()).unwrap();
    assert!(text_a.contains('█'), "idle sweep should draw visible bars");
    assert_ne!(a, b, "idle sweep should move over time");
    assert_ne!(b, c, "idle sweep should continue moving");
}

#[test]
fn idle_off_stays_quiet_in_silence() {
    let cfg = Config::from_value(&json!({"idle": "off"}));
    let mut engine = Engine::new(cfg);
    let silent = make_frame(9, 60, 0.0);

    for step in 0..30 {
        let _ = engine.render(&silent, step * 60);
    }
    let out = String::from_utf8(engine.render(&silent, 2000)).unwrap();
    assert!(!out.contains('█'));
}

#[test]
fn compact_and_fullscreen_and_resize_never_panic() {
    let mut engine = Engine::new(Config::default());
    for (rows, cols) in [
        (0, 0),
        (1, 5),
        (2, 12),
        (5, 80),  // compact player bar
        (7, 100), // standard player bar
        (35, 160), // fullscreen V mode
        (6, 40),  // shrink back down
    ] {
        let out = engine.render(&make_frame(rows, cols, 0.75), 100 + rows as u64 * 20);
        let text = String::from_utf8(out).expect("valid utf-8");
        if rows > 0 && cols > 0 {
            assert_eq!(text.split('\n').count(), rows);
        }
    }
}

#[test]
fn all_palettes_styles_and_reactivities_render_cleanly() {
    for palette in ["kitt", "ember", "theme", "cyber"] {
        for style in ["needle", "bars"] {
            for reactivity in ["balanced", "punchy", "broad"] {
                let cfg = Config::from_value(&json!({
                    "palette": palette,
                    "style": style,
                    "reactivity": reactivity,
                    "speed": "fast",
                    "peaks": "on"
                }));
                let mut engine = Engine::new(cfg);
                let mut f = make_frame(15, 90, 0.0);
                for (i, b) in f.bands.iter_mut().enumerate() {
                    *b = ((64 - i) as f32 / 64.0) * 0.9;
                }
                let out = engine.render(&f, 16);
                let text = String::from_utf8(out).unwrap();
                assert!(text.contains('█'));
                assert!(!text.contains("\x1b[48;"));
            }
        }
    }
}

#[test]
fn config_parsing_defaults_and_overrides() {
    let def = Config::from_value(&json!({}));
    assert_eq!(def.palette, PaletteKind::Theme);
    assert_eq!(def.style, BarStyle::Needle);
    assert_eq!(def.reactivity, Reactivity::Balanced);
    assert!(def.idle);
    assert!(def.peaks);

    let custom = Config::from_value(&json!({
        "palette": "kitt",
        "style": "bars",
        "reactivity": "punchy",
        "idle": "off",
        "speed": "slow",
        "peaks": "off"
    }));
    assert_eq!(custom.palette, PaletteKind::Kitt);
    assert_eq!(custom.style, BarStyle::Bars);
    assert_eq!(custom.reactivity, Reactivity::Punchy);
    assert!(!custom.idle);
    assert!(!custom.peaks);
    assert!(custom.sweep_secs > 1.5);
}

#[test]
fn live_cliamp_theme_switches_colors_and_falls_back_to_ansi() {
    let mut engine = Engine::new(Config::default());
    let f = make_frame(11, 80, 0.85);

    // 1. Default terminal theme (empty hex strings) -> uses 16-color ANSI SGR.
    engine.update_theme(
        &json!({
            "Name": "Default - Terminal colors",
            "BG": "", "Accent": "", "BrightFG": "", "FG": "",
            "Green": "", "Yellow": "", "Red": ""
        }),
        0,
    );
    let default_out = String::from_utf8(engine.render(&f, 16)).unwrap();
    assert!(!default_out.contains("\x1b[38;2;"));

    // 2. Switch live to Tokyo Night -> emits TrueColor SGR from Tokyo Night hex colors.
    engine.update_theme(
        &json!({
            "Name": "Tokyo Night",
            "BG": "#1a1b26",
            "Accent": "#7aa2f7",
            "BrightFG": "#cfc9c2",
            "FG": "#848cb8",
            "Green": "#9ece6a",
            "Yellow": "#e0af68",
            "Red": "#f7768e"
        }),
        400,
    );
    let tokyo_out = String::from_utf8(engine.render(&f, 416)).unwrap();
    assert!(tokyo_out.contains("\x1b[38;2;"));
    assert_ne!(default_out, tokyo_out);

    // 3. Switch live to Catppuccin Latte (light theme) -> colors change again.
    engine.update_theme(
        &json!({
            "Name": "Catppuccin Latte",
            "BG": "#eff1f5",
            "Accent": "#1a5cc8",
            "BrightFG": "#4c4f69",
            "FG": "#686b80",
            "Green": "#287a16",
            "Yellow": "#956400",
            "Red": "#d20f39"
        }),
        800,
    );
    let latte_out = String::from_utf8(engine.render(&f, 816)).unwrap();
    assert!(latte_out.contains("\x1b[38;2;"));
    assert_ne!(tokyo_out, latte_out);
}
