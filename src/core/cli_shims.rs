use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::core::models::{AccountRecord, CliShimStatus};

/// 规范化并校验终端短别名（留空表示清除；非空仅允许 1..=16 位 `[a-z0-9_]`）。
pub fn normalize_cli_alias(raw: &str) -> Result<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() > 16 {
        bail!("终端短别名过长（最多 16 字符）");
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        bail!("终端短别名仅支持英文字母、数字和下划线（如 a、b、1、work）");
    }
    if trimmed == "next" {
        bail!("`next` 为顺位接力保留命令（用于 `agyr next -c`），请更换其他短别名");
    }
    Ok(trimmed)
}

/// Shim 存放目录：`<data_dir>/shims`。
pub fn shims_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("shims")
}

/// 定位当前部署配套的 CLI 可执行文件（优先同目录 `agy-route-cli.exe`，回退当前 exe）。
pub fn resolve_cli_binary_path() -> Result<PathBuf> {
    let cur = std::env::current_exe().context("获取当前可执行文件路径失败")?;
    let is_cli = cur
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("agy-route-cli.exe"));
    if is_cli {
        return Ok(cur);
    }
    let sibling = cur.with_file_name("agy-route-cli.exe");
    if sibling.exists() {
        return Ok(sibling);
    }
    Ok(cur)
}

fn render_cmd_shim(cli_exe: &Path, alias: Option<&str>) -> String {
    // 批处理双引号内仍展开 %，必须转义为 %%
    let exe = cli_exe.display().to_string().replace('%', "%%");
    match alias {
        Some(a) if !a.is_empty() => format!(
            "@echo off\r\n\"{exe}\" run-agy --alias {a} %*\r\nexit /b %ERRORLEVEL%\r\n"
        ),
        _ => format!("@echo off\r\n\"{exe}\" run-agy %*\r\nexit /b %ERRORLEVEL%\r\n"),
    }
}

fn render_direct_cli_shim(cli_exe: &Path) -> String {
    let exe = cli_exe.display().to_string().replace('%', "%%");
    format!("@echo off\r\n\"{exe}\" %*\r\nexit /b %ERRORLEVEL%\r\n")
}

fn is_managed_shim_filename(name_lower: &str) -> bool {
    name_lower == "agyr.cmd"
        || name_lower == "agys.cmd"
        || name_lower == "agy.cmd"
        || name_lower == "agy-route-cli.cmd"
        || name_lower == "agy-switch-cli.cmd"
        || (name_lower.starts_with("agyr-") && name_lower.ends_with(".cmd"))
        || (name_lower.starts_with("agys-") && name_lower.ends_with(".cmd"))
        || (name_lower.starts_with("agy-") && name_lower.ends_with(".cmd"))
}

/// 在 `<data_dir>/shims` 下按当前账号别名与 `override_agy` 开关全量同步 `.cmd` 启动器。
pub fn sync_cli_shims(
    data_dir: &Path,
    accounts: &[AccountRecord],
    override_agy: bool,
) -> Result<Vec<String>> {
    let cli_exe = resolve_cli_binary_path()?;
    sync_cli_shims_with_exe(data_dir, &cli_exe, accounts, override_agy)
}

pub fn sync_cli_shims_with_exe(
    data_dir: &Path,
    cli_exe: &Path,
    accounts: &[AccountRecord],
    override_agy: bool,
) -> Result<Vec<String>> {
    let dir = shims_dir(data_dir);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("创建 shims 目录失败: {}", dir.display()))?;

    // 先清理旧的受管 shim，确保删除/改名别名后不留残余
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if is_managed_shim_filename(&fname) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    let mut generated = Vec::new();
    std::fs::write(dir.join("agyr.cmd"), render_cmd_shim(cli_exe, None))
        .with_context(|| "写入 agyr.cmd 失败")?;
    generated.push("agyr".to_string());
    std::fs::write(
        dir.join("agy-route-cli.cmd"),
        render_direct_cli_shim(cli_exe),
    )
    .with_context(|| "写入 agy-route-cli.cmd 失败")?;
    generated.push("agy-route-cli".to_string());

    let mut write_one = |stem: &str, alias: Option<&str>| -> Result<()> {
        let content = render_cmd_shim(cli_exe, alias);
        std::fs::write(dir.join(format!("{stem}.cmd")), content)
            .with_context(|| format!("写入 {stem}.cmd 失败"))?;
        generated.push(stem.to_string());
        Ok(())
    };
    let mut aliases: Vec<String> = accounts
        .iter()
        .filter_map(|a| normalize_cli_alias(&a.cli_alias).ok())
        .filter(|a| !a.is_empty())
        .collect();
    aliases.sort();
    aliases.dedup();

    for alias in &aliases {
        write_one(&format!("agyr-{alias}"), Some(alias))?;
    }

    if override_agy {
        write_one("agy", None)?;
        for alias in &aliases {
            write_one(&format!("agy-{alias}"), Some(alias))?;
        }
    }

    Ok(generated)
}

/// 若已安装 `agyr.cmd`（或旧版 `agys.cmd`），则静默刷新全部 shim（别名变更 / 开关切换 / 改名升级 / 便携目录移动自愈）。
pub fn sync_cli_shims_if_installed(
    data_dir: &Path,
    accounts: &[AccountRecord],
    override_agy: bool,
) {
    let dir = shims_dir(data_dir);
    if dir.join("agyr.cmd").exists() || dir.join("agys.cmd").exists() {
        let _ = sync_cli_shims(data_dir, accounts, override_agy);
    }
}

/// 一键安装 `agyr`（及可选 `agy` 托管）并将 `<data_dir>\shims` 置入用户 `PATH` 前列。
pub fn install_cli_shims(
    data_dir: &Path,
    accounts: &[AccountRecord],
    override_agy: bool,
) -> Result<CliShimStatus> {
    let _ = sync_cli_shims(data_dir, accounts, override_agy)?;
    ensure_user_path_contains(&shims_dir(data_dir), true)?;
    Ok(inspect_cli_shim_status(data_dir, override_agy))
}

/// 一键卸载全部终端 shim 并从用户 `PATH` 移除 `<data_dir>\shims`。
pub fn uninstall_cli_shims(data_dir: &Path) -> Result<CliShimStatus> {
    let dir = shims_dir(data_dir);
    if dir.exists() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if is_managed_shim_filename(&fname) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    ensure_user_path_contains(&dir, false)?;
    Ok(inspect_cli_shim_status(data_dir, false))
}

/// 探查当前 `agyr` 终端启动器安装状态、已生成命令及是否存在旧版 10808 PowerShell Profile 冲突。
pub fn inspect_cli_shim_status(data_dir: &Path, override_agy: bool) -> CliShimStatus {
    let dir = shims_dir(data_dir);
    let mut cmds = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if is_managed_shim_filename(&fname) {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    cmds.push(stem.to_string());
                }
            }
        }
    }
    cmds.sort_by(|a, b| {
        let rank = |s: &str| -> u8 {
            if s == "agyr" {
                0
            } else if s == "agy-route-cli" {
                1
            } else if s.starts_with("agyr-") {
                2
            } else if s == "agy" {
                3
            } else {
                4
            }
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });

    let has_agyr = dir.join("agyr.cmd").exists();
    let in_path = user_path_contains(&dir);
    let has_agy_override = dir.join("agy.cmd").exists();

    CliShimStatus {
        installed: has_agyr && in_path,
        override_agy: has_agy_override || (has_agyr && override_agy),
        shims_dir: dir.display().to_string(),
        generated_commands: cmds,
        legacy_ps_profile_conflict: detect_legacy_ps_profile_agy_wrapper()
            .map(|p| p.display().to_string()),
    }
}

fn normalize_path_key(raw: &str) -> String {
    raw.trim()
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase()
}

#[cfg(windows)]
mod win_env_path {
    use anyhow::{Result, bail};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    type Hkey = isize;
    const HKEY_CURRENT_USER: Hkey = -2147483647_isize; // 0x80000001
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_SET_VALUE: u32 = 0x0000_0002;
    const REG_SZ: u32 = 1;
    pub const REG_EXPAND_SZ: u32 = 2;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const HWND_BROADCAST: isize = 0xffff;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const SMTO_ABORTIFHUNG: u32 = 0x0002;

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
        fn RegCloseKey(hkey: Hkey) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendMessageTimeoutW(
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
            fu_flags: u32,
            u_timeout: u32,
            lpdw_result: *mut usize,
        ) -> isize;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    /// 以 UTF-16 原生读取 `HKCU\Environment\Path`（不展开 `%VAR%`、无 GBK 乱码），返回 `(raw_value, reg_type)`。
    /// 仅当键值本身不存在（`ERROR_FILE_NOT_FOUND`）时返回空串，其余错误严格报错，绝不静默清空用户 PATH。
    pub fn read_raw_user_path() -> Result<(String, u32)> {
        let sub_key = to_wide("Environment");
        let val_name = to_wide("Path");
        let mut hkey: Hkey = 0;
        let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub_key.as_ptr(), 0, KEY_READ, &mut hkey) };
        if rc == ERROR_FILE_NOT_FOUND {
            return Ok((String::new(), REG_EXPAND_SZ));
        }
        if rc != ERROR_SUCCESS {
            bail!("打开 HKCU\\Environment 注册表失败 (code={rc})");
        }

        let mut reg_type: u32 = 0;
        let mut cb_data: u32 = 0;
        let rc1 = unsafe {
            RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                ptr::null_mut(),
                &mut reg_type,
                ptr::null_mut(),
                &mut cb_data,
            )
        };
        if rc1 == ERROR_FILE_NOT_FOUND {
            unsafe {
                RegCloseKey(hkey);
            }
            return Ok((String::new(), REG_EXPAND_SZ));
        }
        if rc1 != ERROR_SUCCESS {
            unsafe {
                RegCloseKey(hkey);
            }
            bail!("查询 HKCU\\Environment\\Path 长度失败 (code={rc1})");
        }
        if reg_type != REG_SZ && reg_type != REG_EXPAND_SZ {
            unsafe {
                RegCloseKey(hkey);
            }
            bail!("HKCU\\Environment\\Path 注册表类型异常 (type={reg_type})，拒绝覆盖");
        }
        if cb_data == 0 {
            unsafe {
                RegCloseKey(hkey);
            }
            return Ok((String::new(), reg_type));
        }

        let mut buf = vec![0u8; cb_data as usize];
        let rc2 = unsafe {
            RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr(),
                &mut cb_data,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
        if rc2 != ERROR_SUCCESS {
            bail!("读取 HKCU\\Environment\\Path 失败 (code={rc2})");
        }
        buf.truncate(cb_data as usize);
        let mut u16s: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        while u16s.last() == Some(&0) {
            u16s.pop();
        }
        Ok((String::from_utf16_lossy(&u16s), reg_type))
    }

    pub fn write_raw_user_path(value: &str, orig_type: u32) -> Result<()> {
        let sub_key = to_wide("Environment");
        let val_name = to_wide("Path");
        let mut hkey: Hkey = 0;
        let mut disp: u32 = 0;
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                sub_key.as_ptr(),
                0,
                ptr::null(),
                0,
                KEY_SET_VALUE,
                ptr::null(),
                &mut hkey,
                &mut disp,
            )
        };
        if rc != ERROR_SUCCESS {
            bail!("打开 HKCU\\Environment 写入权限失败 (code={rc})");
        }

        let target_type = if orig_type == REG_EXPAND_SZ || value.contains('%') {
            REG_EXPAND_SZ
        } else if orig_type == REG_SZ {
            REG_SZ
        } else {
            REG_EXPAND_SZ
        };
        let wide = to_wide(value);
        let bytes: Vec<u8> = wide.iter().flat_map(|u| u.to_le_bytes()).collect();
        let rc_set = unsafe {
            RegSetValueExW(
                hkey,
                val_name.as_ptr(),
                0,
                target_type,
                bytes.as_ptr(),
                bytes.len() as u32,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
        if rc_set != ERROR_SUCCESS {
            bail!("写入 HKCU\\Environment\\Path 失败 (code={rc_set})");
        }

        let env_wide = to_wide("Environment");
        let mut result: usize = 0;
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                env_wide.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                1000,
                &mut result,
            );
        }
        Ok(())
    }
}

#[cfg(windows)]
fn read_windows_user_path() -> Option<String> {
    win_env_path::read_raw_user_path().ok().map(|(v, _)| v)
}

#[cfg(not(windows))]
fn read_windows_user_path() -> Option<String> {
    std::env::var("PATH").ok()
}

fn user_path_contains(dir: &Path) -> bool {
    let target = normalize_path_key(&dir.to_string_lossy());
    if target.is_empty() {
        return false;
    }
    let Some(raw) = read_windows_user_path() else {
        return false;
    };
    raw.split(';')
        .any(|seg| normalize_path_key(seg) == target)
}

#[cfg(windows)]
fn ensure_user_path_contains(dir: &Path, add: bool) -> Result<()> {
    let dir_str = dir.to_string_lossy().to_string();
    let target_key = normalize_path_key(&dir_str);
    // 严格读取当前原始 User PATH；读取失败直接报错中止，绝不回落空串清空用户 PATH
    let (current, orig_type) = win_env_path::read_raw_user_path()
        .context("读取当前 Windows 用户 PATH 失败，已中止更新以保护现有 PATH")?;
    let mut parts: Vec<String> = current
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|s| normalize_path_key(s) != target_key)
        .map(ToOwned::to_owned)
        .collect();
    if add {
        // 放在最前面，确保开启「agy 指向 agyr」时优先级高于 %LOCALAPPDATA%\agy\bin
        parts.insert(0, dir_str);
    }
    let next_path = parts.join(";");
    win_env_path::write_raw_user_path(&next_path, orig_type)
}

#[cfg(not(windows))]
fn ensure_user_path_contains(_dir: &Path, _add: bool) -> Result<()> {
    Ok(())
}

/// 候选 PowerShell Profile 路径（兼容用户迁移「文档」目录至非 C 盘的情况）。
fn candidate_ps_profiles() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(docs) = dirs::document_dir() {
        out.push(docs.join("WindowsPowerShell").join("Microsoft.PowerShell_profile.ps1"));
        out.push(docs.join("PowerShell").join("Microsoft.PowerShell_profile.ps1"));
    }
    if let Some(home) = dirs::home_dir() {
        let fallback1 = home
            .join("Documents")
            .join("WindowsPowerShell")
            .join("Microsoft.PowerShell_profile.ps1");
        if !out.contains(&fallback1) {
            out.push(fallback1);
        }
        let fallback2 = home
            .join("Documents")
            .join("PowerShell")
            .join("Microsoft.PowerShell_profile.ps1");
        if !out.contains(&fallback2) {
            out.push(fallback2);
        }
    }
    out
}

/// 检测本机 PowerShell Profile 中是否残留旧版硬编码 `10808` 的 `function agy` 包装器。
pub fn detect_legacy_ps_profile_agy_wrapper() -> Option<PathBuf> {
    for path in candidate_ps_profiles() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if has_legacy_ps_agy_function(&text) {
                return Some(path);
            }
        }
    }
    None
}

fn is_ps_agy_function_header(trimmed_line: &str) -> bool {
    let lower = trimmed_line.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("function") else {
        return false;
    };
    if !rest.starts_with(char::is_whitespace) {
        return false;
    }
    let after_ws = rest.trim_start();
    let Some(tail) = after_ws.strip_prefix("agy") else {
        return false;
    };
    // 严格词边界：只匹配 `function agy`（后跟空白、`{`、`(` 或行尾），绝不误删 `function agys` / `function agy-dev`
    tail.is_empty()
        || tail.starts_with(char::is_whitespace)
        || tail.starts_with('{')
        || tail.starts_with('(')
}

fn count_ps_braces_outside_strings_and_comments(line: &str) -> (i32, bool) {
    let mut delta = 0i32;
    let mut saw_open = false;
    let mut in_single = false;
    let mut in_double = false;
    let mut prev_backtick = false;

    for ch in line.chars() {
        if !in_single && !in_double && ch == '#' {
            break;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        if in_double {
            if ch == '"' && !prev_backtick {
                in_double = false;
            }
            prev_backtick = ch == '`' && !prev_backtick;
            continue;
        }
        match ch {
            '\'' => in_single = true,
            '"' => {
                in_double = true;
                prev_backtick = false;
            }
            '{' => {
                delta += 1;
                saw_open = true;
            }
            '}' => delta -= 1,
            _ => {}
        }
    }
    (delta, saw_open)
}

/// 仅当存在严格词边界的 `function agy` 且函数体内部含 `10808` 或 `v2rayn` 时才判定为旧版包装器。
pub fn has_legacy_ps_agy_function(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        if is_ps_agy_function_header(lines[i].trim()) {
            let mut depth = 0i32;
            let mut started = false;
            let mut body = String::new();
            while i < lines.len() {
                body.push_str(lines[i]);
                body.push('\n');
                let (d, saw_open) = count_ps_braces_outside_strings_and_comments(lines[i]);
                depth += d;
                started |= saw_open;
                i += 1;
                if started && depth <= 0 {
                    break;
                }
            }
            let lower = body.to_ascii_lowercase();
            if lower.contains("10808") || lower.contains("v2rayn") {
                return true;
            }
            continue;
        }
        i += 1;
    }
    false
}

/// 从 PowerShell Profile 文本中精准移除含 `10808`/`v2rayn` 的旧版 `function agy { ... }` 代码块（跳过注释与字符串大括号，绝不误删 `function agys` 或用户其他函数）。
pub fn strip_ps_agy_function_block(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        let next_is_fn = lines
            .get(i + 1)
            .map(|l| is_ps_agy_function_header(l.trim()))
            .unwrap_or(false);
        if trimmed.starts_with('#')
            && trimmed.to_ascii_lowercase().contains("antigravity cli proxy wrapper")
            && next_is_fn
        {
            i += 1;
            continue;
        }
        if is_ps_agy_function_header(trimmed) {
            let start = i;
            let mut depth: i32 = 0;
            let mut started = false;
            let mut body = String::new();
            while i < lines.len() {
                body.push_str(lines[i]);
                body.push('\n');
                let (d, saw_open) = count_ps_braces_outside_strings_and_comments(lines[i]);
                depth += d;
                started |= saw_open;
                i += 1;
                if started && depth <= 0 {
                    break;
                }
            }
            let lower = body.to_ascii_lowercase();
            // 仅当闭合完整且确认为旧版 10808/v2rayn 包装函数时移除，否则原样保留保护用户 Profile
            if started && depth <= 0 && (lower.contains("10808") || lower.contains("v2rayn")) {
                continue;
            }
            for line in &lines[start..i] {
                out.push(*line);
            }
            continue;
        }
        out.push(lines[i]);
        i += 1;
    }
    let joined = out.join("\r\n");
    if joined.trim().is_empty() {
        "# Legacy 10808 agy wrapper removed by agy-route (backup saved as .bak)\r\n".to_string()
    } else {
        format!("{}\r\n", joined.trim_end())
    }
}

/// 备份并清理本机全部候选 PowerShell Profile（5.1 & 7+）中残留的旧版 `10808` `function agy` 包装器。
pub fn clean_legacy_ps_profile_agy_wrapper() -> Result<String> {
    let mut cleaned_paths = Vec::new();
    for path in candidate_ps_profiles() {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if !has_legacy_ps_agy_function(&raw) {
            continue;
        }
        let backup = path.with_extension("ps1.agy-route.bak");
        if !backup.exists() {
            std::fs::write(&backup, &raw)
                .with_context(|| format!("写入备份失败: {}", backup.display()))?;
        }
        let cleaned = strip_ps_agy_function_block(&raw);
        std::fs::write(&path, cleaned)
            .with_context(|| format!("写回 Profile 失败: {}", path.display()))?;
        cleaned_paths.push(path.display().to_string());
    }
    if cleaned_paths.is_empty() {
        bail!("未检测到旧版 10808 PowerShell agy 包装函数");
    }
    Ok(format!(
        "已清理 {} 份 Profile 中的旧版 10808 function agy（已留存 .agy-route.bak 备份），请重开终端生效",
        cleaned_paths.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{DeviceProfile, OAuthToken};

    fn dummy_account(email: &str, alias: &str) -> AccountRecord {
        AccountRecord {
            id: email.into(),
            email: email.into(),
            name: None,
            token: OAuthToken::default(),
            bound_proxy_id: None,
            browser_profile_dir: None,
            device_profile: DeviceProfile::generate(),
            quota: None,
            disabled: false,
            disabled_reason: None,
            created_at: 0,
            last_used_at: None,
            notes: String::new(),
            cli_alias: alias.into(),
        }
    }

    #[test]
    fn alias_normalization_and_shim_generation_cover_both_agyr_and_agy_override() {
        assert_eq!(normalize_cli_alias(" A ").unwrap(), "a");
        assert_eq!(normalize_cli_alias("1").unwrap(), "1");
        assert_eq!(normalize_cli_alias("work_1").unwrap(), "work_1");
        assert_eq!(normalize_cli_alias("").unwrap(), "");
        assert!(normalize_cli_alias("a-b").is_err());
        assert!(normalize_cli_alias("a b").is_err());

        let tmp = std::env::temp_dir().join(format!(
            "agy-route-shims-test-{}",
            uuid::Uuid::new_v4()
        ));
        let fake_cli = PathBuf::from(r"C:\Tools\agy-route-cli.exe");
        let accounts = vec![
            dummy_account("u1@gmail.com", "a"),
            dummy_account("u2@gmail.com", "1"),
            dummy_account("u3@gmail.com", ""),
        ];

        // 默认模式：与原 agy 共存，只生成 agyr + agy-route-cli + agyr-a + agyr-1
        let cmds = sync_cli_shims_with_exe(&tmp, &fake_cli, &accounts, false).unwrap();
        assert_eq!(cmds, vec!["agyr", "agy-route-cli", "agyr-1", "agyr-a"]);
        assert!(shims_dir(&tmp).join("agyr.cmd").exists());
        assert!(shims_dir(&tmp).join("agy-route-cli.cmd").exists());
        assert!(shims_dir(&tmp).join("agyr-a.cmd").exists());
        assert!(shims_dir(&tmp).join("agyr-1.cmd").exists());
        assert!(!shims_dir(&tmp).join("agy.cmd").exists());
        assert!(!shims_dir(&tmp).join("agy-1.cmd").exists());

        // 开启「agy 指向 agyr」后，额外生成 agy + agy-1 + agy-a
        let cmds2 = sync_cli_shims_with_exe(&tmp, &fake_cli, &accounts, true).unwrap();
        assert_eq!(
            cmds2,
            vec!["agyr", "agy-route-cli", "agyr-1", "agyr-a", "agy", "agy-1", "agy-a"]
        );
        let agy1 = std::fs::read_to_string(shims_dir(&tmp).join("agy-1.cmd")).unwrap();
        assert!(agy1.contains("run-agy --alias 1 %*"));
        let cli_shim = std::fs::read_to_string(shims_dir(&tmp).join("agy-route-cli.cmd")).unwrap();
        assert!(cli_shim.contains("agy-route-cli.exe\" %*"));

        // 删掉别名 a 并关闭 agy 托管后，旧 shim 被自动清理
        let accounts2 = vec![dummy_account("u2@gmail.com", "1")];
        let cmds3 = sync_cli_shims_with_exe(&tmp, &fake_cli, &accounts2, false).unwrap();
        assert_eq!(cmds3, vec!["agyr", "agy-route-cli", "agyr-1"]);
        assert!(!shims_dir(&tmp).join("agyr-a.cmd").exists());
        assert!(!shims_dir(&tmp).join("agy.cmd").exists());
        assert!(!shims_dir(&tmp).join("agy-1.cmd").exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn strip_legacy_ps_agy_function_preserves_other_profile_lines() {
        let sample = "# keep me\r\n$env:FOO = 'bar'\r\n# Antigravity CLI proxy wrapper\r\nfunction agy {\r\n    $proxyUrl = \"http://127.0.0.1:10808\"\r\n    $note = \"unbalanced { in string\" # comment with {\r\n    if ($true) { & $agyExe @args }\r\n}\r\nfunction agys { Write-Host 'keep agys' }\r\nfunction agy-dev { Write-Host 'keep agy-dev' }\r\nWrite-Host 'ready'\r\n";
        assert!(has_legacy_ps_agy_function(sample));
        let cleaned = strip_ps_agy_function_block(sample);
        assert!(!has_legacy_ps_agy_function(&cleaned));
        assert!(cleaned.contains("$env:FOO = 'bar'"));
        assert!(cleaned.contains("function agys"));
        assert!(cleaned.contains("function agy-dev"));
        assert!(cleaned.contains("Write-Host 'ready'"));
    }
}
