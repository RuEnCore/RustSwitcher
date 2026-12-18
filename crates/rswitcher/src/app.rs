//! Process wiring: configuration, engine, keyboard hook, message loop.

use std::{
    error::Error,
    sync::{
        atomic::{AtomicU8, Ordering},
        mpsc, Mutex, OnceLock,
    },
    time::Instant,
};

use rswitcher_core::{
    config::Config,
    engine::{Action, Engine},
    keymap::{classify, KeyClass, KeyEvent, Lang},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND},
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VK_CAPITAL, VK_LWIN, VK_RWIN},
        WindowsAndMessaging::{
            DestroyIcon, DestroyWindow, GetForegroundWindow, SetForegroundWindow,
            SetProcessDPIAware, ShowWindow, HICON, KBDLLHOOKSTRUCT, SW_SHOW,
        },
    },
};

use crate::{
    config_io,
    platform::{autostart, focus, hook, icon, inject, layout, modifiers, tray, window},
    ui::settings,
    util::debug_note,
};

struct Focus {
    hwnd: isize,
    own_process: bool,
}

struct App {
    engine: Engine,
    config: Config,
    started: Instant,
    focus: Option<Focus>,
    last_hkl: Option<usize>,
    main_hwnd: isize,
    settings_hwnd: isize,
    icon: isize,
}

static APP: OnceLock<Mutex<App>> = OnceLock::new();

/// Layout we switched to ourselves after a correction; the next HKL change
/// must not look like a manual layout change that resets the buffer.
static OUR_LAYOUT_SWITCH: AtomicU8 = AtomicU8::new(0);

fn lang_code(lang: Lang) -> u8 {
    match lang {
        Lang::En => 1,
        Lang::Ru => 2,
    }
}

/// Starts RustSwitcher and runs until the message loop ends.
pub fn run() -> Result<(), Box<dyn Error>> {
    let Some(_instance) = SingleInstance::acquire()? else {
        // Another instance owns the keyboard hook already.
        return Ok(());
    };

    let (worker, worker_handle) = spawn_worker();
    let _ = WORKER.set(worker);

    let config = config_io::load_or_default();
    let app = App {
        engine: Engine::new(config.clone()),
        config,
        started: Instant::now(),
        focus: None,
        last_hkl: None,
        main_hwnd: 0,
        settings_hwnd: 0,
        icon: 0,
    };
    APP.set(Mutex::new(app))
        .map_err(|_| "application state already initialised")?;

    // Best effort: the manifest may already declare DPI awareness.
    unsafe { SetProcessDPIAware() };

    let icon_handle = icon::load(32).map(|handle| handle as isize).unwrap_or(0);
    let _ = with_app(|app| app.icon = icon_handle);

    let main_hwnd = window::create_main_window(icon_handle)?;
    let _ = with_app(|app| app.main_hwnd = main_hwnd as isize);

    let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
    settings::register_class(hinstance, icon_handle);

    if !tray::add(main_hwnd, icon_handle, "RustSwitcher") {
        debug_note("could not add the tray icon");
    }

    let hook = hook::install()?;
    let foreground_hook = focus::install_foreground_hook();
    window::message_loop();
    focus::uninstall_foreground_hook(foreground_hook);
    hook::uninstall(hook);

    tray::remove(main_hwnd);

    let settings_hwnd = with_app(|app| std::mem::take(&mut app.settings_hwnd)).unwrap_or(0);
    if settings_hwnd != 0 {
        unsafe {
            DestroyWindow(settings_hwnd as HWND);
        }
    }
    unsafe {
        DestroyWindow(main_hwnd);
    }
    if icon_handle != 0 {
        unsafe {
            DestroyIcon(icon_handle as HICON);
        }
    }

    if let Some(worker) = WORKER.get() {
        let _ = worker.send(WorkerCommand::Shutdown);
    }
    let _ = worker_handle.join();
    Ok(())
}

/// Handles one real key-down event from the hook.
///
/// Returns true when the key must be swallowed: the replacement has already
/// re-typed its character.
pub(crate) fn handle_key(kbd: &KBDLLHOOKSTRUCT) -> bool {
    let Some(state) = APP.get() else {
        return false;
    };
    let action = {
        let mut app = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !app.refresh_focus() {
            return false;
        }
        let hkl = layout::foreground_hkl();
        let hkl_value = hkl as usize;
        let lang = layout::lang_of(hkl);
        let Some(lang) = lang else {
            let probe = KeyEvent::plain(kbd.vkCode as u16, Lang::En);
            if classify(&probe) != KeyClass::Modifier {
                // Unsupported layout: the tracked text is no longer trustworthy.
                app.engine.on_soft_reset();
            }
            return false;
        };
        let event = key_event(kbd, lang);
        // Modifier-only events (Alt+Shift, Win+Space, ...) must not reset the
        // buffer; handle the HKL change on the next real character instead.
        if classify(&event) != KeyClass::Modifier {
            if app.last_hkl.is_some_and(|previous| previous != hkl_value) {
                let expected = OUR_LAYOUT_SWITCH.swap(0, Ordering::SeqCst);
                let ours = matches!((expected, lang), (1, Lang::En) | (2, Lang::Ru));
                if !ours {
                    app.engine.on_layout_changed();
                }
            }
            app.last_hkl = Some(hkl_value);
        }
        let now_ms = app.started.elapsed().as_millis() as u64;
        app.engine.on_key(&event, now_ms)
    };
    match action {
        Some(action) => {
            let target = unsafe { GetForegroundWindow() } as isize;
            let Some(worker) = WORKER.get() else {
                reset_engine();
                return false;
            };
            if worker
                .send(WorkerCommand::Replace { action, target })
                .is_ok()
            {
                true
            } else {
                // The worker is gone: do not swallow the key silently.
                reset_engine();
                false
            }
        }
        None => false,
    }
}

/// Handles a keyboard-layout change. The engine keeps the buffer when it is
/// a prefix of a snippet trigger (for example `/` for `/почта`).
pub(crate) fn on_layout_changed() {
    if let Some(state) = APP.get() {
        let mut app = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let hkl = layout::foreground_hkl();
        app.last_hkl = Some(hkl as usize);
        let expected = OUR_LAYOUT_SWITCH.swap(0, Ordering::SeqCst);
        let ours = matches!(
            (expected, layout::lang_of(hkl)),
            (1, Some(Lang::En)) | (2, Some(Lang::Ru))
        );
        if !ours {
            app.engine.on_layout_changed();
        }
    }
}

/// Forgets the tracked text (focus change, foreign injection, failed input).
pub(crate) fn reset_engine() {
    if let Some(state) = APP.get() {
        let mut app = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        app.engine.on_reset();
    }
}

/// Resets tracking unless the tail is still an unfinished snippet trigger.
pub(crate) fn soft_reset_engine() {
    if let Some(state) = APP.get() {
        let mut app = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        app.engine.on_soft_reset();
    }
}

/// Foreground window changed: refresh the active application immediately.
pub(crate) fn on_foreground_changed() {
    if let Some(state) = APP.get() {
        let mut app = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        app.focus = None;
        app.engine.on_focus_changed(None);
        app.refresh_focus();
    }
}

/// Snapshot of the running configuration.
pub fn current_config() -> Config {
    with_app(|app| app.config.clone()).unwrap_or_default()
}

/// Applies settings that were just validated and saved by the UI.
pub fn apply_config(config: Config) {
    let _ = with_app(|app| {
        app.engine.update_config(config.clone());
        app.config = config;
    });
}

pub fn is_paused() -> bool {
    with_app(|app| !app.config.general.enabled).unwrap_or(false)
}

/// Language of the user interface, from the current configuration.
pub fn ui_language() -> crate::i18n::Language {
    crate::i18n::Language::from_tag(&current_config().general.ui_language)
}

/// Toggles the master switch from the tray menu and persists it.
pub fn toggle_pause() {
    let saved = with_app(|app| {
        app.config.general.enabled = !app.config.general.enabled;
        app.engine.update_config(app.config.clone());
        app.config.clone()
    });
    if let Some(config) = saved {
        if let Err(error) = config_io::save(&config) {
            debug_note(&format!("cannot save config: {error}"));
        }
        settings::set_enabled_checkbox(config.general.enabled);
    }
}

/// Whether the tray menu should show autostart as enabled.
pub fn is_autostart_enabled() -> bool {
    autostart::is_enabled()
}

/// Toggles autostart from the tray menu. Registry work happens without
/// holding the `APP` mutex.
pub fn toggle_autostart() {
    let target = !autostart::is_enabled();
    if let Err(error) = autostart::set_enabled(target) {
        debug_note(&format!("cannot update autostart: {error}"));
    }
}

/// Opens the settings window, or brings it to the foreground.
pub fn open_settings() {
    let existing = with_app(|app| app.settings_hwnd).unwrap_or(0);
    if existing != 0 {
        unsafe {
            ShowWindow(existing as HWND, SW_SHOW);
            SetForegroundWindow(existing as HWND);
        }
        return;
    }
    let icon_handle = with_app(|app| app.icon).unwrap_or(0);
    let hwnd = settings::open(icon_handle);
    if !hwnd.is_null() {
        let _ = with_app(|app| app.settings_hwnd = hwnd as isize);
    }
}

pub fn settings_window() -> isize {
    with_app(|app| app.settings_hwnd).unwrap_or(0)
}

pub fn settings_window_destroyed() {
    let _ = with_app(|app| app.settings_hwnd = 0);
}

impl App {
    /// Refreshes the foreground application and returns whether its input
    /// should be processed.
    fn refresh_focus(&mut self) -> bool {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            if self.focus.take().is_some() {
                self.engine.on_focus_changed(None);
            }
            return true;
        }
        if let Some(focus) = &self.focus {
            if focus.hwnd == hwnd as isize {
                return !focus.own_process;
            }
        }
        let info = focus::describe(hwnd);
        self.engine.on_focus_changed(info.exe.as_deref());
        self.focus = Some(Focus {
            hwnd: hwnd as isize,
            own_process: info.own_process,
        });
        !info.own_process
    }
}

fn key_event(kbd: &KBDLLHOOKSTRUCT, lang: Lang) -> KeyEvent {
    let held = modifiers::current();
    let win_down = unsafe {
        (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0
    };
    KeyEvent {
        vk: kbd.vkCode as u16,
        shift: held.shift,
        ctrl: held.ctrl,
        alt: held.alt,
        win: held.win || win_down,
        caps: caps_lock_on(),
        lang,
    }
}

fn caps_lock_on() -> bool {
    unsafe { (GetKeyState(VK_CAPITAL as i32) & 1) != 0 }
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.get().map(|state| {
        let mut app = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        f(&mut app)
    })
}

/// Work item for the injection thread.
enum WorkerCommand {
    Replace { action: Action, target: isize },
    Shutdown,
}

/// Performs replacements off the hook thread.
static WORKER: OnceLock<mpsc::Sender<WorkerCommand>> = OnceLock::new();

/// Starts the thread that performs text replacement and layout switching.
///
/// The low-level keyboard hook must return within a few milliseconds.
/// `SendInput` can wait for the injected input to be processed, so doing it on
/// the hook thread freezes all keyboard and mouse input while a long fragment
/// is replaced. The hook only queues the action and returns immediately.
fn spawn_worker() -> (mpsc::Sender<WorkerCommand>, std::thread::JoinHandle<()>) {
    let (sender, receiver) = mpsc::channel::<WorkerCommand>();
    let handle = std::thread::Builder::new()
        .name("rswitcher-inject".to_string())
        .spawn(move || {
            while let Ok(command) = receiver.recv() {
                match command {
                    WorkerCommand::Replace { action, target } => perform(action, target),
                    WorkerCommand::Shutdown => break,
                }
            }
        })
        .expect("cannot spawn the injection worker");
    (sender, handle)
}

/// Executes one action on the worker thread.
fn perform(action: Action, target: isize) {
    match action {
        Action::Replace {
            backspaces,
            text,
            switch_layout_to,
            release_caps_lock,
        } => {
            if !inject::replace_text(backspaces, &text, release_caps_lock) {
                // The text on screen no longer matches the engine's buffer.
                reset_engine();
                return;
            }
            if let Some(lang) = switch_layout_to {
                // Avoid a redundant (and sometimes slow) layout change.
                if layout::lang_of(layout::foreground_hkl()) != Some(lang) {
                    OUR_LAYOUT_SWITCH.store(lang_code(lang), Ordering::SeqCst);
                    if !layout::switch_foreground(lang, target as HWND) {
                        OUR_LAYOUT_SWITCH.store(0, Ordering::SeqCst);
                    }
                }
            }
        }
    }
}

/// Named mutex that keeps a single RustSwitcher instance per session.
struct SingleInstance(HANDLE);

impl SingleInstance {
    fn acquire() -> Result<Option<Self>, Box<dyn Error>> {
        let name: Vec<u16> = "Local\\RustSwitcher.SingleInstance\0"
            .encode_utf16()
            .collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe { CloseHandle(handle) };
            return Ok(None);
        }
        Ok(Some(Self(handle)))
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
