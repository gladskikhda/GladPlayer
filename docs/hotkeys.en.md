[Русский](hotkeys.md) | **English**

# Keyboard Shortcuts & Controls — GladPlayer

Back to [README](../README.en.md) · [FAQ](faq.en.md)

On macOS, use `⌘` (`Cmd`) instead of `Ctrl`, and `⇧` instead of `Shift`.

## Global Shortcuts

Active whenever any GladPlayer window is focused (unless a text input field has focus).

| Keys (Windows / Linux) | Keys (macOS) | Action |
|---|---|---|
| `Space` | `Space` | Play / pause |
| `Ctrl+→` / `Ctrl+←` | `⌘+→` / `⌘+←` | Next / previous track |
| `→` / `←` | `→` / `←` | Seek `±5 s` (`±1 s` inside the playlist window) |
| `↑` / `↓` | `↑` / `↓` | Volume `±2 %` (outside playlist and focused EQ band) |
| `M` | `M` | Mute / unmute |
| `E` | `E` | Show / hide Equalizer |
| `L` | `L` | Show / hide Playlist |
| `Ctrl+O` | `⌘+O` | Open files (native OS dialog) |
| `Ctrl+Shift+O` | `⌘+⇧+O` | Open folder (native OS dialog) |
| `Ctrl+F` | `⌘+F` | Show playlist and focus the search box |
| `Ctrl+T` | `⌘+T` | Toggle theme (dark ↔ light) |
| `F1` | `F1` | Toggle Help & Settings window |
| `Esc` | `Esc` | Close menu, dialog, tooltip, or clear search |

## Playlist Window

| Key / Action | Description |
|---|---|
| `↑` / `↓` | Select previous / next row |
| `PageUp` / `PageDown` | Scroll one page up / down |
| `Home` / `End` | Jump to first / last row |
| `Enter` or double-click | Play the selected track |
| `Ctrl+A` / `⌘+A` | Select all visible tracks |
| `Ctrl+Z` / `⌘+Z` | Undo last operation (up to 50 steps) |
| `Delete` | Remove selected tracks from the playlist |
| `Ctrl` + click / `⌘` + click | Toggle selection for an individual row |
| `Shift` + click | Select a contiguous range of rows |
| Drag rows | Reorder tracks in the playlist |
| Drag from Explorer / Finder | Add files or folders (at the end or between rows) |
| Right-click on a row | Context menu (Play, Play next, Show in folder, Properties, Copy path, Remove, Clear playlist) |

## Player Window Mouse Controls

| Control | Action |
|---|---|
| Seek bar | Click or drag to seek; mouse wheel steps `±5 s` |
| Volume track | Click or drag to set volume; mouse wheel steps `±2 %` (unmutes) |
| Speaker icon | Toggle Mute |
| EQ / Playlist / `?` buttons | Show / hide the corresponding window |

## Equalizer Window

| Control / Action | Description |
|---|---|
| Drag slider | Adjust gain (`±20 dB`) |
| Mouse wheel / `↑` `↓` when focused | Fine-tune band in `0.1 dB` steps |
| Double-click a band | Reset band to `0 dB` |

## Windows & Layout

| Action | Description |
|---|---|
| Drag title bar | Moves the window together with any snapped windows |
| `Alt` + drag | Detach the window from the snapped group and move independently |
| Minimize button (Player only) | Minimizes Player and hides all open child windows; clicking the Dock / taskbar icon restores the group |

## OS Media Keys

Hardware `Play/Pause`, `Next`, `Previous` keys and system media overlays work out of the box:

- **Linux:** `MPRIS` (`org.mpris.MediaPlayer2`) — GNOME, KDE, and compatible desktops.
- **Windows:** `SMTC` (System Media Transport Controls).
- **macOS:** `MPNowPlayingInfoCenter` and `MPRemoteCommandCenter`.
