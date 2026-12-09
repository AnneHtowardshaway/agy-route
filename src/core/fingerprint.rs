use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use rusqlite::{Connection, params};
use serde_json::{Map, Value};

use crate::core::keyring_win::{
    atomic_write, read_system_keyring_raw, write_system_keyring_raw,
};
use crate::core::models::{DeviceProfile, SwitchTarget};
use crate::core::storage::Store;

/// 获取 `agy` CLI 安装 ID 文件路径：`~/.gemini/antigravity-cli/installation_id`。
pub fn agy_installation_id_path() -> Result<PathBuf> {
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    Ok(home
        .join(".gemini")
        .join("antigravity-cli")
        .join("installation_id"))
}

/// 获取 Antigravity 2.x 独立桌面端安装 ID 文件路径：`~/.gemini/antigravity/installation_id`。
pub fn hub_installation_id_path() -> Result<PathBuf> {
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    Ok(home
        .join(".gemini")
        .join("antigravity")
        .join("installation_id"))
}

/// 获取 Antigravity 桌面端或 IDE 的 Electron userData 目录：
/// - Windows：`%APPDATA%\Antigravity`（或 `Antigravity IDE`）
/// - macOS：`~/Library/Application Support/Antigravity`（或 `Antigravity IDE`）
pub fn desktop_user_data_dir(target: SwitchTarget) -> Result<PathBuf> {
    #[cfg(windows)]
    let base_dir = PathBuf::from(
        std::env::var("APPDATA").context("无法读取 APPDATA 环境变量")?,
    );
    #[cfg(not(windows))]
    let base_dir = dirs::data_dir()
        .ok_or_else(|| anyhow!("无法定位系统用户数据目录 (Application Support)"))?;

    let folders: &[&str] = match target {
        SwitchTarget::Ide => &["Antigravity IDE", "antigravity-ide", "AntigravityIDE"],
        SwitchTarget::Classic | SwitchTarget::Agy => &["Antigravity", "antigravity"],
    };
    for name in folders {
        let p = base_dir.join(name);
        if p.exists() {
            return Ok(p);
        }
    }
    Ok(base_dir.join(folders[0]))
}

/// 获取 `%APPDATA%\Antigravity\machineid` 路径（36 字节标准 UUID）。
pub fn desktop_machineid_path(target: SwitchTarget) -> Result<PathBuf> {
    Ok(desktop_user_data_dir(target)?.join("machineid"))
}

/// 获取 `%APPDATA%\Antigravity\credential-user-scope` 路径（切号后必须清理以防凭据域残留）。
pub fn credential_user_scope_path(target: SwitchTarget) -> Result<PathBuf> {
    Ok(desktop_user_data_dir(target)?.join("credential-user-scope"))
}

/// 获取 `%APPDATA%\Antigravity\app_storage.json` 路径（Antigravity 2.x 独立版 UI/Onboarding 存储）。
pub fn app_storage_json_path(target: SwitchTarget) -> Result<PathBuf> {
    Ok(desktop_user_data_dir(target)?.join("app_storage.json"))
}

/// 获取 Antigravity 桌面端或 IDE 的 `storage.json` 路径。
pub fn storage_json_path(target: SwitchTarget) -> Result<PathBuf> {
    Ok(desktop_user_data_dir(target)?
        .join("User")
        .join("globalStorage")
        .join("storage.json"))
}

pub fn read_current_agy_installation_id() -> Option<String> {
    let p = agy_installation_id_path().ok()?;
    let s = std::fs::read_to_string(p).ok()?;
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// 原子写入 `agy` CLI 的 36 字节 `installation_id`（不追加多余换行，对齐原生文件大小）。
pub fn write_agy_installation_id(uuid_str: &str) -> Result<()> {
    let p = agy_installation_id_path()?;
    let clean = uuid_str.trim();
    atomic_write(&p, clean.as_bytes())
}

/// 原子写入 Antigravity 2.x 独立桌面端的 36 字节 `~/.gemini/antigravity/installation_id`。
pub fn write_hub_installation_id(uuid_str: &str) -> Result<()> {
    let p = hub_installation_id_path()?;
    let clean = uuid_str.trim();
    atomic_write(&p, clean.as_bytes())
}

/// 原子写入 `%APPDATA%\Antigravity\machineid`（36 字节标准 UUID，不追加尾换行）。
pub fn write_desktop_machineid(target: SwitchTarget, uuid_str: &str) -> Result<()> {
    let p = desktop_machineid_path(target)?;
    let clean = uuid_str.trim();
    atomic_write(&p, clean.as_bytes())
}

/// 切号冷切关闭 IDE 后，清理 Electron/Chromium 的跨账号持久化追踪态
/// （`Crashpad` 崩溃上报客户端 GUID、`Network`/`Cookies`/`Local Storage`/`Session Storage`/`IndexedDB`/`Cache` 等），
/// 同时严格保留 `User/`（用户设置、快捷键、扩展、工作区）、`Local State`（`os_crypt` 密钥）、`app_storage.json` 与 `machineid`。
pub fn clean_electron_tracking_state(target: SwitchTarget) -> usize {
    match desktop_user_data_dir(target) {
        Ok(dir) => clean_electron_tracking_state_at(&dir),
        Err(_) => 0,
    }
}

/// 底层可测试实现：在指定 Electron `userData` 根目录清理跨账号追踪态，返回实际移除的文件/目录条目数。
pub fn clean_electron_tracking_state_at(user_data_dir: &Path) -> usize {
    if !user_data_dir.is_dir() {
        return 0;
    }

    const TRACKING_DIRS: &[&str] = &[
        "Crashpad",
        "Network",
        "Local Storage",
        "Session Storage",
        "IndexedDB",
        "Cache",
        "Code Cache",
        "GPUCache",
        "DawnGraphiteCache",
        "DawnWebGPUCache",
        "Shared Dictionary",
        "Service Worker",
        "WebStorage",
        "blob_storage",
    ];

    const TRACKING_FILES: &[&str] = &[
        "Cookies",
        "Cookies-journal",
        "TransportSecurity",
        "Trust Tokens",
        "Trust Tokens-journal",
        "Network Persistent State",
        "Reporting and NEL",
        "Reporting and NEL-journal",
        "QuotaManager",
        "QuotaManager-journal",
    ];

    let mut removed = 0usize;
    for dir_name in TRACKING_DIRS {
        let p = user_data_dir.join(dir_name);
        if let Ok(meta) = std::fs::symlink_metadata(&p) {
            if meta.file_type().is_dir() && std::fs::remove_dir_all(&p).is_ok() {
                removed += 1;
            }
        }
    }
    for file_name in TRACKING_FILES {
        let p = user_data_dir.join(file_name);
        if let Ok(meta) = std::fs::symlink_metadata(&p) {
            if meta.file_type().is_file() && std::fs::remove_file(&p).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// 切号后清理 `%APPDATA%\Antigravity\credential-user-scope` 缓存文件（对齐 agy-powertools 防串号规范）。
pub fn clear_credential_user_scope(target: SwitchTarget) -> Result<bool> {
    let p = credential_user_scope_path(target)?;
    clear_credential_user_scope_at(&p)
}

pub fn clear_credential_user_scope_at(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => {
            std::fs::remove_file(path)
                .with_context(|| format!("清理 credential-user-scope 失败: {}", path.display()))?;
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("检查 credential-user-scope 失败: {}", path.display())),
    }
}

/// 同步 `%APPDATA%\Antigravity\app_storage.json` 中的登录用户名与 GCP ToS 标记，完整保留所有工作区与历史对话布局。
pub fn sync_app_storage_onboarding(
    target: SwitchTarget,
    email: &str,
    is_gcp_tos: bool,
) -> Result<bool> {
    let p = app_storage_json_path(target)?;
    sync_app_storage_onboarding_at(&p, email, is_gcp_tos)
}

pub fn sync_app_storage_onboarding_at(
    path: &Path,
    email: &str,
    is_gcp_tos: bool,
) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("读取 app_storage.json 失败: {}", path.display()))?;
    let trimmed = raw.trim_start_matches('\u{feff}');
    let mut root: Value = serde_json::from_str(trimmed)
        .with_context(|| format!("解析 app_storage.json 失败: {}", path.display()))?;
    let obj = root
        .as_object_mut()
        .ok_or_else(|| anyhow!("app_storage.json 根节点不是 JSON 对象"))?;
    let email_clean = email.trim().to_string();
    let gcp_str = if is_gcp_tos { "true" } else { "false" }.to_string();
    obj.insert(
        "agy.onboarding.lastLoginUsername".into(),
        Value::String(email_clean.clone()),
    );
    obj.insert(
        "agy.onboarding.lastLoginIsGcpTos".into(),
        Value::String(gcp_str.clone()),
    );
    obj.insert(
        "jetski.onboarding.lastLoginUsername".into(),
        Value::String(email_clean),
    );
    obj.insert(
        "jetski.onboarding.lastLoginIsGcpTos".into(),
        Value::String(gcp_str),
    );
    let serialized = serde_json::to_string_pretty(&root)?;
    atomic_write(&path.to_path_buf(), serialized.as_bytes())?;
    Ok(true)
}

/// 写入桌面端/IDE 的全套设备指纹（`storage.json`、`state.vscdb`、`machineid` 以及 `~/.gemini/antigravity/installation_id`）。
pub fn write_desktop_device_profile(target: SwitchTarget, profile: &DeviceProfile) -> Result<()> {
    let path = storage_json_path(target)?;
    write_storage_json_at(&path, profile)?;
    let _ = write_desktop_machineid(target, profile.effective_machine_uuid());
    if matches!(target, SwitchTarget::Classic) {
        let _ = write_hub_installation_id(profile.effective_hub_installation_id());
    }
    Ok(())
}

pub fn write_storage_json_at(path: &Path, profile: &DeviceProfile) -> Result<()> {
    let mut root: Value = if path.exists() {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("读取 storage.json 失败，已中止以防覆盖原配置: {}", path.display()))?;
        let trimmed = raw.trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            Value::Object(Map::new())
        } else {
            serde_json::from_str(trimmed).with_context(|| {
                format!(
                    "解析 storage.json 失败，已中止写入以防覆盖工作区状态: {}",
                    path.display()
                )
            })?
        }
    } else {
        Value::Object(Map::new())
    };

    let obj = root
        .as_object_mut()
        .ok_or_else(|| anyhow!("storage.json 根节点不是 JSON 对象"))?;

    // 兼容嵌套 telemetry 对象与扁平点号键两种读取路径
    if let Some(tel) = obj.get_mut("telemetry").and_then(|v| v.as_object_mut()) {
        tel.insert("machineId".into(), Value::String(profile.machine_id.clone()));
        tel.insert(
            "macMachineId".into(),
            Value::String(profile.mac_machine_id.clone()),
        );
        tel.insert(
            "devDeviceId".into(),
            Value::String(profile.dev_device_id.clone()),
        );
        tel.insert("sqmId".into(), Value::String(profile.sqm_id.clone()));
    }

    obj.insert(
        "telemetry.machineId".into(),
        Value::String(profile.machine_id.clone()),
    );
    obj.insert(
        "telemetry.macMachineId".into(),
        Value::String(profile.mac_machine_id.clone()),
    );
    obj.insert(
        "telemetry.devDeviceId".into(),
        Value::String(profile.dev_device_id.clone()),
    );
    obj.insert(
        "telemetry.sqmId".into(),
        Value::String(profile.sqm_id.clone()),
    );
    obj.insert(
        "storage.serviceMachineId".into(),
        Value::String(profile.dev_device_id.clone()),
    );

    let serialized = serde_json::to_string_pretty(&root)?;
    atomic_write(&path.to_path_buf(), serialized.as_bytes())?;

    // 若同目录存在 state.vscdb，则同步更新 storage.serviceMachineId
    if let Some(dir) = path.parent() {
        let db_path = dir.join("state.vscdb");
        if db_path.exists() {
            if let Ok(conn) = Connection::open(&db_path) {
                let _ = conn.busy_timeout(Duration::from_millis(2000));
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO ItemTable (key, value) VALUES ('storage.serviceMachineId', ?1)",
                    params![profile.dev_device_id],
                );
            }
        }
    }

    Ok(())
}

/// 首次接管本机前，自动把原机 Keyring、`installation_id`、`machineid`、`app_storage.json`、`storage.json` 留存为不可覆盖的基线备份。
/// 已存在早期基线时，仅补备新增的缺失项，绝不覆盖首次备份文件。
pub fn ensure_baseline_backup(store: &Store) -> Result<()> {
    let dir = store.baseline_dir();
    std::fs::create_dir_all(&dir)?;

    let cred_bak = dir.join("keyring_gemini_antigravity.json");
    if !cred_bak.exists() {
        if let Ok(Some(raw_cred)) = read_system_keyring_raw() {
            let _ = std::fs::write(&cred_bak, raw_cred);
        }
    }
    let agy_inst_bak = dir.join("agy_installation_id");
    if !agy_inst_bak.exists() {
        if let Ok(inst_path) = agy_installation_id_path() {
            if inst_path.exists() {
                let _ = std::fs::copy(&inst_path, &agy_inst_bak);
            }
        }
    }
    let hub_inst_bak = dir.join("hub_installation_id");
    if !hub_inst_bak.exists() {
        if let Ok(hub_path) = hub_installation_id_path() {
            if hub_path.exists() {
                let _ = std::fs::copy(&hub_path, &hub_inst_bak);
            }
        }
    }
    let mach_bak = dir.join("classic_machineid");
    if !mach_bak.exists() {
        if let Ok(mach_path) = desktop_machineid_path(SwitchTarget::Classic) {
            if mach_path.exists() {
                let _ = std::fs::copy(&mach_path, &mach_bak);
            }
        }
    }
    let app_stor_bak = dir.join("classic_app_storage.json");
    if !app_stor_bak.exists() {
        if let Ok(app_stor_path) = app_storage_json_path(SwitchTarget::Classic) {
            if app_stor_path.exists() {
                let _ = std::fs::copy(&app_stor_path, &app_stor_bak);
            }
        }
    }
    let stor_bak = dir.join("classic_storage.json");
    if !stor_bak.exists() {
        if let Ok(stor_path) = storage_json_path(SwitchTarget::Classic) {
            if stor_path.exists() {
                let _ = std::fs::copy(&stor_path, &stor_bak);
            }
        }
    }
    let db_bak = dir.join("classic_state.vscdb");
    if !db_bak.exists() {
        if let Ok(stor_path) = storage_json_path(SwitchTarget::Classic) {
            if let Some(parent) = stor_path.parent() {
                let db_path = parent.join("state.vscdb");
                if db_path.exists() {
                    let _ = std::fs::copy(&db_path, &db_bak);
                }
            }
        }
    }

    let marker = dir.join("baseline_captured.txt");
    if !marker.exists() {
        let now = chrono::Utc::now().to_rfc3339();
        std::fs::write(marker, format!("captured_at={now}\n"))?;
    }
    Ok(())
}

/// 一键无损回滚至首次接管前的本机基线状态。
pub fn restore_baseline(store: &Store) -> Result<Vec<String>> {
    let dir = store.baseline_dir();
    let mut restored = Vec::new();

    let cred_bak = dir.join("keyring_gemini_antigravity.json");
    if cred_bak.exists() {
        let raw = std::fs::read_to_string(&cred_bak)?;
        write_system_keyring_raw(&raw)?;
        let _ = clear_credential_user_scope(SwitchTarget::Classic);
        #[cfg(target_os = "macos")]
        restored.push("macOS Keychain (gemini / antigravity)".into());
        #[cfg(not(target_os = "macos"))]
        restored.push("Windows Credential Manager (gemini:antigravity)".into());
    }

    let inst_bak = dir.join("agy_installation_id");
    if inst_bak.exists() {
        let content = std::fs::read_to_string(&inst_bak)?;
        write_agy_installation_id(&content)?;
        restored.push("~/.gemini/antigravity-cli/installation_id".into());
    }

    let hub_inst_bak = dir.join("hub_installation_id");
    if hub_inst_bak.exists() {
        let content = std::fs::read_to_string(&hub_inst_bak)?;
        write_hub_installation_id(&content)?;
        restored.push("~/.gemini/antigravity/installation_id".into());
    }

    let mach_bak = dir.join("classic_machineid");
    if mach_bak.exists() {
        let content = std::fs::read_to_string(&mach_bak)?;
        write_desktop_machineid(SwitchTarget::Classic, &content)?;
        restored.push("Antigravity machineid".into());
    }

    let app_stor_bak = dir.join("classic_app_storage.json");
    if app_stor_bak.exists() {
        if let Ok(target_path) = app_storage_json_path(SwitchTarget::Classic) {
            let bytes = std::fs::read(&app_stor_bak)?;
            atomic_write(&target_path, &bytes)?;
            restored.push("Antigravity app_storage.json".into());
        }
    }

    let stor_bak = dir.join("classic_storage.json");
    if stor_bak.exists() {
        if let Ok(target_path) = storage_json_path(SwitchTarget::Classic) {
            let bytes = std::fs::read(&stor_bak)?;
            atomic_write(&target_path, &bytes)?;
            restored.push("Antigravity storage.json".into());
        }
    }

    let db_bak = dir.join("classic_state.vscdb");
    if db_bak.exists() {
        let running = crate::core::process::list_running_desktop_pids(SwitchTarget::Classic);
        if !running.is_empty() {
            anyhow::bail!(
                "检测到 Antigravity 桌面端仍在运行 (PID: {:?})，请先完全关闭桌面端后再回滚 state.vscdb，防止 WAL 重放损坏数据库",
                running
            );
        }
        if let Ok(target_path) = storage_json_path(SwitchTarget::Classic) {
            if let Some(parent) = target_path.parent() {
                let db_path = parent.join("state.vscdb");
                // 先清理残留 WAL / SHM 侧车，防止旧 WAL 帧覆盖恢复后的基线库导致损坏
                let _ = std::fs::remove_file(parent.join("state.vscdb-wal"));
                let _ = std::fs::remove_file(parent.join("state.vscdb-shm"));
                std::fs::copy(&db_bak, &db_path)?;
                restored.push("Antigravity state.vscdb".into());
            }
        }
    }

    Ok(restored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_json_fingerprint_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("ag_fp_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let p = tmp.join("storage.json");
        std::fs::write(&p, r#"{"telemetry":{"machineId":"old"},"keep":123}"#).unwrap();

        let dp = DeviceProfile::generate();
        write_storage_json_at(&p, &dp).unwrap();

        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["keep"], 123);
        assert_eq!(v["telemetry"]["devDeviceId"], dp.dev_device_id);
        assert_eq!(v["telemetry.machineId"], dp.machine_id);
        assert_eq!(v["storage.serviceMachineId"], dp.dev_device_id);

        // UTF-8 BOM 应正常剥离并保留原字段
        std::fs::write(&p, "\u{feff}{\"keep_bom\":456}").unwrap();
        write_storage_json_at(&p, &dp).unwrap();
        let v2: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v2["keep_bom"], 456);

        // 损坏 JSON 必须中止报错，绝不静默清空原文件
        std::fs::write(&p, "{corrupted json").unwrap();
        assert!(write_storage_json_at(&p, &dp).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{corrupted json");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn app_storage_sync_preserves_workspace_and_clears_scope() {
        let tmp = std::env::temp_dir().join(format!("ag_scope_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let app_stor = tmp.join("app_storage.json");
        std::fs::write(
            &app_stor,
            r#"{"projectsOrder":"[\"p1\"]","aux-pane-session":"{\"keep\":1}","jetski.onboarding.lastLoginUsername":"old@gmail.com"}"#,
        )
        .unwrap();
        let scope = tmp.join("credential-user-scope");
        std::fs::write(&scope, "u483f093c5084201e").unwrap();

        assert!(sync_app_storage_onboarding_at(&app_stor, "new@gmail.com", false).unwrap());
        assert!(clear_credential_user_scope_at(&scope).unwrap());
        assert!(!scope.exists());
        assert!(!clear_credential_user_scope_at(&scope).unwrap());

        let v: Value = serde_json::from_str(&std::fs::read_to_string(&app_stor).unwrap()).unwrap();
        assert_eq!(v["projectsOrder"], r#"["p1"]"#);
        assert_eq!(v["aux-pane-session"], r#"{"keep":1}"#);
        assert_eq!(v["agy.onboarding.lastLoginUsername"], "new@gmail.com");
        assert_eq!(v["jetski.onboarding.lastLoginUsername"], "new@gmail.com");
        assert_eq!(v["agy.onboarding.lastLoginIsGcpTos"], "false");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn electron_light_isolation_cleans_tracking_but_preserves_user_config_and_local_state() {
        let tmp = std::env::temp_dir().join(format!("ag_clean_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(tmp.join("User").join("globalStorage")).unwrap();
        std::fs::create_dir_all(tmp.join("Crashpad").join("reports")).unwrap();
        std::fs::create_dir_all(tmp.join("Network")).unwrap();
        std::fs::create_dir_all(tmp.join("Local Storage").join("leveldb")).unwrap();
        std::fs::create_dir_all(tmp.join("Session Storage")).unwrap();
        std::fs::create_dir_all(tmp.join("IndexedDB")).unwrap();
        std::fs::create_dir_all(tmp.join("Cache")).unwrap();

        std::fs::write(tmp.join("User").join("settings.json"), r#"{"theme":"dark"}"#).unwrap();
        std::fs::write(tmp.join("Local State"), r#"{"os_crypt":{"encrypted_key":"keep"}}"#).unwrap();
        std::fs::write(tmp.join("app_storage.json"), r#"{"projectsOrder":"[]"}"#).unwrap();
        std::fs::write(tmp.join("machineid"), "11111111-1111-4111-8111-111111111111").unwrap();
        std::fs::write(tmp.join("Crashpad").join("settings.dat"), b"guid").unwrap();
        std::fs::write(tmp.join("Network").join("Cookies"), b"cookie").unwrap();
        std::fs::write(tmp.join("Cookies"), b"legacy-cookie").unwrap();
        std::fs::write(tmp.join("TransportSecurity"), b"hsts").unwrap();

        let removed = clean_electron_tracking_state_at(&tmp);
        assert!(removed >= 8, "should remove tracking dirs/files, got {removed}");
        assert!(!tmp.join("Crashpad").exists());
        assert!(!tmp.join("Network").exists());
        assert!(!tmp.join("Local Storage").exists());
        assert!(!tmp.join("Session Storage").exists());
        assert!(!tmp.join("IndexedDB").exists());
        assert!(!tmp.join("Cache").exists());
        assert!(!tmp.join("Cookies").exists());
        assert!(!tmp.join("TransportSecurity").exists());

        // 必须完整保留用户配置、Local State 密钥、app_storage 与 machineid
        assert!(tmp.join("User").join("settings.json").is_file());
        assert!(tmp.join("Local State").is_file());
        assert!(tmp.join("app_storage.json").is_file());
        assert!(tmp.join("machineid").is_file());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
