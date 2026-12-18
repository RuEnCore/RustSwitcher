# RustSwitcher

[Русский](README_RU.md) | **English**

[Report a bug / Feedback](https://github.com/RuEnCore/RustSwitcher/issues) (v0.1.0 Beta)

A Windows utility that fixes text while typing in Russian and English: switches words typed in the wrong layout, corrects typos, fixes accidental CapsLock, expands text snippets. Runs offline.

> **Status: v0.1.0 Beta, first public release.**

## Why RustSwitcher

- The executable is about 5 MB. No installer needed.
- Uses about 1 MB of RAM in the background. No window opens, only a tray icon.
- No network, accounts, telemetry or update checks. Input is processed locally.
- Written in Rust and WinAPI. No Electron, Chromium, .NET or other heavy dependencies.
- Typed text is never saved to disk. The engine keeps only the current line buffer in memory.
- FST dictionaries are embedded in the exe and read without loading into the heap.

## Comparison with Punto Switcher

| Point | RustSwitcher | Punto Switcher |
|---|---|---|
| Privacy and network | 100% offline, no network modules | Closed source, analytics |
| Source openness | Open source in Rust | Proprietary binary |
| Size and RAM | About 5 MB single exe, about 1 MB RAM | Tens of MB, heavy installer |
| Typo correction | Up to 2 typos using embedded FST dictionaries | Basic check |
| Snippets | Layout switches inside a trigger are supported, e.g. `/почта` | Tied to one layout |
| Portability | No installation, runs from a single exe | Requires an installer |

## Download

The ready-to-run exe is in the **Releases** section:

1. Open **Releases** on GitHub.
2. Download `RustSwitcher-0.1.0-win64.zip` from the `v0.1.0` release.
3. Extract the archive and run `rswitcher.exe`.
4. The tray icon appears. No installation needed.

Windows 10 or 11 x64 is required. Settings are stored in `%APPDATA%\RustSwitcher\config.toml`.

## Features

### Automatic RU/EN layout switching

The app watches input and detects words typed in the wrong layout:

- `ghbdtn` + Space: `привет`;
- `руддщ` + Space: `hello`;
- `[jkjlyj` + Space: `холодно` (layout symbols are handled);
- `k.,k.` + Space: `люблю`;
- `ghbdtn,` + Space: `привет,` (punctuation is kept).

Decisions use frequency dictionaries and context. A word missing from the dictionary is not changed automatically. Automatic layout switching and switching the OS layout after a correction are toggled separately.

### Typo correction

- One typo: letter substitution, insertion, deletion or adjacent transposition.
- Two typos: search over the embedded FST dictionaries. Enabled with `two_edit_correction`; by default words from 7 characters are checked.
- The threshold depends on word length. Short and ambiguous words are left alone.
- If a correction is undone with Backspace or Ctrl+Z, the original word goes to the ignore list for 10 minutes.

### Accidental CapsLock

- `пРИВЕТ` becomes `Привет`, `hELLO` becomes `Hello`. Enabled by default.
- A separate option `fix_all_caps` (off by default) fixes fully uppercase words: `ПРИВЕТ` becomes `Привет`.
- If CapsLock is on, the app turns it off via `SendInput` with `VK_CAPITAL`.
- Exceptions and snippet triggers are not changed.

### Text snippets

- The **Snippets** tab edits «trigger → text» pairs.
- A snippet fires after its trigger and Space or Enter.
- Triggers can be multilingual: `/почта`, `выds`. You can type part in one layout, switch the layout and finish the rest in the other. An unfinished trigger is not dropped.
- Snippets are checked before automatic layout switching and typo correction. The trigger itself is not translated.
- The OS layout is not changed when a snippet fires.

### Hotkeys

| Hotkey | Action |
|---|---|
| `Pause` | Literal layout translation of the last word; press again to translate back |
| `Ctrl+Pause` | Translation of the fragment after the last sentence punctuation mark |
| `Shift+Pause` | Translation of the whole tracked buffer |

Hotkeys can be reassigned in settings or disabled by clearing the field. They only do literal layout translation. Fuzzy typo correction is not run.

### Exceptions

- **Words**: words and abbreviations that are never corrected. A base list is included.
- **Applications**: exclusions by the foreground executable name. A file can be picked with **Browse...**.
- Lists support adding, removing and bulk removal.

### Start with Windows

The tray menu has a **«Launch with Windows»** item with a checkmark. It adds or removes the current `rswitcher.exe` path under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` as `RustSwitcher`. No administrator rights needed.

### Tray and settings

- WinAPI settings window. DPI-aware, with Russian and English UI.
- Tabs: **General**, **Hotkeys**, **Exceptions**, **Snippets**, **About**.
- Tray menu: **Settings**, **Pause**, **Launch with Windows**, **Exit**.
- A second instance exits immediately on launch.

## Screenshots

| General | Snippets |
|---|---|
| ![General](docs/screenshots/main.png) | ![Snippets](docs/screenshots/snippets.png) |

| Hotkeys | Exceptions |
|---|---|
| ![Hotkeys](docs/screenshots/hotkeys.png) | ![Exceptions](docs/screenshots/exceptions.png) |

| About |
|---|
| ![About](docs/screenshots/about.png) |

## Configuration

Settings are stored in `%APPDATA%\RustSwitcher\config.toml` and applied live after pressing Save or toggling Pause in the tray.

```toml
version = 1

[general]
enabled = true
auto_switch = true
auto_fix_typos = true
switch_layout = true
two_edit_correction = true
two_edit_min_len = 7
fix_caps_lock = true      # пРИВЕТ -> Привет
fix_all_caps = false      # ПРИВЕТ -> Привет
ui_language = "ru"        # "ru" | "en"

[hotkeys]
fix_last_word = "Pause"
fix_fragment = "Ctrl+Pause"
switch_buffer = "Shift+Pause"

[exceptions]
words = ["хз", "exe", "ctrl", "..."]   # base list by default
apps = ["game.exe"]

[[snippets.items]]
trigger = "/почта"
replacement = "user@example.com"
```

## Limitations

- Only US QWERTY and Russian ЙЦУКЕН are supported.
- Input is not injected into elevated windows (UIPI). The UAC desktop is unreachable.
- Game anti-cheat may block hooks and input emulation.
- Text is reconstructed from keystrokes. Foreign injected input or a mouse caret move resets the buffer. An unfinished snippet trigger prefix is kept.
- Some apps ignore `WM_INPUTLANGCHANGEREQUEST` when switching the OS layout.
- For games with a launcher, add the game exe itself to exclusions.

## Building

Requires stable Rust on Windows x64.

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release
```

The binary is written to `target\release\rswitcher.exe`. The comctl32 v6 manifest and icon are embedded into the exe by `build.rs`. No external manifest file is needed.

Workspace layout:

- `crates/rswitcher-core`: logic without WinAPI. Layouts, buffer, FST dictionaries, config and decision engine, covered by unit tests.
- `crates/rswitcher`: Windows binary. Keyboard hook, input injection worker, tray, autostart and settings window.

Architecture notes are in [docs/architecture.md](docs/architecture.md), the manual checklist is in [docs/QA.md](docs/QA.md).

Dictionaries are regenerated by a script. Network is needed on first run:

```powershell
powershell -ExecutionPolicy Bypass -File tools\build-dictionaries.ps1
```

The compiled `data/dictionaries/*.fst` files are in the repository. Source text corpora are not in git. The icon is generated by `tools\make-icon.ps1`.

## Report a bug / Feedback

The project is in active beta (v0.1.0 Beta). If you found a bug or have a suggestion, open an issue on the [Issues](https://github.com/RuEnCore/RustSwitcher/issues) tab.

There is a bug report template. It asks for the Windows version (10 or 11), the app or game, steps to reproduce, expected behavior and actual behavior.

## Privacy

RustSwitcher makes no network requests, uses no telemetry and never writes typed text to disk. `config.toml` stores only settings, exceptions and snippets.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
