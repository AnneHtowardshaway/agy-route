use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use serde::{Deserialize, Serialize};

use crate::core::importer::ParsedImportAccount;
use crate::core::models::{AccountRecord, OAuthToken};

pub const CRED_TARGET_NAME: &str = "gemini:antigravity";
pub const CRED_USER_NAME: &str = "antigravity";
pub const CRED_UNIFIED_TARGET_NAME: &str = "gemini:antigravity-unified";
pub const CRED_UNIFIED_USER_NAME: &str = "antigravity-unified";
#[cfg(target_os = "macos")]
pub const MAC_KEYCHAIN_SERVICE: &str = "gemini";
const GO_KEYRING_B64_PREFIX: &str = "go-keyring-base64:";

/// 系统 Keyring 凭据槽位来源（兼容 Antigravity 2.43+ `antigravity-unified` 与旧版 `antigravity`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyringSource {
    Unified,
    Legacy,
    LegacyCompatTarget,
}

impl KeyringSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unified => "unified",
            Self::Legacy => "legacy",
            Self::LegacyCompatTarget => "legacy_compat",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unified => "antigravity-unified",
            Self::Legacy => "antigravity",
            Self::LegacyCompatTarget => "gemini:antigravity",
        }
    }
}

/// 系统 Keyring 读取诊断结果（区分「不存在」「存在但 token=null」「解析异常」）。
#[derive(Clone, Debug)]
pub enum KeyringReadStatus {
    Found {
        payload: KeyringPayload,
        source: KeyringSource,
        raw: String,
    },
    NullToken {
        source: KeyringSource,
    },
    Missing,
    ParseError {
        source: KeyringSource,
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KeyringTokenDetails {
    pub access_token: String,
    pub token_type: String,
    pub refresh_token: String,
    pub expiry: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_in: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KeyringPayload {
    pub token: KeyringTokenDetails,
    pub auth_method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_token_email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_token: Option<String>,
    /// Antigravity 2.43+ `antigravity-unified` 项标记字段
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unified: Option<bool>,
    /// Antigravity 2.43+ 可选写入会话标识
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writer_id: Option<String>,
    /// Antigravity 2.37+ 用于标记“已尝试过因缺 aicode 触发自动登出”的时间戳；
    /// 预置当前时间戳可让 2.37 的 `HasAttemptedAICodeScopeSignOut()` 判定已处理并直接降级走 CCPA，避免无 aicode 的存量账号被后台登出并清空 Keyring。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aicode_scope_sign_out_attempted_at: Option<i64>,
}

impl KeyringPayload {
    /// 依次从顶层 `id_token_email` 或 `id_token` (JWT payload) 提取邮箱（兼容 `language_server.exe` 刷新写回后省略 `id_token_email` 的行为）。
    pub fn resolve_email(&self) -> Option<String> {
        if let Some(ref em) = self.id_token_email {
            let trimmed = em.trim();
            if trimmed.contains('@') {
                return Some(trimmed.to_string());
            }
        }
        if let Some(ref jwt) = self.id_token {
            if let Some(em) = extract_email_from_jwt(jwt) {
                return Some(em);
            }
        }
        None
    }
}

/// 从标准三段式 JWT (`header.payload.signature`) 中无依赖解码出 `"email"` 字段。
pub fn extract_email_from_jwt(jwt: &str) -> Option<String> {
    let payload_b64 = jwt.trim().split('.').nth(1)?;
    let clean = payload_b64.trim_end_matches('=');
    let bytes = URL_SAFE_NO_PAD
        .decode(clean)
        .or_else(|_| STANDARD.decode(payload_b64))
        .ok()?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    val.get("email")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.contains('@'))
        .map(ToOwned::to_owned)
}

pub fn build_keyring_payload(account: &AccountRecord) -> KeyringPayload {
    let expiry_secs = if account.token.expiry_timestamp > 10_000_000_000 {
        account.token.expiry_timestamp / 1000
    } else if account.token.expiry_timestamp > 0 {
        account.token.expiry_timestamp
    } else {
        chrono::Utc::now().timestamp() + 3500
    };
    let dt = chrono::DateTime::from_timestamp(expiry_secs, 0).unwrap_or_else(chrono::Utc::now);
    let expiry_str = dt.to_rfc3339_opts(chrono::SecondsFormat::Micros, true);

    KeyringPayload {
        token: KeyringTokenDetails {
            access_token: account.token.access_token.clone(),
            token_type: "Bearer".to_string(),
            refresh_token: account.token.refresh_token.clone(),
            expiry: expiry_str,
            expires_in: Some(3599),
        },
        auth_method: "consumer".to_string(),
        id_token_email: Some(account.email.clone()),
        id_token: account.token.id_token.clone(),
        unified: None,
        writer_id: None,
        aicode_scope_sign_out_attempted_at: Some(chrono::Utc::now().timestamp()),
    }
}

/// 构造对齐 Antigravity `2.43+` `gemini / antigravity-unified` Schema 的统一凭据载荷。
pub fn build_unified_keyring_payload(account: &AccountRecord) -> KeyringPayload {
    let expiry_secs = if account.token.expiry_timestamp > 10_000_000_000 {
        account.token.expiry_timestamp / 1000
    } else if account.token.expiry_timestamp > 0 {
        account.token.expiry_timestamp
    } else {
        chrono::Utc::now().timestamp() + 3500
    };
    let dt = chrono::DateTime::from_timestamp(expiry_secs, 0).unwrap_or_else(chrono::Utc::now);
    let expiry_str = dt.to_rfc3339_opts(chrono::SecondsFormat::Micros, true);

    KeyringPayload {
        token: KeyringTokenDetails {
            access_token: account.token.access_token.clone(),
            token_type: "Bearer".to_string(),
            refresh_token: account.token.refresh_token.clone(),
            expiry: expiry_str,
            expires_in: None,
        },
        auth_method: "consumer".to_string(),
        id_token_email: Some(account.email.clone()),
        id_token: account.token.id_token.clone(),
        unified: Some(true),
        writer_id: None,
        aicode_scope_sign_out_attempted_at: None,
    }
}

fn parse_keyring_payload_str(raw: &str) -> Result<Option<KeyringPayload>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let json_text = if let Some(b64) = trimmed.strip_prefix(GO_KEYRING_B64_PREFIX) {
        let bytes = STANDARD
            .decode(b64.trim())
            .context("解码 go-keyring-base64 凭据失败")?;
        String::from_utf8(bytes).context("go-keyring-base64 载荷非 UTF-8")?
    } else {
        trimmed.to_string()
    };
    let raw_val: serde_json::Value =
        serde_json::from_str(&json_text).context("解析 gemini:antigravity 凭据 JSON 失败")?;
    if raw_val.get("token").is_none_or(|v| v.is_null()) {
        return Ok(None);
    }
    let mut parsed: KeyringPayload =
        serde_json::from_value(raw_val).context("解析 gemini:antigravity 凭据 JSON 失败")?;
    if parsed.id_token_email.as_deref().unwrap_or("").trim().is_empty() {
        parsed.id_token_email = parsed.resolve_email();
    }
    Ok(Some(parsed))
}

fn select_keyring_read_status(slots: &[(KeyringSource, Option<String>)]) -> KeyringReadStatus {
    let mut first_null: Option<KeyringSource> = None;
    let mut first_err: Option<(KeyringSource, String)> = None;

    for (source, raw_opt) in slots {
        let Some(raw) = raw_opt else {
            continue;
        };
        if raw.trim().is_empty() {
            continue;
        }
        match parse_keyring_payload_str(raw) {
            Ok(Some(payload)) => {
                return KeyringReadStatus::Found {
                    payload,
                    source: *source,
                    raw: raw.clone(),
                };
            }
            Ok(None) => {
                if first_null.is_none() {
                    first_null = Some(*source);
                }
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some((*source, e.to_string()));
                }
            }
        }
    }

    if let Some((source, message)) = first_err {
        KeyringReadStatus::ParseError { source, message }
    } else if let Some(source) = first_null {
        KeyringReadStatus::NullToken { source }
    } else {
        KeyringReadStatus::Missing
    }
}

/// 若原始载荷包含有效非空 `token`，派生 `(legacy_json, unified_json)` 双份字符串以便还原时同步更新双槽位、避免串号残留。
fn derive_legacy_and_unified_raws(raw: &str) -> Option<(String, String)> {
    let payload = parse_keyring_payload_str(raw).ok().flatten()?;
    let mut legacy = payload.clone();
    legacy.unified = None;
    if legacy.token.expires_in.is_none() {
        legacy.token.expires_in = Some(3599);
    }
    if legacy.aicode_scope_sign_out_attempted_at.is_none() {
        legacy.aicode_scope_sign_out_attempted_at = Some(chrono::Utc::now().timestamp());
    }
    let mut unified = payload;
    unified.unified = Some(true);
    unified.token.expires_in = None;
    unified.aicode_scope_sign_out_attempted_at = None;
    let legacy_json = serde_json::to_string(&legacy).ok()?;
    let unified_json = serde_json::to_string(&unified).ok()?;
    Some((legacy_json, unified_json))
}

/// 读取当前系统 Keyring 诊断状态（优先检查 `antigravity-unified`，再回退 `antigravity`）。
pub fn read_system_keyring_status() -> KeyringReadStatus {
    #[cfg(windows)]
    {
        let unified = win_cred::read_raw(CRED_UNIFIED_TARGET_NAME).ok().flatten();
        let legacy = win_cred::read_raw(CRED_TARGET_NAME).ok().flatten();
        select_keyring_read_status(&[
            (KeyringSource::Unified, unified),
            (KeyringSource::Legacy, legacy),
        ])
    }
    #[cfg(target_os = "macos")]
    {
        let unified = mac_keychain::read_account_raw(MAC_KEYCHAIN_SERVICE, CRED_UNIFIED_USER_NAME)
            .ok()
            .flatten();
        let legacy = mac_keychain::read_account_raw(MAC_KEYCHAIN_SERVICE, CRED_USER_NAME)
            .ok()
            .flatten();
        let compat = mac_keychain::read_account_raw(CRED_TARGET_NAME, CRED_USER_NAME)
            .ok()
            .flatten();
        select_keyring_read_status(&[
            (KeyringSource::Unified, unified),
            (KeyringSource::Legacy, legacy),
            (KeyringSource::LegacyCompatTarget, compat),
        ])
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        KeyringReadStatus::Missing
    }
}

/// 读取当前系统凭据库（Windows Credential Manager 或 macOS Keychain）中生效的原始凭据字符串。
/// 优先返回含有有效非空 `token` 的 `antigravity-unified` 槽位，避免读取到已清空的 62B `token: null` 旧槽位。
pub fn read_system_keyring_raw() -> Result<Option<String>> {
    match read_system_keyring_status() {
        KeyringReadStatus::Found { raw, .. } => Ok(Some(raw)),
        KeyringReadStatus::ParseError { message, .. } => bail!("{message}"),
        KeyringReadStatus::NullToken { .. } | KeyringReadStatus::Missing => Ok(None),
    }
}

/// 读取并解析当前系统 Keyring 中生效的账号凭据（自动优先 `antigravity-unified` 并回退旧版 `antigravity`）。
pub fn read_system_keyring() -> Result<Option<KeyringPayload>> {
    match read_system_keyring_status() {
        KeyringReadStatus::Found { payload, .. } => Ok(Some(payload)),
        KeyringReadStatus::ParseError { source, message } => {
            bail!("解析 {} 凭据失败: {message}", source.label())
        }
        KeyringReadStatus::NullToken { .. } | KeyringReadStatus::Missing => Ok(None),
    }
}

/// 将原始凭据载荷写回系统凭据库（Windows Credential Manager 或 macOS Keychain，支持基线与 MCP 租约无损回滚）。
/// 若载荷包含有效 `token`，会同步写入 `antigravity` 与 `antigravity-unified` 双槽位防止跨版本串号残留。
pub fn write_system_keyring_raw(raw_json: &str) -> Result<()> {
    let pair = derive_legacy_and_unified_raws(raw_json);
    #[cfg(windows)]
    {
        if let Some((legacy_json, unified_json)) = pair {
            win_cred::write_raw(CRED_TARGET_NAME, CRED_USER_NAME, legacy_json.as_bytes())?;
            win_cred::write_raw(
                CRED_UNIFIED_TARGET_NAME,
                CRED_UNIFIED_USER_NAME,
                unified_json.as_bytes(),
            )?;
            Ok(())
        } else {
            win_cred::write_raw(CRED_TARGET_NAME, CRED_USER_NAME, raw_json.as_bytes())
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some((legacy_json, unified_json)) = pair {
            mac_keychain::write_account_raw(MAC_KEYCHAIN_SERVICE, CRED_USER_NAME, &legacy_json)?;
            mac_keychain::write_account_raw(
                MAC_KEYCHAIN_SERVICE,
                CRED_UNIFIED_USER_NAME,
                &unified_json,
            )?;
            Ok(())
        } else {
            mac_keychain::write_account_raw(MAC_KEYCHAIN_SERVICE, CRED_USER_NAME, raw_json)
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (raw_json, pair);
        bail!("当前平台暂不支持系统 Keyring 写入")
    }
}

/// 写入账号凭据到系统凭据库双槽位（`antigravity` + `antigravity-unified`），并强制执行双槽位回读一致性断言。
pub fn write_and_verify_system_keyring(account: &AccountRecord) -> Result<()> {
    let legacy_json =
        serde_json::to_string(&build_keyring_payload(account)).context("序列化 legacy Keyring JSON 失败")?;
    let unified_json = serde_json::to_string(&build_unified_keyring_payload(account))
        .context("序列化 unified Keyring JSON 失败")?;

    #[cfg(windows)]
    {
        win_cred::write_raw(CRED_TARGET_NAME, CRED_USER_NAME, legacy_json.as_bytes())?;
        win_cred::write_raw(
            CRED_UNIFIED_TARGET_NAME,
            CRED_UNIFIED_USER_NAME,
            unified_json.as_bytes(),
        )?;
        let rb_legacy = win_cred::read_raw(CRED_TARGET_NAME)?
            .ok_or_else(|| anyhow!("写入后回读 gemini:antigravity 凭据为空"))?;
        let rb_unified = win_cred::read_raw(CRED_UNIFIED_TARGET_NAME)?
            .ok_or_else(|| anyhow!("写入后回读 gemini:antigravity-unified 凭据为空"))?;
        let p_legacy = parse_keyring_payload_str(&rb_legacy)?
            .ok_or_else(|| anyhow!("写入后回读 gemini:antigravity token 为空"))?;
        let p_unified = parse_keyring_payload_str(&rb_unified)?
            .ok_or_else(|| anyhow!("写入后回读 gemini:antigravity-unified token 为空"))?;
        if p_legacy.token.refresh_token != account.token.refresh_token
            || p_unified.token.refresh_token != account.token.refresh_token
        {
            bail!("写入后双槽位回读校验失败：refresh_token 与目标账号不一致");
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        mac_keychain::write_account_raw(MAC_KEYCHAIN_SERVICE, CRED_USER_NAME, &legacy_json)?;
        mac_keychain::write_account_raw(
            MAC_KEYCHAIN_SERVICE,
            CRED_UNIFIED_USER_NAME,
            &unified_json,
        )?;
        let rb_legacy = mac_keychain::read_account_raw(MAC_KEYCHAIN_SERVICE, CRED_USER_NAME)?
            .ok_or_else(|| anyhow!("写入后回读 gemini/antigravity 凭据为空"))?;
        let rb_unified =
            mac_keychain::read_account_raw(MAC_KEYCHAIN_SERVICE, CRED_UNIFIED_USER_NAME)?
                .ok_or_else(|| anyhow!("写入后回读 gemini/antigravity-unified 凭据为空"))?;
        let p_legacy = parse_keyring_payload_str(&rb_legacy)?
            .ok_or_else(|| anyhow!("写入后回读 gemini/antigravity token 为空"))?;
        let p_unified = parse_keyring_payload_str(&rb_unified)?
            .ok_or_else(|| anyhow!("写入后回读 gemini/antigravity-unified token 为空"))?;
        if p_legacy.token.refresh_token != account.token.refresh_token
            || p_unified.token.refresh_token != account.token.refresh_token
        {
            bail!("写入后双槽位回读校验失败：refresh_token 与目标账号不一致");
        }
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (legacy_json, unified_json);
        bail!("当前平台暂不支持系统 Keyring 写入")
    }
}

/// 将当前系统 Keyring 中生效的账号捕获为可导入条目。
pub fn capture_current_keyring_account() -> Result<ParsedImportAccount> {
    let payload = match read_system_keyring_status() {
        KeyringReadStatus::Found { payload, .. } => payload,
        KeyringReadStatus::NullToken { source } => {
            bail!(
                "当前系统钥匙串 ({}) 存在记录但 token 为空，且未找到有效的 unified 登录凭据",
                source.label()
            )
        }
        KeyringReadStatus::ParseError { source, message } => {
            bail!("解析系统钥匙串 ({}) 失败: {message}", source.label())
        }
        KeyringReadStatus::Missing => {
            #[cfg(target_os = "macos")]
            {
                bail!("当前 macOS 钥匙串 (Keychain) 中未找到 Antigravity 登录凭据 (gemini / antigravity-unified 或 antigravity)")
            }
            #[cfg(not(target_os = "macos"))]
            {
                bail!("当前 Windows 凭据管理器中未找到 gemini:antigravity-unified 或 gemini:antigravity")
            }
        }
    };
    let email = payload
        .resolve_email()
        .ok_or_else(|| anyhow!("系统凭据既无 id_token_email 也无法从 id_token 解析出邮箱"))?;
    let expiry_ts = chrono::DateTime::parse_from_rfc3339(&payload.token.expiry)
        .map(|dt| dt.timestamp())
        .unwrap_or(0);
    Ok(ParsedImportAccount {
        email,
        name: None,
        token: OAuthToken {
            access_token: payload.token.access_token,
            refresh_token: payload.token.refresh_token,
            expiry_timestamp: expiry_ts,
            id_token: payload.id_token,
            project_id: None,
            oauth_client_key: Some("antigravity_enterprise".to_string()),
        },
        device_profile: None,
        notes: None,
        disabled: false,
        disabled_reason: None,
    })
}

/// 按目标端隔离写入文件回退凭据：
/// - `write_standalone`: 写入 `~/.gemini/jetski-standalone-oauth-token`（桌面端 / IDE 降级回退）
/// - `write_agy_cli`: 写入 `~/.gemini/antigravity-cli/antigravity-oauth-token`（仅切 `agy` 且显式开启时写）
pub fn sync_file_credentials(
    account: &AccountRecord,
    write_standalone: bool,
    write_agy_cli: bool,
) -> Result<()> {
    if !write_standalone && !write_agy_cli {
        return Ok(());
    }
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    let gemini_dir = home.join(".gemini");
    std::fs::create_dir_all(&gemini_dir)?;

    let payload = build_keyring_payload(account);
    let pretty = serde_json::to_string_pretty(&payload)?;

    if write_standalone {
        let p = gemini_dir.join("jetski-standalone-oauth-token");
        atomic_write(&p, pretty.as_bytes())?;
    }
    if write_agy_cli {
        let cli_dir = gemini_dir.join("antigravity-cli");
        std::fs::create_dir_all(&cli_dir)?;
        let p = cli_dir.join("antigravity-oauth-token");
        atomic_write(&p, pretty.as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
        }
        let unified_pretty = serde_json::to_string_pretty(&build_unified_keyring_payload(account))?;
        let pu = cli_dir.join("antigravity-oauth-token-unified");
        atomic_write(&pu, unified_pretty.as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&pu, std::fs::Permissions::from_mode(0o600));
        }
    }
    Ok(())
}

pub fn atomic_write(path: &PathBuf, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let unique_suffix = format!(
        "agswitch.{}.{}.tmp",
        std::process::id(),
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let tmp = path.with_extension(unique_suffix);
    std::fs::write(&tmp, bytes)
        .with_context(|| format!("写入临时文件失败: {}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .or_else(|_| {
            std::fs::copy(&tmp, path)?;
            let _ = std::fs::remove_file(&tmp);
            Ok::<(), std::io::Error>(())
        })
        .with_context(|| format!("原子替换文件失败: {}", path.display()))?;
    Ok(())
}

#[cfg(windows)]
mod win_cred {
    use anyhow::{Result, bail};
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    #[repr(C)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        cred_type: u32,
        target_name: *const u16,
        comment: *const u16,
        last_written: FileTime,
        credential_blob_size: u32,
        credential_blob: *const u8,
        persist: u32,
        attribute_count: u32,
        attributes: *const c_void,
        target_alias: *const u16,
        user_name: *const u16,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
        fn CredReadW(
            target_name: *const u16,
            cred_type: u32,
            flags: u32,
            credential: *mut *mut CredentialW,
        ) -> i32;
        fn CredFree(buffer: *mut c_void);
    }

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn read_raw(target: &str) -> Result<Option<String>> {
        let target_w = to_wide(target);
        let mut cred_ptr: *mut CredentialW = ptr::null_mut();
        let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred_ptr) };
        if ok == 0 || cred_ptr.is_null() {
            return Ok(None);
        }
        let text = unsafe {
            let cred = &*cred_ptr;
            let s = if cred.credential_blob.is_null() || cred.credential_blob_size == 0 {
                String::new()
            } else {
                let bytes = std::slice::from_raw_parts(
                    cred.credential_blob,
                    cred.credential_blob_size as usize,
                );
                String::from_utf8_lossy(bytes).to_string()
            };
            CredFree(cred_ptr as *mut c_void);
            s
        };
        Ok(Some(text))
    }

    pub fn write_raw(target: &str, user: &str, secret: &[u8]) -> Result<()> {
        let target_w = to_wide(target);
        let user_w = to_wide(user);
        let cred = CredentialW {
            flags: 0,
            cred_type: CRED_TYPE_GENERIC,
            target_name: target_w.as_ptr(),
            comment: ptr::null(),
            last_written: FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            },
            credential_blob_size: secret.len() as u32,
            credential_blob: secret.as_ptr(),
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: ptr::null(),
            target_alias: ptr::null(),
            user_name: user_w.as_ptr(),
        };
        unsafe {
            // CredWriteW 对同名 Generic 凭据具备原子覆盖语义，不再先 CredDeleteW 避免制造空凭据窗口或失败丢凭据
            let ok = CredWriteW(&cred, 0);
            if ok == 0 {
                bail!(
                    "Windows CredWriteW 写入 {target} 失败: {}",
                    std::io::Error::last_os_error()
                );
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod mac_keychain {
    use super::*;
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    pub fn read_account_raw(service: &str, account: &str) -> Result<Option<String>> {
        let out = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", service, "-a", account, "-w"])
            .stdin(Stdio::null())
            .output()
            .context("调用 macOS /usr/bin/security 读取钥匙串失败")?;
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if text.is_empty() {
                return Ok(None);
            }
            return Ok(Some(text));
        }
        // exit code 44 = errSecItemNotFound
        if out.status.code() == Some(44) {
            return Ok(None);
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        if stderr.to_ascii_lowercase().contains("could not be found") {
            return Ok(None);
        }
        bail!(
            "读取 macOS 钥匙串 ({service} / {account}) 失败: {}",
            stderr.trim()
        )
    }

    /// 对齐官方 `zalando/go-keyring` (`keyring_darwin.go`) 写入协议：
    /// 统一编码为 `go-keyring-base64:<base64>` 并经 `/usr/bin/security -i` 标准输入管道执行 `-U` 原子更新，
    /// 避免任何凭据明文或 Base64 出现在进程命令行参数 (`ps aux`) 中。
    pub fn write_account_raw(service: &str, account: &str, raw_payload: &str) -> Result<()> {
        let trimmed = raw_payload.trim();
        let encoded = if let Some(b64) = trimmed.strip_prefix(GO_KEYRING_B64_PREFIX) {
            let clean_b64: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
            format!("{GO_KEYRING_B64_PREFIX}{clean_b64}")
        } else {
            format!("{GO_KEYRING_B64_PREFIX}{}", STANDARD.encode(trimmed.as_bytes()))
        };

        let mut child = Command::new("/usr/bin/security")
            .arg("-i")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("启动 macOS /usr/bin/security -i 失败")?;

        let cmd_line = format!(
            "add-generic-password -U -s \"{}\" -a \"{}\" -w \"{}\"\n",
            service, account, encoded
        );
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(cmd_line.as_bytes())
                .context("向 /usr/bin/security -i 写入更新指令失败")?;
        }

        let out = child
            .wait_with_output()
            .context("等待 /usr/bin/security -i 完成失败")?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            bail!("写入 macOS 钥匙串 ({service} / {account}) 失败: {}", err.trim());
        }
        Ok(())
    }
}

/// 跨进程系统 Keyring 互斥锁：防止多个 MCP 进程（如 Claude Code + Codex）与守护进程并发改写
/// 系统凭据库（Windows Credential Manager / macOS Keychain）与 `cli installation_id` 导致串号。
///
/// - Windows：采用 `share_mode(0)` 排他文件锁；
/// - Unix/macOS：采用 `flock(LOCK_EX | LOCK_NB)` 排他文件锁；
/// 两者均天然满足 `Send + Sync`（可安全跨越 Tokio `spawn_blocking` / `.await` 在任意线程 `Drop`），且进程崩溃后由内核自动解锁。
pub struct CrossProcessKeyringLock {
    #[cfg(any(windows, unix))]
    _file: std::fs::File,
    was_abandoned: bool,
}

impl CrossProcessKeyringLock {
    pub fn was_abandoned(&self) -> bool {
        self.was_abandoned
    }

    #[cfg(windows)]
    pub fn acquire(timeout_ms: u32) -> Result<Self> {
        use std::os::windows::fs::OpenOptionsExt;
        use std::time::{Duration, Instant};

        let lock_path = std::env::temp_dir().join("agy-route-keyring-lease.lock");
        let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(&lock_path)
            {
                Ok(file) => {
                    return Ok(Self {
                        _file: file,
                        was_abandoned: false,
                    });
                }
                Err(e) => {
                    // ERROR_SHARING_VIOLATION (32) / ERROR_LOCK_VIOLATION (33) 表示其他进程正持有锁
                    let is_busy = matches!(e.raw_os_error(), Some(32 | 33))
                        || e.kind() == std::io::ErrorKind::PermissionDenied;
                    if !is_busy {
                        bail!(
                            "打开跨进程 Keyring 锁文件 {} 失败: {e}",
                            lock_path.display()
                        );
                    }
                    if Instant::now() >= deadline {
                        bail!(
                            "等待跨进程 Keyring 互斥锁超时 ({timeout_ms}ms)，可能有其他切号/MCP 握手正在进行"
                        );
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
        }
    }

    #[cfg(unix)]
    pub fn acquire(timeout_ms: u32) -> Result<Self> {
        use std::os::unix::io::AsRawFd;
        use std::time::{Duration, Instant};

        const LOCK_EX: i32 = 0x02;
        const LOCK_NB: i32 = 0x04;
        unsafe extern "C" {
            fn flock(fd: i32, operation: i32) -> i32;
        }

        let lock_path = std::env::temp_dir().join("agy-route-keyring-lease.lock");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .with_context(|| format!("打开跨进程 Keyring 锁文件 {} 失败", lock_path.display()))?;

        let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);
        loop {
            let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
            if rc == 0 {
                return Ok(Self {
                    _file: file,
                    was_abandoned: false,
                });
            }
            let err = std::io::Error::last_os_error();
            if err.kind() != std::io::ErrorKind::WouldBlock {
                bail!(
                    "获取跨进程 Keyring flock 失败 ({}): {err}",
                    lock_path.display()
                );
            }
            if Instant::now() >= deadline {
                bail!(
                    "等待跨进程 Keyring 互斥锁超时 ({timeout_ms}ms)，可能有其他切号/MCP 握手正在进行"
                );
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    #[cfg(not(any(windows, unix)))]
    pub fn acquire(_timeout_ms: u32) -> Result<Self> {
        Ok(Self {
            was_abandoned: false,
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct KeyringLeaseJournal {
    holder_pid: u32,
    created_at: i64,
    prev_keyring_raw_enc: Option<String>,
    prev_cli_inst_id: Option<String>,
}

/// 跨进程 Keyring 暂借崩溃自愈日志路径（敏感凭据经 DPAPI 加密，零明文落盘）。
pub fn keyring_lease_journal_path(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("keyring-lease.lock.json")
}

/// 写入 DPAPI 加密的 Keyring 借用崩溃自愈日志。
pub fn write_keyring_lease_journal(
    data_dir: &std::path::Path,
    prev_keyring_raw: Option<&str>,
    prev_cli_inst_id: Option<&str>,
) -> Result<()> {
    let prev_keyring_raw_enc = match prev_keyring_raw {
        Some(raw) => Some(crate::core::storage::protect_secret(raw)?),
        None => None,
    };
    let journal = KeyringLeaseJournal {
        holder_pid: std::process::id(),
        created_at: chrono::Utc::now().timestamp(),
        prev_keyring_raw_enc,
        prev_cli_inst_id: prev_cli_inst_id.map(ToOwned::to_owned),
    };
    let bytes = serde_json::to_vec(&journal)?;
    atomic_write(&keyring_lease_journal_path(data_dir), &bytes)
}

/// 清理 Keyring 借用崩溃自愈日志。
pub fn clear_keyring_lease_journal(data_dir: &std::path::Path) {
    let _ = std::fs::remove_file(keyring_lease_journal_path(data_dir));
}

#[cfg(windows)]
pub(crate) fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
        fn GetExitCodeProcess(h_process: isize, lp_exit_code: *mut u32) -> i32;
        fn CloseHandle(h_object: isize) -> i32;
    }

    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle == 0 {
        return false;
    }
    let mut exit_code: u32 = 0;
    let ok = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
    unsafe {
        CloseHandle(handle);
    }
    ok != 0 && exit_code == STILL_ACTIVE
}

#[cfg(unix)]
pub(crate) fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    const EPERM: i32 = 1;
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let rc = unsafe { kill(pid as i32, 0) };
    if rc == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(EPERM)
}

#[cfg(not(any(windows, unix)))]
pub(crate) fn is_pid_alive(_pid: u32) -> bool {
    false
}

/// 若检测到上次 MCP 进程崩溃/强杀留下的 Keyring 暂借日志（锁被遗弃或持有者 PID 已退出），自动还原系统 Keyring 与 `cli installation_id`。
/// 调用方应已持有 `CrossProcessKeyringLock`。
pub fn recover_stale_keyring_lease_if_any(
    data_dir: &std::path::Path,
    mutex_was_abandoned: bool,
) -> bool {
    let path = keyring_lease_journal_path(data_dir);
    let Ok(bytes) = std::fs::read(&path) else {
        return false;
    };
    let Ok(journal) = serde_json::from_slice::<KeyringLeaseJournal>(&bytes) else {
        let _ = std::fs::remove_file(&path);
        return false;
    };
    if !mutex_was_abandoned
        && journal.holder_pid != std::process::id()
        && is_pid_alive(journal.holder_pid)
    {
        return false;
    }

    let mut restored = false;
    if let Some(ref enc) = journal.prev_keyring_raw_enc {
        if let Ok(raw) = crate::core::storage::unprotect_secret(enc) {
            if write_system_keyring_raw(&raw).is_ok() {
                restored = true;
            }
        }
    }
    if let Some(ref inst) = journal.prev_cli_inst_id {
        let _ = crate::core::fingerprint::write_agy_installation_id(inst);
        restored = true;
    }
    let _ = std::fs::remove_file(&path);
    if restored {
        tracing::warn!(
            stale_pid = journal.holder_pid,
            abandoned = mutex_was_abandoned,
            "recovered stale Keyring lease left by crashed/killed worker"
        );
    }
    restored
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::DeviceProfile;

    fn sample_account() -> AccountRecord {
        AccountRecord {
            id: "acc-1".into(),
            email: "demo@example.com".into(),
            name: None,
            token: OAuthToken {
                access_token: "ya29.demo".into(),
                refresh_token: "1//demo_refresh".into(),
                expiry_timestamp: 1_800_000_000,
                id_token: None,
                project_id: None,
                oauth_client_key: None,
            },
            bound_proxy_id: None,
            browser_profile_dir: None,
            device_profile: DeviceProfile::generate(),
            quota: None,
            disabled: false,
            disabled_reason: None,
            created_at: 1,
            last_used_at: None,
            notes: String::new(),
            cli_alias: String::new(),
            starred: false,
        }
    }

    #[test]
    fn unified_slot_wins_over_null_legacy_and_distinguishes_diagnostics() {
        let null_legacy = format!(
            "{GO_KEYRING_B64_PREFIX}{}",
            STANDARD.encode(r#"{"token":null,"aicode_scope_sign_out_attempted_at":1}"#)
        );
        let unified_json =
            serde_json::to_string(&build_unified_keyring_payload(&sample_account())).unwrap();
        let unified_raw = format!(
            "{GO_KEYRING_B64_PREFIX}{}",
            STANDARD.encode(unified_json.as_bytes())
        );

        match select_keyring_read_status(&[
            (KeyringSource::Unified, Some(unified_raw.clone())),
            (KeyringSource::Legacy, Some(null_legacy.clone())),
        ]) {
            KeyringReadStatus::Found { payload, source, .. } => {
                assert_eq!(source, KeyringSource::Unified);
                assert_eq!(payload.id_token_email.as_deref(), Some("demo@example.com"));
                assert_eq!(payload.unified, Some(true));
            }
            other => panic!("expected Found Unified, got {other:?}"),
        }

        // Legacy fallback works when Unified absent
        match select_keyring_read_status(&[
            (KeyringSource::Unified, None),
            (KeyringSource::Legacy, Some(unified_raw)),
        ]) {
            KeyringReadStatus::Found { source, .. } => assert_eq!(source, KeyringSource::Legacy),
            other => panic!("expected Found Legacy, got {other:?}"),
        }

        // NullToken distinguished from Missing and ParseError
        assert!(matches!(
            select_keyring_read_status(&[
                (KeyringSource::Unified, None),
                (KeyringSource::Legacy, Some(null_legacy)),
            ]),
            KeyringReadStatus::NullToken {
                source: KeyringSource::Legacy
            }
        ));
        assert!(matches!(
            select_keyring_read_status(&[(KeyringSource::Unified, None)]),
            KeyringReadStatus::Missing
        ));
        assert!(matches!(
            select_keyring_read_status(&[(KeyringSource::Unified, Some("not-json".into()))]),
            KeyringReadStatus::ParseError { .. }
        ));
    }

    #[test]
    fn unified_payload_matches_v243_schema_and_dual_raw_derivation_works() {
        let u = build_unified_keyring_payload(&sample_account());
        let uv: serde_json::Value = serde_json::to_value(&u).unwrap();
        assert_eq!(uv["unified"], true);
        assert_eq!(uv["auth_method"], "consumer");
        assert!(uv.get("aicode_scope_sign_out_attempted_at").is_none());
        assert!(uv["token"].get("expires_in").is_none());

        let (legacy_str, unified_str) =
            derive_legacy_and_unified_raws(&serde_json::to_string(&u).unwrap()).unwrap();
        let lv: serde_json::Value = serde_json::from_str(&legacy_str).unwrap();
        let uv2: serde_json::Value = serde_json::from_str(&unified_str).unwrap();
        assert!(lv.get("unified").is_none());
        assert!(lv.get("aicode_scope_sign_out_attempted_at").is_some());
        assert_eq!(uv2["unified"], true);
        assert_eq!(lv["token"]["refresh_token"], "1//demo_refresh");
        assert_eq!(uv2["token"]["refresh_token"], "1//demo_refresh");
    }
}
