# Architecture

RustSwitcher is a single lightweight background process with a clean
separation between platform-independent text logic and the Windows
integration. It is 100% offline and uses only Rust and WinAPI (no web runtime,
no telemetry).

```
crates/
├─ rswitcher-core/   pure Rust: no WinAPI, fully unit-tested
│  ├─ keymap.rs      VK/layout tables, RU↔EN translation, key classification
│  ├─ buffer.rs      bounded reconstruction of the typed line
│  ├─ dictionary.rs  embedded fst dictionaries, typo and two-edit search
│  ├─ defaults.rs    built-in word exceptions
│  ├─ ignore.rs      TTL list for rejected corrections
│  ├─ config.rs      serde configuration model, hotkey parsing, snippets
│  └─ engine.rs      decision engine: events in, actions out
└─ rswitcher/        Windows binary
   ├─ build.rs       COFF .rsrc generator: RT_MANIFEST, RT_ICON, RT_GROUP_ICON
   ├─ app.rs         process wiring, state, worker thread, HKL tracking
   ├─ config_io.rs   %APPDATA% reading/writing
   ├─ i18n.rs        RU/EN interface strings
   ├─ platform/      hook, inject, modifiers, layout, focus, icon, tray,
   │                 window, autostart
   └─ ui/            native 5-tab Win32 settings window
```

## Event flow

```
WH_KEYBOARD_LL callback (hook thread)
  └─ filter injected events ──► app::handle_key
        ├─ refresh foreground application (exclusions)
        ├─ compare foreground HKL (soft reset on layout change)
        ├─ Engine::on_key  (bounded work, no I/O)
        └─ Action? ──► mpsc queue ──► injection worker thread
                                        ├─ SendInput (one batch, optional CapsLock tap)
                                        └─ WM_INPUTLANGCHANGEREQUEST (once)
```

The hook callback never calls `SendInput` or switches the layout itself.
Both can wait for the injected input to be processed, which would block the
whole input pipeline and freeze keyboard and mouse. The worker owns all
injection; the hook returns immediately.

The hidden main window also handles `WM_INPUTLANGCHANGE`, forwarding it to
`app::on_layout_changed()`. `App` tracks the last foreground `HKL`, and
`Engine` tracks the last event `Lang`, so a manual layout switch is noticed on
the next real key even if the hidden window receives no message.

## Recursion guard

Injected events carry `MAGIC` in `dwExtraInfo`, and an `INJECTING` flag is set
while `SendInput` runs. The hook ignores both, so its own output can never be
reinterpreted as user input. The key-down that triggered a replacement is
swallowed (together with its key-up), and the replacement re-types its
character.

The injection worker performs each action as one `SendInput` batch: release
held modifiers, optionally tap `VK_CAPITAL` to turn CapsLock off, send all
backspaces, type all UTF-16 units, restore modifiers.

## Tracked text

The line buffer is reconstructed from key events (512 characters max). It
tracks separators, backspace, Ctrl+Backspace, navigation and pastes.

Reset paths use `Engine::on_soft_reset()`: if the trailing non-whitespace chunk
(or trimmed buffer) is a case-insensitive prefix of a configured snippet
trigger, the buffer is preserved (only language context and undo state are
cleared); otherwise tracking is cleared. This applies to layout changes
(`WM_INPUTLANGCHANGE` / HKL changes), focus changes, foreign injected input,
mouse clicks via raw input, and unsupported layouts. Layout-switch modifier
keys (`Shift`, `Ctrl`, `Alt`, `LWin`, `RWin`, and `Space` with Win held) are
classified as `KeyClass::Modifier` and never clear the buffer. Layout switches
initiated by RustSwitcher itself are marked so they do not reset the buffer.

Tokens include layout-dependent symbols such as `[`, `]`, `,`, `.`, `;`,
`'`, `` ` `` and `/`: they are punctuation in one layout and letters in the
other, so `[jkjlyj` becomes `холодно`. Trailing punctuation is split off only
when the whole token is not recognised. `trailing_chunk()` is the wider
non-whitespace run used for snippets, so leading symbols stay in the trigger.

## Snippets and CapsLock

- Configuration has `snippets.items = [{ trigger, replacement }]` (serde
  `default` for backward compatibility). On Space or Enter, the full trailing
  chunk is matched case-insensitively against triggers before layout
  translation and typo correction. A match produces `Action::Replace` with
  `switch_layout_to: None`; triggers are never auto-translated or added to
  exceptions. Multilingual triggers such as `/почта` and `выds` work because
  unfinished prefixes survive layout switches.
- CapsLock inversion runs after exceptions/ignore and the snippet-trigger
  guard, before layout translation. `fix_caps_lock` (default `true`) fixes
  words where the first letter is lowercase and the rest uppercase
  (`пРИВЕТ` → `Привет`); `fix_all_caps` (default `false`) also fixes fully
  uppercase words (`ПРИВЕТ` → `Привет`). Words are at least two letters long,
  title-cased, and keep the layout (`switch_layout_to: None`). If CapsLock was
  on, `Action::Replace.release_caps_lock` is set and the worker taps
  `VK_CAPITAL`.

## Decision order

Snippet matching happens first on Space/Enter, then per token:

1. snippet-trigger guard (never auto-translate a trigger);
2. word exceptions (`config.exceptions.words`) and the TTL ignore list;
3. CapsLock inversion (`fix_caps_lock` / `fix_all_caps`);
4. validity in the current layout;
5. layout translation (QWERTY ↔ ЙЦУКЕН) with rank and context checks;
6. one-edit dictionary candidates (substitution, insertion, deletion,
   adjacent transposition), length-dependent rank threshold;
7. two-edit search, only for long words, a very common candidate and a clear
   margin over the runner-up.

Hotkeys (`Pause`, `Ctrl+Pause`, `Shift+Pause`) perform a **literal** layout
translation of the last token, fragment or whole buffer and never run fuzzy
dictionary correction.

## Tray, settings and autostart

The tray menu offers Settings, Pause, Launch with Windows (checkmark driven by
the registry) and Exit. Autostart adds/removes the current `rswitcher.exe`
path under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value
`RustSwitcher` using `windows-sys` Registry APIs; no `APP` mutex is held during
registry work.

The native settings window has five tabs — General, Hotkeys, Exceptions,
Snippets, About — localised in RU/EN and DPI-scaled from `LOGPIXELSX`. The
Snippets tab edits a `trigger → replacement` list with two input fields and
Add/Remove buttons.

## Resources

`build.rs` generates an AMD64 COFF object with one `.rsrc` section in pure
Rust (no `rc.exe`/`windres`): `RT_MANIFEST` (id 1), one `RT_ICON` per ICO image
(ids `1..N`) and `RT_GROUP_ICON` (id 1), language `0x0409`. Each data entry's
`OffsetToData` carries an `IMAGE_REL_AMD64_ADDR32NB` relocation against the
section symbol so the linker supplies the RVA at link time. The executable is
therefore self-contained.

## Dictionaries

`data/dictionaries/{ru,en}.fst` are embedded `fst::Map`s (word → frequency
rank), read zero-copy from the executable image. Sources and licenses are in
`data/dictionaries/SOURCES.md`; regenerate with
`tools/build-dictionaries.ps1`.

## Threading

- UI thread: message loop, tray window, keyboard hook, WinEvent hook.
- Injection worker: `SendInput` and layout switching, fed by an `mpsc`
  channel.
- No async runtime, no timers, no network.
