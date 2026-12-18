//! Reading and writing `%APPDATA%\RustSwitcher\config.toml`.

use std::path::PathBuf;

use rswitcher_core::config::Config;

use crate::util::debug_note;

/// Location of the user configuration file.
pub fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata)
            .join("RustSwitcher")
            .join("config.toml")
    })
}

/// Loads the configuration, falling back to defaults when the file does not
/// exist or cannot be parsed.
pub fn load_or_default() -> Config {
    let Some(path) = config_path() else {
        return Config::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Config::default();
    };
    match toml::from_str(&text) {
        Ok(config) => config,
        Err(error) => {
            debug_note(&format!("invalid config {}: {error}", path.display()));
            Config::default()
        }
    }
}

/// Writes the configuration back to disk, creating the directory if needed.
pub fn save(config: &Config) -> std::io::Result<()> {
    let Some(path) = config_path() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "APPDATA is not set",
        ));
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text =
        toml::to_string_pretty(config).map_err(|error| std::io::Error::other(error.to_string()))?;
    let temporary = path.with_extension("toml.tmp");
    std::fs::write(&temporary, text)?;
    if std::fs::rename(&temporary, &path).is_err() {
        // Windows does not replace an existing file on rename.
        let _ = std::fs::remove_file(&path);
        std::fs::rename(&temporary, &path)?;
    }
    Ok(())
}
