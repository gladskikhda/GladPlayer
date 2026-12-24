[Русский](faq.md) | **English**

# Frequently Asked Questions (FAQ) — GladPlayer

Back to [README](../README.en.md) · [Shortcuts](hotkeys.en.md)

---

### macOS: "GladPlayer is damaged" or "Developer cannot be verified"
Apple code signing and notarization are not yet configured and are currently in the backlog. To open an unsigned `.app`:
1. Right-click `GladPlayer.app` → **Open** → confirm in the dialog.
2. Or remove the quarantine attribute in Terminal:
   ```bash
   xattr -dr com.apple.quarantine /Applications/GladPlayer.app
   ```

### Windows: SmartScreen warning
A Windows signing certificate is available; release `.exe`/`.msi` signing will be done later on Windows. If you run an unsigned local or test build, SmartScreen may warn you — click **More info → Run anyway**.

### Linux: What is required for AppImage or `.deb`?
- Minimum glibc: `2.31` (Ubuntu 20.04+).
- Audio: ALSA (`libasound2`), PipeWire, or PulseAudio.
- Graphics: Vulkan or OpenGL ES (`mesa-vulkan-drivers` or `libgl1-mesa-dri`).
- If running AppImage without FUSE, pass `--appimage-extract-and-run`.
- On Wayland, applications cannot control window positions due to the protocol; the playlist window size is still saved.

### Why is the config directory named `Slate`?
`Slate` was the project's early working name. The directory name is kept for backward compatibility with existing configs:
- Windows: `%APPDATA%\Slate\`
- macOS: `~/Library/Application Support/Slate/`
- Linux: `$XDG_CONFIG_HOME/slate/` (usually `~/.config/slate/`)

### Is there a portable mode?
Yes. Create an empty `portable.marker` file next to the `gladplayer-app` executable. The player will store `config.toml`, `session.json`, and `eq_presets.json` in `./data/` alongside the binary.

### How do I reset all settings and the playlist?
Close the player and delete `config.toml`, `session.json` (and optionally `eq_presets.json`) from your config directory (or from `./data/` in portable mode).

### Which audio formats are supported?
`MP3`, `FLAC` (native and Ogg), `Ogg Vorbis` (`ogg`, `oga`), `Opus`, `WAV`, `AAC / M4A`. `WavPack`, `APE`, and `DSD` are not supported.

### Why does a track say `no file` or `unsupported`?
- **`no file`** — the file was moved, deleted, or lacks read permission.
- **`unsupported`** — corrupted file or format outside the supported list.
The player keeps running and skips to the next playable track. User media files are always opened **read-only**.

### Where did the Minimize and Maximize buttons go on Playlist, Equalizer, and Help?
This is intentional in `1.0.0`: child windows are toggled from the main Player window (or with `E`, `L`, `F1`). Only the Player window keeps a Minimize button — minimizing it hides all open child windows, and clicking the Dock or taskbar icon restores them all together.

### How do I reduce CPU usage (e.g., on battery power)?
Open **Help & Settings** (`F1` or `?`) → **Settings** tab → enable **Energy saving**. The spectrum display becomes static (0 FPS).

### How do I enable verbose logs for troubleshooting?
Launch the player from a terminal with `RUST_LOG`:
```bash
RUST_LOG=debug gladplayer-app
```

### Does GladPlayer connect to the internet?
No. It is completely local: no accounts, no streaming, no scrobbling, no auto-updates, and no telemetry.

### I see the "Failed to save the session state" banner
Check write permissions and free disk space in your config directory (or `./data/` in portable mode). Audio playback continues normally.
