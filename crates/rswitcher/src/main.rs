//! RustSwitcher binary entry point.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config_io;
mod i18n;
mod ids;
mod platform;
mod ui;
mod util;

fn main() {
    if let Err(error) = app::run() {
        #[cfg(debug_assertions)]
        eprintln!("rswitcher: {error}");
        let _ = error;
        std::process::exit(1);
    }
}
