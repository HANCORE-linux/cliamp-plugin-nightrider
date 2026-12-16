# cliamp-plugin-nightrider

A K.I.T.T.-style spectrum visualizer for [cliamp](https://cliamp.stream). Discrete bars bloom symmetrically from the centre and react to the **whole** 64-band audio spectrum, with an intensity-based glow gradient and peak-hold dots. When audio goes quiet it smoothly transitions into an idle "Knight Rider" scanner with a phosphor afterglow trail gliding left and right while it waits for the music.

![nightrider](showcase/preview.png)
![nightrider](showcase/preview2.png)

## Install

```bash
cliamp plugins install HANCORE-linux/cliamp-plugin-nightrider
```

Start `cliamp` and select **Nightrider** via `cliamp --visualizer Nightrider` or press `v` to cycle visualizers (`V` for full screen).

```bash
cliamp plugins remove nightrider
```

> **cliamp 2.5 users:** `nightrider.lua` remains in the repository root for backward compatibility with cliamp 2.5. cliamp 3 loads `nightrider.wasm`.

## Permissions

**None.** Nightrider uses only implicit plugin config (`config`), active theme colors (`theme.get`), and the wall clock (`time`) for FPS-independent animation.

## Settings

Configure Nightrider interactively in cliamp 3:

```bash
cliamp setup nightrider
```

Or add a `[plugins.nightrider]` section to `~/.config/cliamp/config.toml`:

| Setting | Choices | Default | Description |
| :--- | :--- | :--- | :--- |
| **`palette`** | `theme`, `kitt`, `ember`, `cyber` | `theme` | Color gradient (`theme`: follows active cliamp & terminal themes live, `kitt`: crimson LEDs, `ember`: charcoal-amber-red, `cyber`: electric cyan). |
| **`style`** | `needle`, `bars` | `needle` | `needle`: signature segmented `█`/`·` ribs. `bars`: solid K.I.T.T. voice-box bars with half-block tips. |
| **`reactivity`** | `balanced`, `punchy`, `broad` | `balanced` | How aggressively the horizontal width opens with audio energy. |
| **`idle`** | `on`, `off` | `on` | Run the phosphor Knight Rider scanner sweep when audio is quiet. |
| **`speed`** | `slow`, `normal`, `fast` | `normal` | Pace of the idle scanner sweep (time-paced and FPS-independent). |
| **`peaks`** | `on`, `off` | `on` | Show subtle trailing peak-hold dots above and below active bars. |

## How it works

While audio plays, Nightrider reads cliamp 3's 64-band spectrum (`"bands": 64`) and renders a centre-expanding voice-box visualizer: whole-spectrum energy drives the horizontal bloom with smooth attack/decay physics, while each discrete column follows its own frequency slice with subtle transient emphasis on the central spine.

When audio drops below the silence threshold, Nightrider fades smoothly into a time-paced K.I.T.T. scanner whose directional phosphor comet tail bounces gently between edges. Audio returning immediately wakes it back into the live spectrum.

Output uses UTF-8 SGR escapes with no background color so the terminal and player theme background remain transparent across cliamp 3.0.0+.

## Building from source

Requires Rust with the `wasm32-unknown-unknown` target and cliamp 3:

```bash
rustup target add wasm32-unknown-unknown
cargo test
cliamp plugins build .
cliamp plugins check ./nightrider.wasm
cliamp plugins test ./nightrider.wasm
```

## License

MIT — see [LICENSE](LICENSE).
