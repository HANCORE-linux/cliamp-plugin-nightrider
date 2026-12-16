//! Nightrider — K.I.T.T.-inspired center-expanding 64-band spectrum visualizer for cliamp 3.
mod config;
mod engine;
mod palette;
#[cfg(test)]
mod tests;

use cliamp_plugin::{Frame, Reply, Value, call, json, plugin};
use config::Config;
use engine::Engine;
use std::cell::RefCell;

thread_local! {
    static ACTIVE: RefCell<Option<Engine>> = const { RefCell::new(None) };
}

fn handle(method: &str, _params: &Value) -> Reply {
    match method {
        "vis.init" => {
            let cfg = call("config", Value::Null)
                .map(|v| Config::from_value(&v))
                .unwrap_or_default();
            let mut engine = Engine::new(cfg);
            if let Ok(theme) = call("theme.get", Value::Null) {
                engine.update_theme(&theme, 0);
            }
            ACTIVE.set(Some(engine));
            Ok(Value::Null)
        }
        "vis.destroy" => {
            ACTIVE.set(None);
            Ok(Value::Null)
        }
        "command.test" => run_self_test(),
        _ => Ok(Value::Null),
    }
}

fn draw(frame: &Frame) -> Vec<u8> {
    // Diagnostic host supplies no wall clock; fall back to a 60fps synthetic clock.
    let now_ms = call("time", Value::Null)
        .ok()
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| frame.number.saturating_mul(16));

    ACTIVE.with_borrow_mut(|slot| {
        let engine = slot.get_or_insert_with(|| Engine::new(Config::default()));
        if engine.wants_theme_poll(now_ms) {
            if let Ok(theme) = call("theme.get", Value::Null) {
                engine.update_theme(&theme, now_ms);
            } else {
                engine.update_theme(&Value::Null, now_ms);
            }
        }
        engine.render(frame, now_ms)
    })
}

fn run_self_test() -> Reply {
    let mut engine = Engine::new(Config::default());
    let silent = Frame {
        rows: 10,
        cols: 80,
        number: 0,
        bands: vec![0.0; 64],
    };

    // 1. Verify silence settles into idle scanner after delay at normal ~20 FPS ticks.
    let early_quiet = engine.render(&silent, 0);
    for step in 1..=20 {
        let _ = engine.render(&silent, step * 50);
    }
    let idle_a = engine.render(&silent, 1050);
    for step in 22..=28 {
        let _ = engine.render(&silent, step * 50);
    }
    let idle_b = engine.render(&silent, 1450);
    if idle_a.is_empty() || idle_a == idle_b {
        return Err("Nightrider idle scanner did not animate".into());
    }

    // 2. Verify active audio wakes immediately and responds to spectrum.
    let mut loud = Frame {
        rows: 10,
        cols: 80,
        number: 10,
        bands: vec![0.0; 64],
    };
    for (i, b) in loud.bands.iter_mut().enumerate() {
        *b = if i < 24 { 0.92 } else { 0.45 };
    }
    let active = engine.render(&loud, 1500);
    if active == early_quiet || active == idle_b {
        return Err("Nightrider did not respond to audio".into());
    }

    // 3. Verify tiny window fallback and resize handling.
    let tiny = Frame {
        rows: 2,
        cols: 12,
        number: 11,
        bands: vec![0.5; 64],
    };
    let small = engine.render(&tiny, 1550);
    if small.is_empty() {
        return Err("Nightrider returned empty output for small window".into());
    }

    Ok(json!("Nightrider passed silence, idle sweep, audio and resize checks"))
}

plugin!(handle, draw);
