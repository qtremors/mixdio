// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Tremors and contributors

//! Which system this is, for reports about problems.

/// The name and version of the system, as its own settings show them.
#[cfg(not(windows))]
pub fn system() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|release| pretty_name(&release))
        .unwrap_or_else(|| std::env::consts::OS.to_owned())
}

#[cfg(not(windows))]
fn pretty_name(release: &str) -> Option<String> {
    let name = release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))?;
    let name = name.trim().trim_matches(['"', '\'']);
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(windows)]
pub fn system() -> String {
    let build = version_value("CurrentBuildNumber").unwrap_or_default();
    // Windows 11 still calls itself Windows 10 here.
    let name = if build.parse::<u32>().is_ok_and(|build| build >= 22_000) {
        "Windows 11"
    } else {
        "Windows 10"
    };
    match version_value("DisplayVersion") {
        Some(version) => format!("{name} {version} (build {build})"),
        None => format!("{name} (build {build})"),
    }
}

#[cfg(windows)]
fn version_value(name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let name = wide(name);
    let mut text = [0_u16; 64];
    let mut size = u32::try_from(size_of_val(&text)).ok()?;
    // SAFETY: both names end with a zero, and `size` is the room in `text`.
    let failed = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    let end = text.iter().position(|unit| *unit == 0)?;
    (failed == 0 && end > 0).then(|| String::from_utf16_lossy(&text[..end]))
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    #[cfg(not(windows))]
    #[test]
    fn the_name_of_a_distribution_is_read_from_its_release_file() {
        let name = super::pretty_name;
        let release = "ID=example\nPRETTY_NAME=\"Example Linux 12 (sid)\"\nVERSION_ID=12\n";
        assert_eq!(name(release).as_deref(), Some("Example Linux 12 (sid)"));
        assert_eq!(name("PRETTY_NAME=Plain\n").as_deref(), Some("Plain"));
        assert_eq!(name("PRETTY_NAME=\"\"\n"), None);
        assert_eq!(name("ID=example\n"), None);
    }

    #[test]
    fn this_system_has_a_name() {
        assert!(!super::system().is_empty());
    }
}
