# Manual QA checklist

Automated tests cover the engine and the UI plumbing, but real keyboard
behaviour and application compatibility have to be checked by hand on a
Windows desktop. Work through the list after a release build.

## Basics

- [ ] `rswitcher.exe` starts, the tray icon appears, no console window.
- [ ] Second launch exits immediately (single instance).
- [ ] Tray menu: Settings / Pause / Launch with Windows / Exit, labels in the
      selected language; Launch with Windows shows a checkmark and writes or
      removes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\RustSwitcher`.
- [ ] Settings window opens, all five tabs render in order General | Hotkeys |
      Exceptions | Snippets | About, no overlapping controls.
- [ ] Save writes `%APPDATA%\RustSwitcher\config.toml`; restart keeps values.
- [ ] Changing the interface language and saving reopens the window in the
      new language; tray menu follows on its next opening.

## Automatic corrections (Notepad, browser, messenger)

- [ ] `ghbdtn` + space → `привет ` (no doubled space, previous word intact).
- [ ] `руддщ` + space → `hello `.
- [ ] `ghbdyn` + space → `привет ` (layout + typo).
- [ ] `[jkjlyj` + space → `холодно `.
- [ ] `k.,k.` + space → `люблю `.
- [ ] `hearts of iron` stays unchanged.
- [ ] `крутяк`, `exe`, `ctrl`, `бля`, `ебать` stay unchanged.
- [ ] A long word with two typos is fixed only when the option is enabled
      and the word is long enough.
- [ ] Typing with a trailing comma (`ghbdtn,`) keeps the comma.
- [ ] `.очат` in Russian layout does not trigger the `/очат` snippet.

## CapsLock fix

- [ ] With `fix_caps_lock` enabled: `пРИВЕТ` + space → `Привет ` and CapsLock
      turns off if it was on.
- [ ] With `fix_all_caps` disabled: `ПРИВЕТ` + space stays unchanged.
- [ ] With `fix_all_caps` enabled: `ПРИВЕТ` + space → `Привет ` and CapsLock
      turns off if it was on.
- [ ] Excluded words and snippet triggers are not caps-corrected.

## Snippets

- [ ] Adding `@@ → test@example.com` and typing `@@ ` expands the snippet.
- [ ] `выds` and `/очат` configured in the Snippets tab expand on
      space/enter, including when the layout is switched in the middle of the
      trigger (`/` EN → switch → `очат` RU).
- [ ] A snippet replacement does not switch the OS keyboard layout.
- [ ] A non-matching prefix such as `.` does not trigger `/очат`.
- [ ] Duplicate triggers are ignored when adding; Save persists the list and
      restart keeps it.
- [ ] `Win+Space` / Alt+Shift / Ctrl+Shift while typing a trigger does not insert
      a stray space or clear the unfinished trigger.

## Hotkeys

- [ ] `Pause` translates the last token literally (`kfa` → `лаф`) and
      switches the OS layout; pressing it again translates back.
- [ ] `Ctrl+Pause` translates the fragment after the last punctuation and
      works repeatedly (convert → convert back).
- [ ] `Shift+Pause` translates the whole tracked buffer.
- [ ] On a long buffer (several hundred characters) the system stays
      responsive: mouse moves and other applications keep working.
- [ ] Hotkey capture in settings shows `Ctrl`, then `Ctrl+X`, supports `\`,
      `/` and `Pause`/`VK_CANCEL`; "Clear" empties the field.
- [ ] An empty hotkey field disables that hotkey.
- [ ] Duplicate hotkeys are rejected on save.

## Exceptions

- [ ] A word added to "Слова" is no longer corrected.
- [ ] An application added to "Приложения" is ignored: no replacement and no
      layout switch in it (test with e.g. `notepad.exe`).
- [ ] "Обзор..." adds the chosen `.exe` name in lower case, without
      duplicates.
- [ ] Shift/Ctrl multi-select + "Удалить выбранное" removes all selected
      entries.
- [ ] "Вернуть базовые" restores the built-in list without duplicates.
- [ ] After rejecting a correction (backspace or Ctrl+Z) the word is left
      alone for 10 minutes.

## Known limits to confirm

- [ ] Elevated windows (running as administrator) are not modified.
- [ ] Games with anti-cheat may block hooks or input emulation.
- [ ] Applications that ignore `WM_INPUTLANGCHANGEREQUEST` keep their layout
      even though the text was replaced.
- [ ] No typed text is written to disk and no network connections are made
      (check `config.toml` and a network monitor).
