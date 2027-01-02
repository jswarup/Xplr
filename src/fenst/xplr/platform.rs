// platform.rs ----------------------------------------------------------------------------------------------------
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

// OS-specific roots, opening, drives, saved preferences and file manager integration.

// Real locations are absolute. Only the Windows drive overview has no filesystem path.
pub fn root() -> PathBuf {
    if cfg!(windows) {
        PathBuf::new()
    } else {
        PathBuf::from("/")
    }
}

pub fn is_pc(path: &Path) -> bool {
    cfg!(windows) && path.as_os_str().is_empty()
}

#[cfg(windows)]
pub fn same_folder_spelling(a: &Path, b: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};

    // Compare only the component below the shared parent, or the drive root.
    let name = |p: &Path| {
        p.file_name()
            .unwrap_or(p.as_os_str())
            .encode_wide()
            .collect::<Vec<_>>()
    };
    let (a, b) = (name(a), name(b));
    // Both buffers remain valid for the supplied lengths in UTF-16 code units.
    unsafe {
        CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1)
            == CSTR_EQUAL
    }
}

pub fn drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        // GetLogicalDrives takes no arguments and returns a bitmask of assigned letters.
        let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        (b'A'..=b'Z')
            .filter(|c| mask & (1 << (c - b'A')) != 0)
            .map(|c| PathBuf::from(format!("{}:\\", c as char)))
            .collect()
    }
    #[cfg(not(windows))]
    Vec::new()
}

pub fn drive_kind(path: &Path) -> &'static str {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let root: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // GetDriveTypeW borrows this NUL-terminated drive root for the call.
        match unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) } {
            2 => "Removable drive",
            3 => "Local disk",
            4 => "Network drive",
            5 => "Optical drive",
            6 => "RAM disk",
            _ => "Drive",
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        "Drive"
    }
}

pub fn terminal(folder: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let system =
            std::env::var_os("SystemRoot").ok_or_else(|| io::Error::other("Missing SystemRoot"))?;
        Command::new(PathBuf::from(system).join(r"System32\cmd.exe"))
            .arg("/D")
            .creation_flags(0x00000010) // CREATE_NEW_CONSOLE
            .current_dir(folder)
            .spawn()?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .args(["-a", "Terminal"])
            .arg(folder)
            .spawn()?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for program in [
            "x-terminal-emulator",
            "gnome-terminal",
            "konsole",
            "xfce4-terminal",
            "kitty",
            "alacritty",
            "xterm",
        ] {
            if Command::new(program).current_dir(folder).spawn().is_ok() {
                return Ok(());
            }
        }
        Err(io::Error::other("Could not start a terminal emulator."))
    }
}

pub fn preference_path(name: &str) -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("Xplr").join(name))
}

pub fn preference(name: &str) -> String {
    preference_path(name)
        .and_then(|path| fs::read_to_string(path).ok())
        .unwrap_or_default()
}

pub fn save_preference(name: &str, value: &str) -> io::Result<()> {
    let path =
        preference_path(name).ok_or_else(|| io::Error::other("Settings folder unavailable"))?;
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, value)
}

// Read Explorer's defaults once at startup. Only Xplr's own settings are writable.
#[cfg(windows)]
fn explorer_flag(name: &str, enabled: u32) -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let name: Vec<_> = name.encode_utf16().chain([0]).collect();
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // Both strings are nul-terminated. The API can write at most one DWORD into value.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows_sys::w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            std::ptr::from_mut(&mut value).cast(),
            &mut size,
        )
    };
    result == 0 && value == enabled
}

// Other platforms keep the desktop app's original visibility and spacing defaults.
#[cfg(not(windows))]
fn explorer_flag(_: &str, _: u32) -> bool {
    false
}

// Explicit local choices take precedence over the system defaults.
pub fn browse_flag(name: &str) -> bool {
    match preference(name).trim() {
        "on" => true,
        "off" => false,
        _ => match name {
            "compact" => explorer_flag("UseCompactMode", 1),
            "hidden" => explorer_flag("Hidden", 1),
            "extensions" => !explorer_flag("HideFileExt", 1),
            _ => false,
        },
    }
}

pub fn classic() -> bool {
    preference("appearance") == "10"
}
pub fn save_style(classic: bool) -> io::Result<()> {
    save_preference("appearance", if classic { "10" } else { "11" })
}
pub fn quick_access() -> bool {
    preference("quick-access") != "off"
}
pub fn save_quick_access(enabled: bool) -> io::Result<()> {
    save_preference("quick-access", if enabled { "on" } else { "off" })
}
pub fn icon_theme() -> String {
    preference("file-icon-theme")
}
pub fn save_icon_theme(id: &str) -> io::Result<()> {
    save_preference("file-icon-theme", id)
}

//-------------------------------------------------------------------------------------------------
