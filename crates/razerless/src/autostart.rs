//! "Start at login", without extra dependencies.
//! Windows: HKCU\...\Run value via reg.exe. Linux: an XDG autostart .desktop file.

use std::path::PathBuf;
#[cfg(windows)]
use std::process::Command;

pub const LABEL: &str = if cfg!(windows) {
    "Start with Windows"
} else {
    "Start at login"
};

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE: &str = "razerless";

fn exe() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

#[cfg(windows)]
fn quiet(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(windows)]
pub fn is_enabled() -> bool {
    quiet(Command::new("reg").args(["query", RUN_KEY, "/v", VALUE]))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn set(enabled: bool) -> std::io::Result<()> {
    let status = if enabled {
        let exe = exe().ok_or_else(|| std::io::Error::other("cannot find own path"))?;
        let data = format!("\"{}\"", exe.display());
        quiet(Command::new("reg").args([
            "add", RUN_KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &data, "/f",
        ]))
        .status()?
    } else {
        quiet(Command::new("reg").args(["delete", RUN_KEY, "/v", VALUE, "/f"])).status()?
    };
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("reg.exe failed"))
    }
}

#[cfg(not(windows))]
fn desktop_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("autostart").join("razerless.desktop"))
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    desktop_file().is_some_and(|p| p.exists())
}

#[cfg(not(windows))]
pub fn set(enabled: bool) -> std::io::Result<()> {
    let path = desktop_file().ok_or_else(|| std::io::Error::other("no config dir"))?;
    if enabled {
        let exe = exe().ok_or_else(|| std::io::Error::other("cannot find own path"))?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(
            &path,
            format!(
                "[Desktop Entry]\nType=Application\nName=razerless\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            ),
        )
    } else if path.exists() {
        std::fs::remove_file(path)
    } else {
        Ok(())
    }
}

/// Open a file with the system's default application.
pub fn open_in_editor(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        // notepad always exists and handles .toml fine; avoids "pick an app" prompts.
        Command::new("notepad.exe").arg(path).spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
    }
}
