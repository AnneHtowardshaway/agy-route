//! Windows 开机自动启动管理（当前用户 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`）。
//! 直接调用 Win32 `advapi32` 原生注册表 API，零 UAC 弹窗、零外部进程闪窗，默认以 `--minimized` 静默驻留托盘。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub const AUTOSTART_VALUE_NAME: &str = "agy-route";
#[cfg(windows)]
const LEGACY_AUTOSTART_VALUE_NAMES: &[&str] = &["agy-switch", "ag-switch"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutostartStatus {
    pub enabled: bool,
    pub command: Option<String>,
    pub expected_command: String,
    pub path_matches: bool,
}

/// 定位用于开机自启的无黑框 GUI 主程序路径（若由 `agy-route-cli.exe` 调用则自动指向同目录 `agy-route.exe`）。
pub fn resolve_gui_executable() -> Result<PathBuf> {
    let current = std::env::current_exe().context("获取当前可执行文件路径失败")?;
    Ok(resolve_gui_executable_from(&current))
}

pub fn resolve_gui_executable_from(current: &Path) -> PathBuf {
    if current
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.eq_ignore_ascii_case("agy-route-cli.exe") || s.eq_ignore_ascii_case("agy-switch-cli.exe"))
        .unwrap_or(false)
    {
        let sibling = current.with_file_name("agy-route.exe");
        if sibling.exists() {
            return sibling;
        }
    }
    current.to_path_buf()
}

/// 构造写入注册表的命令行：带引号的路径 + `--minimized` 静默驻留托盘。
pub fn format_autostart_command(exe_path: &Path) -> String {
    format!("\"{}\" --minimized", exe_path.display())
}

#[cfg(windows)]
mod win_reg {
    use super::*;

    type Hkey = isize;
    const HKEY_CURRENT_USER: Hkey = -2147483647_isize; // 0x80000001
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_SET_VALUE: u32 = 0x0000_0002;
    const REG_SZ: u32 = 1;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: Hkey,
            sub_key: *const u16,
            options: u32,
            sam_desired: u32,
            phk_result: *mut Hkey,
        ) -> i32;
        fn RegCreateKeyExW(
            hkey: Hkey,
            sub_key: *const u16,
            reserved: u32,
            class: *const u16,
            options: u32,
            sam_desired: u32,
            security_attributes: *const std::ffi::c_void,
            phk_result: *mut Hkey,
            disposition: *mut u32,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: Hkey,
            value_name: *const u16,
            reserved: *mut u32,
            reg_type: *mut u32,
            data: *mut u8,
            cb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: Hkey,
            value_name: *const u16,
            reserved: u32,
            reg_type: u32,
            data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegDeleteValueW(hkey: Hkey, value_name: *const u16) -> i32;
        fn RegCloseKey(hkey: Hkey) -> i32;
    }

    const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn read_named_run_value(hkey: Hkey, value_name: &str) -> Option<String> {
        let name = to_wide(value_name);
        let mut reg_type: u32 = 0;
        let mut cb_data: u32 = 0;
        let rc1 = unsafe {
            RegQueryValueExW(
                hkey,
                name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                std::ptr::null_mut(),
                &mut cb_data,
            )
        };
        if rc1 != ERROR_SUCCESS || cb_data == 0 {
            return None;
        }
        let mut buf = vec![0u8; cb_data as usize];
        let rc2 = unsafe {
            RegQueryValueExW(
                hkey,
                name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr(),
                &mut cb_data,
            )
        };
        if rc2 != ERROR_SUCCESS {
            return None;
        }
        let u16s: Vec<u16> = buf[..cb_data as usize]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&w| w != 0)
            .collect();
        let val = String::from_utf16_lossy(&u16s).trim().to_string();
        if val.is_empty() { None } else { Some(val) }
    }

    pub fn read_run_value() -> Option<String> {
        let subkey = to_wide(RUN_SUBKEY);
        let mut hkey: Hkey = 0;
        let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let mut found = read_named_run_value(hkey, AUTOSTART_VALUE_NAME);
        if found.is_none() {
            for legacy in LEGACY_AUTOSTART_VALUE_NAMES {
                if let Some(v) = read_named_run_value(hkey, legacy) {
                    found = Some(v);
                    break;
                }
            }
        }
        unsafe { RegCloseKey(hkey) };
        found
    }

    pub fn write_run_value(cmd: &str) -> Result<()> {
        let subkey = to_wide(RUN_SUBKEY);
        let name = to_wide(AUTOSTART_VALUE_NAME);
        let val = to_wide(cmd);
        let mut hkey: Hkey = 0;
        let mut disp: u32 = 0;
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut hkey,
                &mut disp,
            )
        };
        if rc != ERROR_SUCCESS {
            anyhow::bail!("打开 Windows 开机自启注册表项失败 (Win32 error {rc})");
        }
        let byte_len = (val.len() * 2) as u32;
        let rc_set = unsafe {
            RegSetValueExW(
                hkey,
                name.as_ptr(),
                0,
                REG_SZ,
                val.as_ptr() as *const u8,
                byte_len,
            )
        };
        // 清理旧名称 agy-switch / ag-switch 的自启项，避免新旧双开
        for legacy in LEGACY_AUTOSTART_VALUE_NAMES {
            let legacy_name = to_wide(legacy);
            let _ = unsafe { RegDeleteValueW(hkey, legacy_name.as_ptr()) };
        }
        unsafe { RegCloseKey(hkey) };
        if rc_set != ERROR_SUCCESS {
            anyhow::bail!("写入开机自启注册表值失败 (Win32 error {rc_set})");
        }
        Ok(())
    }

    pub fn delete_run_value() -> Result<()> {
        let subkey = to_wide(RUN_SUBKEY);
        let name = to_wide(AUTOSTART_VALUE_NAME);
        let mut hkey: Hkey = 0;
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if rc == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if rc != ERROR_SUCCESS {
            anyhow::bail!("打开 Windows 开机自启注册表项失败 (Win32 error {rc})");
        }
        let rc_del = unsafe { RegDeleteValueW(hkey, name.as_ptr()) };
        for legacy in LEGACY_AUTOSTART_VALUE_NAMES {
            let legacy_name = to_wide(legacy);
            let _ = unsafe { RegDeleteValueW(hkey, legacy_name.as_ptr()) };
        }
        unsafe { RegCloseKey(hkey) };
        if rc_del != ERROR_SUCCESS && rc_del != ERROR_FILE_NOT_FOUND {
            anyhow::bail!("删除开机自启注册表值失败 (Win32 error {rc_del})");
        }
        Ok(())
    }
}

pub fn autostart_status() -> AutostartStatus {
    let expected = resolve_gui_executable()
        .map(|p| format_autostart_command(&p))
        .unwrap_or_default();
    #[cfg(windows)]
    {
        let existing = win_reg::read_run_value();
        let enabled = existing.is_some();
        let path_matches = existing
            .as_deref()
            .map(|c| c.eq_ignore_ascii_case(&expected))
            .unwrap_or(false);
        AutostartStatus {
            enabled,
            command: existing,
            expected_command: expected,
            path_matches,
        }
    }
    #[cfg(not(windows))]
    {
        AutostartStatus {
            enabled: false,
            command: None,
            expected_command: expected,
            path_matches: false,
        }
    }
}

pub fn is_autostart_enabled() -> bool {
    autostart_status().enabled
}

/// 便携目录迁移自愈：若已开启开机自启且旧注册表路径与当前 exe 不一致，则自动刷新为当前路径。
pub fn heal_autostart_if_enabled() -> bool {
    let st = autostart_status();
    if st.enabled && !st.path_matches {
        if set_autostart(true).is_ok() {
            tracing::info!(
                new_cmd = %st.expected_command,
                "healed stale Windows autostart path after portable move"
            );
            return true;
        }
    }
    false
}

pub fn set_autostart(enabled: bool) -> Result<AutostartStatus> {
    #[cfg(windows)]
    {
        if enabled {
            let exe = resolve_gui_executable()?;
            let cmd = format_autostart_command(&exe);
            win_reg::write_run_value(&cmd)?;
        } else {
            win_reg::delete_run_value()?;
        }
        Ok(autostart_status())
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        anyhow::bail!("仅支持 Windows 开机自启")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_command_quotes_path_and_passes_minimized() {
        let cmd = format_autostart_command(Path::new(r"C:\Tools\agy-route\agy-route.exe"));
        assert_eq!(
            cmd,
            r#""C:\Tools\agy-route\agy-route.exe" --minimized"#
        );
    }
}
