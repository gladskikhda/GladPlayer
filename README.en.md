[Русский](README.md) | **English**

# GladPlayer — Desktop Audio Player

A lightweight local music player inspired by Winamp 2.x: compact, independent
windows — **Player**, **Playlist**, **Equalizer**, and **Help & Settings** —
with a clean modern flat UI, no skins, and no decorative bloat.

| | |
|---|---|
| Version | `1.0.0` |
| Stack | Rust, `eframe` / `egui` (`wgpu`), `cpal`, `symphonia`, `lofty` |
| Platforms | Windows 10 21H2+, macOS 12+, Linux (X11 and Wayland, glibc 2.31+) |
| License | `GPL-3.0-or-later` |
| User docs | [Shortcuts](docs/hotkeys.en.md) · [FAQ](docs/faq.en.md) |

---

## Features in v1.0.0

### Player window (`420 × 250`)
- **Cover art & metadata:** embedded album art (or the player logo when unavailable; never flickers between tracks), title, artist, album (replaced by dropout count or error message when relevant), and technical readout (`CODEC, sample rate, bitrate, channels`).
- **Spectrum analyzer:** 48-bar FFT display (30 fps), rendered directly on the window surface; completely disabled in energy-saving mode.
- **Seek bar:** click, drag, or scroll wheel (±5 s).
- **Transport:** `Shuffle`, `Repeat` (`Off` / `All` / `One`), previous, `Play/Pause`, `Stop`, next.
- **Volume:** click, drag, or scroll wheel (±2 %); click the speaker icon to toggle `Mute`.
- **Window toggles:** quick buttons for **Equalizer**, **Playlist**, and **Help & Settings** (`?`).
- **Minimize behavior:** only the main Player window has a Minimize button; minimizing it hides all open child windows, and clicking the Dock or taskbar icon restores them together.

### Equalizer window (`420 × 190`)
- **10 bands** (`60 Hz … 16 kHz`, `±20 dB`) plus **Preamp**, `0.1 dB` step, click-free toggling.
- **`ON`**, **`AUTO`**, and **`RESET`** controls.
- **8 built-in presets:** `Flat`, `Rock`, `Pop`, `Jazz`, `Classical`, `Vocal`, `Bass Boost`, `Treble Boost`.
- **Custom presets:** Save as… and Delete preset (stored in `eq_presets.json`).
- **Controls:** drag sliders, mouse wheel, arrow keys when focused, double-click a band to reset to `0 dB`.

### Playlist window (resizable, min `320 × 200`)
- **Virtualized rendering:** smoothly handles large libraries (50,000+ tracks) by drawing only visible rows.
- **Two-line rows:** `Artist — Title` with track number and duration aligned on the same baseline, album on the second line; currently playing track is bold.
- **Import:** `+` menu (`Files…` / `Folder…` via native OS dialogs), `Ctrl+O` / `Ctrl+Shift+O`, and drag&drop of files or folders (including drop insertion between rows). While scanning, the `+` button turns into Cancel.
- **Search:** footer filter with `120 ms` debounce and case/diacritics normalization; `Esc` clears it.
- **Editing:** multi-select (`Ctrl` / `Shift` / `Ctrl+A`), drag-to-reorder, remove (`Delete`), and **50-step Undo** (`Ctrl+Z`).
- **Context menu (right-click):** Play, Play next, Show in folder, Properties, Copy path, Remove, Clear playlist.
- **Playlist files:** M3U read/write; background tag reading without blocking the UI.

### Help & Settings window (`360 × 460`, `F1` or `?` button)
- **Shortcuts tab:** grouped reference of all keyboard shortcuts.
- **Settings tab:** instant switching of language (`RU` / `EN`), theme (`Light` / `Dark` / `System`), and **energy saving** mode without restarting.

### OS integration
- **Media keys:** `MPRIS` (Linux GNOME/KDE), `SMTC` (Windows), `MPNowPlayingInfoCenter` + `MPRemoteCommandCenter` (macOS).
- **Magnetic window snapping:** windows snap to each other and screen edges (`8 px`); hold `Alt` to detach a window. (On Wayland, window positions are not managed by the OS — playlist size is still saved.)
- **Session persistence:** playlist, order, active track, position, volume, EQ state, and window geometry survive restarts.
- **Offline-only:** zero network calls, zero accounts, zero telemetry.

---

## Supported Formats

`MP3` · `FLAC` · `Ogg Vorbis` (`ogg`, `oga`) · `Opus` · `WAV` · `AAC / M4A`

File extensions are matched case-insensitively.

---

## Quick Start & Command Line

```bash
gladplayer-app ~/Music/album/track.flac           # clear playlist and play this file
gladplayer-app --append ~/Music/album/track.flac  # append file to the current playlist
gladplayer-app -- --odd-name.mp3                  # everything after "--" is treated as paths
```

### Configuration directory

| OS | Path |
|---|---|
| Windows | `%APPDATA%\Slate\` |
| macOS | `~/Library/Application Support/Slate/` |
| Linux | `$XDG_CONFIG_HOME/slate/` (usually `~/.config/slate/`) |
| Portable mode | `./data/` next to the executable when `portable.marker` exists |

Files: `config.toml` (settings and window geometry), `session.json` (playlist and playback position), `eq_presets.json` (custom EQ presets).

### Environment variables

| Variable | Purpose |
|---|---|
| `SLATE_THEME=dark\|light` | Force dark or light theme, overriding config |
| `RUST_LOG=info\|debug\|trace` | Log verbosity on stderr (default `info`) |
| `SLATE_AUDIO_NULL=1\|realtime` | Run without an audio device (for tests/CI) |
| `SLATE_STARTUP_REPORT=<path>` | Record cold-start timing for `xtask bench-start` |

---

## Release Code Signing

- **Windows:** a signing certificate is available; `.exe` and `.msi` signing will be done later on Windows (`packaging/windows/package.ps1`).
- **macOS:** Apple signing and notarization are not yet available and are deferred to the backlog. See the [FAQ](docs/faq.en.md) for opening an unsigned app on macOS.
- **Linux:** `SHA256SUMS` are published for `.AppImage` and `.deb`.

---

## Building from Source

Rust is required (`rust-toolchain.toml` selects the pinned version via `rustup`).

- **Windows:** Visual Studio Build Tools 2022 (C++). Release builds link the CRT statically (`RUSTFLAGS='-C target-feature=+crt-static'`), so no VC++ Redistributable is required.
- **macOS:** Xcode Command Line Tools. For universal builds: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
- **Linux:** `libasound2-dev libxkbcommon-dev libwayland-dev libx11-dev` (runtime only needs ALSA and a Vulkan/OpenGL ES driver).

```bash
git clone https://github.com/gladskikhda/GladPlayer.git
cd GladPlayer
cargo build --release -p gladplayer-app
cargo run --release -p gladplayer-app
```

Build native release packages (`.msi`/`.zip`, `.dmg`/`.app`, `.AppImage`/`.deb`):

```bash
cargo run -p xtask -- package --no-sign
```

See [`packaging/README.md`](packaging/README.md) for packaging details and signing variables.

---

## Development

```bash
cargo fmt --all --check                 # formatting
cargo clippy --workspace -- -D warnings # lints
cargo test --workspace                  # test suite
cargo run -p xtask -- lint-tokens       # theme token check (INV-1)
cargo run -p xtask -- lint-i18n         # ru/en parity & no hardcoded UI text (INV-9)
cargo run -p xtask -- plan-check        # plan/code sync check
```

Internal specifications (in Russian): [`AGENTS.md`](AGENTS.md) · [`docs/00-product.md`](docs/00-product.md) · [`docs/01-design-system.md`](docs/01-design-system.md) · [`docs/02-ui-spec.md`](docs/02-ui-spec.md) · [`docs/03-architecture.md`](docs/03-architecture.md) · [`docs/04-audio.md`](docs/04-audio.md) · [`docs/05-playlist.md`](docs/05-playlist.md) · [`docs/06-persistence.md`](docs/06-persistence.md) · [`docs/07-platform.md`](docs/07-platform.md) · [`docs/08-quality.md`](docs/08-quality.md) · [`docs/09-roadmap.md`](docs/09-roadmap.md) · [`docs/adr/`](docs/adr/).
