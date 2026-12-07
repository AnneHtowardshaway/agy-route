use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rusqlite::{Connection, OptionalExtension, params};

use crate::core::models::{
    AccountRecord, AppSettings, BRIDGE_PORT_MAX, BRIDGE_PORT_MIN, BridgeMode, DeviceProfile,
    OAuthToken, ProbeResult, ProxyNode, QuotaSnapshot, SwitchEvent,
};

const DPAPI_PREFIX: &str = "dpapi_v1:";

/// 解析运行数据目录：优先 `AGY_ROUTE_DATA_DIR`（兼容旧 `AGY_SWITCH_DATA_DIR` / `AG_SWITCH_DATA_DIR`），
/// 默认 `%USERPROFILE%\.agy-route`；若新目录尚未建立且旧目录 `.agy-switch` 或 `.ag-switcher` 已存在，则平滑沿用旧目录防丢数据。
pub fn resolve_data_dir() -> Result<PathBuf> {
    for key in [
        "AGY_ROUTE_DATA_DIR",
        "AGY_SWITCH_DATA_DIR",
        "AG_SWITCH_DATA_DIR",
    ] {
        if let Ok(custom) = std::env::var(key) {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                return Ok(PathBuf::from(trimmed));
            }
        }
    }
    let home = dirs::home_dir().ok_or_else(|| anyhow!("无法定位用户主目录"))?;
    let primary = home.join(".agy-route");
    if primary.exists() {
        return Ok(primary);
    }
    for legacy_name in [".agy-switch", ".ag-switcher"] {
        let legacy = home.join(legacy_name);
        if legacy.exists() {
            return Ok(legacy);
        }
    }
    Ok(primary)
}

/// 敏感字段本地保护：在 Windows 上通过当前用户作用域 DPAPI 加密，避免明文落盘。
pub fn protect_secret(plain: &str) -> Result<String> {
    if plain.is_empty() || plain.starts_with(DPAPI_PREFIX) {
        return Ok(plain.to_string());
    }
    #[cfg(windows)]
    {
        let encrypted = win_dpapi::protect(plain.as_bytes())?;
        Ok(format!("{DPAPI_PREFIX}{}", STANDARD.encode(encrypted)))
    }
    #[cfg(not(windows))]
    {
        Ok(plain.to_string())
    }
}

pub fn unprotect_secret(stored: &str) -> Result<String> {
    if stored.is_empty() {
        return Ok(String::new());
    }
    let Some(b64) = stored.strip_prefix(DPAPI_PREFIX) else {
        return Ok(stored.to_string());
    };
    #[cfg(windows)]
    {
        let raw = STANDARD
            .decode(b64)
            .context("Base64 解码 DPAPI 密文失败")?;
        let plain = win_dpapi::unprotect(&raw)?;
        String::from_utf8(plain).context("DPAPI 解密结果不是合法 UTF-8")
    }
    #[cfg(not(windows))]
    {
        let _ = b64;
        bail!("非 Windows 平台无法解密 DPAPI 密文")
    }
}

#[cfg(windows)]
mod win_dpapi {
    use anyhow::{Result, bail};
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;

    pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
        let mut input = data.to_vec();
        let in_blob = DataBlob {
            cb_data: input.len() as u32,
            pb_data: input.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            bail!("CryptProtectData 失败: {}", std::io::Error::last_os_error());
        }
        let result = unsafe {
            let v = if out_blob.pb_data.is_null() || out_blob.cb_data == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
            };
            if !out_blob.pb_data.is_null() {
                LocalFree(out_blob.pb_data as *mut c_void);
            }
            v
        };
        Ok(result)
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
        let mut input = data.to_vec();
        let in_blob = DataBlob {
            cb_data: input.len() as u32,
            pb_data: input.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            bail!(
                "CryptUnprotectData 失败: {}",
                std::io::Error::last_os_error()
            );
        }
        let result = unsafe {
            let v = if out_blob.pb_data.is_null() || out_blob.cb_data == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
            };
            if !out_blob.pb_data.is_null() {
                LocalFree(out_blob.pb_data as *mut c_void);
            }
            v
        };
        Ok(result)
    }
}

/// 本地控制面 HTTP API（`127.0.0.1:18920`）共享鉴权令牌文件路径。
pub fn control_token_path(data_dir: &Path) -> PathBuf {
    data_dir.join("control.token")
}

fn is_valid_control_token(raw: &str) -> bool {
    raw.len() >= 32
        && raw.len() <= 128
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// 读取已存在的本地控制面鉴权令牌（供 CLI / 单实例唤醒使用）。
pub fn read_control_token(data_dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(control_token_path(data_dir)).ok()?;
    let trimmed = raw.trim();
    if is_valid_control_token(trimmed) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// 确保 `<data_dir>/control.token` 存在高熵随机鉴权令牌（守护进程启动时调用）。
pub fn ensure_control_token(data_dir: &Path) -> Result<String> {
    if let Some(existing) = read_control_token(data_dir) {
        return Ok(existing);
    }
    std::fs::create_dir_all(data_dir)?;
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let path = control_token_path(data_dir);
    crate::core::keyring_win::atomic_write(&path, token.as_bytes())
        .with_context(|| format!("写入控制面鉴权令牌失败: {}", path.display()))?;
    Ok(token)
}

/// 旧库把 `bound_proxy_id` 建成列级 UNIQUE，SQLite 无法直接 ALTER 去掉。
/// 重建 accounts 表，保留邮箱唯一，允许多号共用同一出口。
fn drop_bound_proxy_unique(conn: &Connection) -> Result<()> {
    let ddl: String = conn.query_row(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'accounts'",
        [],
        |row| row.get(0),
    )?;
    if !ddl.to_ascii_lowercase().contains("bound_proxy_id text unique") {
        return Ok(());
    }
    conn.execute_batch(
        "
        PRAGMA foreign_keys = OFF;
        BEGIN;
        CREATE TABLE accounts_shared (
            id TEXT PRIMARY KEY,
            email TEXT NOT NULL UNIQUE COLLATE NOCASE,
            name TEXT,
            access_token_enc TEXT NOT NULL,
            refresh_token_enc TEXT NOT NULL,
            expiry_timestamp INTEGER NOT NULL DEFAULT 0,
            id_token_enc TEXT,
            project_id TEXT,
            oauth_client_key TEXT,
            bound_proxy_id TEXT,
            device_profile_json TEXT NOT NULL,
            quota_json TEXT,
            disabled INTEGER NOT NULL DEFAULT 0,
            disabled_reason TEXT,
            created_at INTEGER NOT NULL,
            last_used_at INTEGER,
            notes TEXT NOT NULL DEFAULT '',
            browser_profile_dir TEXT,
            cli_alias TEXT NOT NULL DEFAULT '',
            FOREIGN KEY (bound_proxy_id) REFERENCES proxies(id) ON DELETE SET NULL
        );
        INSERT INTO accounts_shared (
            id, email, name, access_token_enc, refresh_token_enc, expiry_timestamp,
            id_token_enc, project_id, oauth_client_key, bound_proxy_id,
            device_profile_json, quota_json, disabled, disabled_reason,
            created_at, last_used_at, notes, browser_profile_dir, cli_alias
        )
        SELECT
            id, email, name, access_token_enc, refresh_token_enc, expiry_timestamp,
            id_token_enc, project_id, oauth_client_key, bound_proxy_id,
            device_profile_json, quota_json, disabled, disabled_reason,
            created_at, last_used_at, notes, browser_profile_dir, cli_alias
        FROM accounts;
        DROP TABLE accounts;
        ALTER TABLE accounts_shared RENAME TO accounts;
        COMMIT;
        PRAGMA foreign_keys = ON;
        ",
    )?;
    Ok(())
}

/// 持久化仓储（每次操作按需打开连接或复用短事务，开启 WAL + 2s busy_timeout，支持 GUI 与 CLI 并发安全读写）。
#[derive(Clone, Debug)]
pub struct Store {
    data_dir: PathBuf,
    db_path: PathBuf,
}

impl Store {
    pub fn open_default() -> Result<Self> {
        let dir = resolve_data_dir()?;
        Self::open_in(&dir)
    }

    pub fn open_in(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)
            .with_context(|| format!("创建数据目录失败: {}", data_dir.display()))?;
        std::fs::create_dir_all(data_dir.join("backups").join("baseline"))?;
        std::fs::create_dir_all(data_dir.join("logs"))?;
        let primary_db = data_dir.join("agy-route.db");
        let db_path = if primary_db.exists() {
            primary_db
        } else {
            ["agy-switch.db", "ag-switch.db"]
                .iter()
                .map(|name| data_dir.join(name))
                .find(|p| p.exists())
                .unwrap_or(primary_db)
        };
        let store = Self {
            data_dir: data_dir.to_path_buf(),
            db_path,
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// 定位已存在的本地 SQLite 数据库路径（只读快速查询用，不建目录、不建表）。
    pub fn resolve_existing_db_path() -> Option<PathBuf> {
        let data_dir = resolve_data_dir().ok()?;
        for name in ["agy-route.db", "agy-switch.db", "ag-switch.db"] {
            let p = data_dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }

    /// 供 `agy-route-cli statusline` 高频（~300ms）使用的纯只读快速查询：
    /// 单次 `SQLITE_OPEN_READ_ONLY` 连接、`150ms` busy_timeout、不跑建表/迁移、不做 DPAPI 解密，绝不与后台守护争抢写锁。
    pub fn read_statusline_account_info_fast(
        email: &str,
    ) -> Option<(String, Option<QuotaSnapshot>, Option<(String, u16)>)> {
        let db_path = Self::resolve_existing_db_path()?;
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(&db_path, flags).ok()?;
        let _ = conn.busy_timeout(Duration::from_millis(150));

        let row: Option<(
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i64>,
            Option<i64>,
        )> = conn
            .query_row(
                "SELECT a.email, a.quota_json, p.name, p.bridge_mode, p.local_port, p.external_port \
                 FROM accounts a \
                 LEFT JOIN proxies p ON a.bound_proxy_id = p.id \
                 WHERE lower(a.email) = lower(?1) LIMIT 1",
                params![email],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten();

        let (acc_email, quota_json, p_name, p_mode, p_local, p_ext) = row?;
        let quota = quota_json
            .as_deref()
            .and_then(|s| serde_json::from_str::<QuotaSnapshot>(s).ok());
        let proxy_info = p_name.and_then(|name| {
            let is_external = p_mode
                .as_deref()
                .is_some_and(|m| m.eq_ignore_ascii_case("external"));
            let port = if is_external {
                p_ext.or(p_local)
            } else {
                p_local
            };
            port.and_then(|v| u16::try_from(v).ok()).map(|p| (name, p))
        });
        Some((acc_email, quota, proxy_info))
    }

    pub fn baseline_dir(&self) -> PathBuf {
        self.data_dir.join("backups").join("baseline")
    }

    fn conn(&self) -> Result<Connection> {
        let conn = Connection::open(&self.db_path)
            .with_context(|| format!("打开数据库失败: {}", self.db_path.display()))?;
        conn.busy_timeout(Duration::from_millis(5000))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        Ok(conn)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn()?;
        conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS proxies (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                local_port INTEGER NOT NULL UNIQUE,
                upstream_url_enc TEXT NOT NULL,
                local_hop TEXT,
                prefer_ipv6_local_dns INTEGER NOT NULL DEFAULT 0,
                nature TEXT NOT NULL DEFAULT '',
                enabled INTEGER NOT NULL DEFAULT 1,
                bridge_mode TEXT NOT NULL DEFAULT 'managed',
                external_port INTEGER,
                country_code TEXT,
                isp TEXT,
                external_relay TEXT,
                source TEXT NOT NULL DEFAULT 'manual',
                last_egress_ip TEXT,
                last_latency_ms INTEGER,
                hk_redirected INTEGER,
                last_checked_at INTEGER,
                last_error TEXT,
                notes TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS accounts (
                id TEXT PRIMARY KEY,
                email TEXT NOT NULL UNIQUE COLLATE NOCASE,
                name TEXT,
                access_token_enc TEXT NOT NULL,
                refresh_token_enc TEXT NOT NULL,
                expiry_timestamp INTEGER NOT NULL DEFAULT 0,
                id_token_enc TEXT,
                project_id TEXT,
                oauth_client_key TEXT,
                bound_proxy_id TEXT,
                device_profile_json TEXT NOT NULL,
                quota_json TEXT,
                disabled INTEGER NOT NULL DEFAULT 0,
                disabled_reason TEXT,
                created_at INTEGER NOT NULL,
                last_used_at INTEGER,
                notes TEXT NOT NULL DEFAULT '',
                browser_profile_dir TEXT,
                cli_alias TEXT NOT NULL DEFAULT '',
                FOREIGN KEY (bound_proxy_id) REFERENCES proxies(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS switch_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                account_id TEXT NOT NULL,
                email TEXT NOT NULL,
                target TEXT NOT NULL,
                proxy_id TEXT,
                local_port INTEGER,
                success INTEGER NOT NULL,
                message TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS quota_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                account_id TEXT NOT NULL,
                tier TEXT,
                snapshot_json TEXT NOT NULL,
                fetched_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );
            ",
        )?;

        // 无损幂等列迁移：兼容旧版 ag-switch.db
        for alter in [
            "ALTER TABLE proxies ADD COLUMN bridge_mode TEXT NOT NULL DEFAULT 'managed'",
            "ALTER TABLE proxies ADD COLUMN external_port INTEGER",
            "ALTER TABLE proxies ADD COLUMN country_code TEXT",
            "ALTER TABLE proxies ADD COLUMN isp TEXT",
            "ALTER TABLE proxies ADD COLUMN external_relay TEXT",
            "ALTER TABLE proxies ADD COLUMN source TEXT NOT NULL DEFAULT 'manual'",
            "ALTER TABLE accounts ADD COLUMN browser_profile_dir TEXT",
            "ALTER TABLE accounts ADD COLUMN cli_alias TEXT NOT NULL DEFAULT ''",
        ] {
            let _ = conn.execute(alter, []);
        }
        drop_bound_proxy_unique(&conn)?;
        Ok(())
    }

    // ---------- Settings ----------

    pub fn load_settings(&self) -> Result<AppSettings> {
        let conn = self.conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = 'main'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(s) => Ok(serde_json::from_str(&s).unwrap_or_default()),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let conn = self.conn()?;
        let json = serde_json::to_string_pretty(settings)?;
        conn.execute(
            "INSERT OR REPLACE INTO app_settings (key, value_json) VALUES ('main', ?1)",
            params![json],
        )?;
        Ok(())
    }

    // ---------- Proxies ----------

    pub fn list_proxies(&self) -> Result<Vec<ProxyNode>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, local_port, upstream_url_enc, local_hop, prefer_ipv6_local_dns,
                    nature, enabled, bridge_mode, external_port, country_code, isp, external_relay,
                    source, last_egress_ip, last_latency_ms, hk_redirected,
                    last_checked_at, last_error, notes
             FROM proxies ORDER BY local_port ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let upstream_enc: String = row.get(3)?;
            let bridge_mode_str: String = row.get(8)?;
            let hk: Option<i64> = row.get(16)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, u16>(2)?,
                upstream_enc,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)? != 0,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)? != 0,
                BridgeMode::from_str_loose(&bridge_mode_str),
                row.get::<_, Option<u16>>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, Option<String>>(11)?,
                row.get::<_, Option<String>>(12)?,
                row.get::<_, String>(13)?,
                row.get::<_, Option<String>>(14)?,
                row.get::<_, Option<u64>>(15)?,
                hk.map(|v| v != 0),
                row.get::<_, Option<i64>>(17)?,
                row.get::<_, Option<String>>(18)?,
                row.get::<_, String>(19)?,
            ))
        })?;
        let mut out = Vec::new();
        for item in rows {
            let (
                id,
                name,
                local_port,
                upstream_enc,
                local_hop,
                prefer_ipv6_local_dns,
                nature,
                enabled,
                bridge_mode,
                external_port,
                country_code,
                isp,
                external_relay,
                source,
                last_egress_ip,
                last_latency_ms,
                hk_redirected,
                last_checked_at,
                last_error,
                notes,
            ) = item?;
            let upstream_url = unprotect_secret(&upstream_enc)?;
            out.push(ProxyNode {
                id,
                name,
                local_port,
                upstream_url,
                local_hop,
                prefer_ipv6_local_dns,
                nature,
                enabled,
                bridge_mode,
                external_port,
                country_code,
                isp,
                external_relay,
                source,
                last_egress_ip,
                last_latency_ms,
                hk_redirected,
                last_checked_at,
                last_error,
                notes,
            });
        }
        Ok(out)
    }

    pub fn get_proxy(&self, id: &str) -> Result<Option<ProxyNode>> {
        let all = self.list_proxies()?;
        Ok(all.into_iter().find(|p| p.id == id))
    }

    pub fn allocate_free_port(&self) -> Result<u16> {
        let used: std::collections::HashSet<u16> = self
            .list_proxies()?
            .into_iter()
            .map(|p| p.local_port)
            .collect();
        for port in BRIDGE_PORT_MIN..=BRIDGE_PORT_MAX {
            if !used.contains(&port) {
                return Ok(port);
            }
        }
        bail!("本地桥接端口段 {BRIDGE_PORT_MIN}-{BRIDGE_PORT_MAX} 已全部占满")
    }

    pub fn upsert_proxy(&self, node: &ProxyNode) -> Result<()> {
        let conn = self.conn()?;
        let upstream_enc = protect_secret(&node.upstream_url)?;
        let hk_int = node.hk_redirected.map(|b| if b { 1i64 } else { 0i64 });
        conn.execute(
            "INSERT INTO proxies (
                id, name, local_port, upstream_url_enc, local_hop, prefer_ipv6_local_dns,
                nature, enabled, bridge_mode, external_port, country_code, isp, external_relay,
                source, last_egress_ip, last_latency_ms, hk_redirected,
                last_checked_at, last_error, notes
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                local_port = excluded.local_port,
                upstream_url_enc = excluded.upstream_url_enc,
                local_hop = excluded.local_hop,
                prefer_ipv6_local_dns = excluded.prefer_ipv6_local_dns,
                nature = excluded.nature,
                enabled = excluded.enabled,
                bridge_mode = excluded.bridge_mode,
                external_port = excluded.external_port,
                country_code = excluded.country_code,
                isp = excluded.isp,
                external_relay = excluded.external_relay,
                source = excluded.source,
                last_egress_ip = excluded.last_egress_ip,
                last_latency_ms = excluded.last_latency_ms,
                hk_redirected = excluded.hk_redirected,
                last_checked_at = excluded.last_checked_at,
                last_error = excluded.last_error,
                notes = excluded.notes",
            params![
                node.id,
                node.name,
                node.local_port,
                upstream_enc,
                node.local_hop,
                if node.prefer_ipv6_local_dns { 1 } else { 0 },
                node.nature,
                if node.enabled { 1 } else { 0 },
                node.bridge_mode.as_str(),
                node.external_port,
                node.country_code,
                node.isp,
                node.external_relay,
                node.source,
                node.last_egress_ip,
                node.last_latency_ms,
                hk_int,
                node.last_checked_at,
                node.last_error,
                node.notes,
            ],
        )?;
        Ok(())
    }

    pub fn update_proxy_probe(&self, res: &ProbeResult) -> Result<()> {
        let conn = self.conn()?;
        let hk_int = res.hk_redirected.map(|b| if b { 1i64 } else { 0i64 });
        let err = if res.ok { None } else { Some(res.detail.as_str()) };
        conn.execute(
            "UPDATE proxies
             SET last_egress_ip = COALESCE(?2, last_egress_ip),
                 last_latency_ms = ?3,
                 hk_redirected = COALESCE(?4, hk_redirected),
                 last_checked_at = ?5,
                 last_error = ?6
             WHERE id = ?1",
            params![
                res.proxy_id,
                res.egress_ip,
                res.latency_ms,
                hk_int,
                res.checked_at,
                err,
            ],
        )?;
        Ok(())
    }

    pub fn delete_proxy(&self, id: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM proxies WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ---------- Accounts ----------

    pub fn list_accounts(&self) -> Result<Vec<AccountRecord>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, email, name, access_token_enc, refresh_token_enc, expiry_timestamp,
                    id_token_enc, project_id, oauth_client_key, bound_proxy_id,
                    device_profile_json, quota_json, disabled, disabled_reason,
                    created_at, last_used_at, notes, browser_profile_dir, cli_alias
             FROM accounts ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, String>(10)?,
                row.get::<_, Option<String>>(11)?,
                row.get::<_, i64>(12)? != 0,
                row.get::<_, Option<String>>(13)?,
                row.get::<_, i64>(14)?,
                row.get::<_, Option<i64>>(15)?,
                row.get::<_, String>(16)?,
                row.get::<_, Option<String>>(17)?,
                row.get::<_, String>(18).unwrap_or_default(),
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (
                id,
                email,
                name,
                access_enc,
                refresh_enc,
                expiry_timestamp,
                id_token_enc,
                project_id,
                oauth_client_key,
                bound_proxy_id,
                dev_json,
                quota_json,
                disabled,
                disabled_reason,
                created_at,
                last_used_at,
                notes,
                browser_profile_dir,
                cli_alias,
            ) = r?;
            let access_token = unprotect_secret(&access_enc)?;
            let refresh_token = unprotect_secret(&refresh_enc)?;
            let id_token = match id_token_enc {
                Some(v) => Some(unprotect_secret(&v)?),
                None => None,
            };
            let device_profile: DeviceProfile =
                serde_json::from_str(&dev_json).unwrap_or_else(|_| DeviceProfile::generate());
            let quota: Option<QuotaSnapshot> = quota_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok());
            out.push(AccountRecord {
                id,
                email,
                name,
                token: OAuthToken {
                    access_token,
                    refresh_token,
                    expiry_timestamp,
                    id_token,
                    project_id,
                    oauth_client_key,
                },
                bound_proxy_id,
                browser_profile_dir,
                device_profile,
                quota,
                disabled,
                disabled_reason,
                created_at,
                last_used_at,
                notes,
                cli_alias,
            });
        }
        Ok(out)
    }

    pub fn get_account(&self, id: &str) -> Result<Option<AccountRecord>> {
        Ok(self.list_accounts()?.into_iter().find(|a| a.id == id))
    }

    pub fn find_account_by_email(&self, email: &str) -> Result<Option<AccountRecord>> {
        let lower = email.trim().to_ascii_lowercase();
        Ok(self
            .list_accounts()?
            .into_iter()
            .find(|a| a.email.to_ascii_lowercase() == lower))
    }

    pub fn upsert_account(&self, acc: &AccountRecord) -> Result<()> {
        let conn = self.conn()?;
        // 同一干净出口允许多个账号共用。
        let access_enc = protect_secret(&acc.token.access_token)?;
        let refresh_enc = protect_secret(&acc.token.refresh_token)?;
        let id_token_enc = match acc.token.id_token.as_deref() {
            Some(v) if !v.is_empty() => Some(protect_secret(v)?),
            _ => None,
        };
        let dev_json = serde_json::to_string(&acc.device_profile)?;
        let quota_json = acc
            .quota
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;

        conn.execute(
            "INSERT INTO accounts (
                id, email, name, access_token_enc, refresh_token_enc, expiry_timestamp,
                id_token_enc, project_id, oauth_client_key, bound_proxy_id,
                device_profile_json, quota_json, disabled, disabled_reason,
                created_at, last_used_at, notes, browser_profile_dir, cli_alias
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)
            ON CONFLICT(id) DO UPDATE SET
                email = excluded.email,
                name = excluded.name,
                access_token_enc = excluded.access_token_enc,
                refresh_token_enc = excluded.refresh_token_enc,
                expiry_timestamp = excluded.expiry_timestamp,
                id_token_enc = excluded.id_token_enc,
                project_id = excluded.project_id,
                oauth_client_key = excluded.oauth_client_key,
                bound_proxy_id = excluded.bound_proxy_id,
                device_profile_json = excluded.device_profile_json,
                quota_json = excluded.quota_json,
                disabled = excluded.disabled,
                disabled_reason = excluded.disabled_reason,
                last_used_at = excluded.last_used_at,
                notes = excluded.notes,
                browser_profile_dir = excluded.browser_profile_dir,
                cli_alias = excluded.cli_alias",
            params![
                acc.id,
                acc.email.trim(),
                acc.name,
                access_enc,
                refresh_enc,
                acc.token.expiry_timestamp,
                id_token_enc,
                acc.token.project_id,
                acc.token.oauth_client_key,
                acc.bound_proxy_id,
                dev_json,
                quota_json,
                if acc.disabled { 1 } else { 0 },
                acc.disabled_reason,
                acc.created_at,
                acc.last_used_at,
                acc.notes,
                acc.browser_profile_dir,
                acc.cli_alias.trim().to_ascii_lowercase(),
            ],
        )?;
        Ok(())
    }

    pub fn bind_account_proxy(&self, account_id: &str, proxy_id: Option<&str>) -> Result<()> {
        let mut acc = self
            .get_account(account_id)?
            .ok_or_else(|| anyhow!("账号不存在: {account_id}"))?;
        if let Some(pid) = proxy_id {
            if self.get_proxy(pid)?.is_none() {
                bail!("出口代理不存在: {pid}");
            }
        }
        acc.bound_proxy_id = proxy_id.map(str::to_string);
        self.upsert_account(&acc)
    }

    pub fn bind_account_browser_profile(
        &self,
        account_id: &str,
        profile_dir: Option<&str>,
    ) -> Result<()> {
        let mut acc = self
            .get_account(account_id)?
            .ok_or_else(|| anyhow!("账号不存在: {account_id}"))?;
        acc.browser_profile_dir = profile_dir
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        self.upsert_account(&acc)
    }

    pub fn update_account_notes(&self, account_id: &str, notes: &str) -> Result<()> {
        let conn = self.conn()?;
        let affected = conn.execute(
            "UPDATE accounts SET notes = ?1 WHERE id = ?2",
            params![notes.trim(), account_id],
        )?;
        if affected == 0 {
            bail!("账号不存在: {account_id}");
        }
        Ok(())
    }

    /// 局部更新账号 OAuth 令牌字段（不覆盖并发修改的备注、别名、禁用状态或绑定代理）。
    pub fn update_account_token_only(&self, account_id: &str, token: &OAuthToken) -> Result<()> {
        let conn = self.conn()?;
        let access_enc = protect_secret(&token.access_token)?;
        let refresh_enc = protect_secret(&token.refresh_token)?;
        let id_enc = match token.id_token.as_deref() {
            Some(v) if !v.is_empty() => Some(protect_secret(v)?),
            _ => None,
        };
        let affected = conn.execute(
            "UPDATE accounts
             SET access_token_enc = ?1,
                 refresh_token_enc = ?2,
                 expiry_timestamp = ?3,
                 id_token_enc = ?4,
                 project_id = ?5,
                 oauth_client_key = ?6
             WHERE id = ?7",
            params![
                access_enc,
                refresh_enc,
                token.expiry_timestamp,
                id_enc,
                token.project_id,
                token.oauth_client_key,
                account_id,
            ],
        )?;
        if affected == 0 {
            bail!("账号不存在: {account_id}");
        }
        Ok(())
    }

    /// 局部更新账号最后使用时间戳（避免整行 upsert 覆盖并发刷新/编辑）。
    pub fn touch_account_last_used(&self, account_id: &str, ts: i64) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE accounts SET last_used_at = ?1 WHERE id = ?2",
            params![ts, account_id],
        )?;
        Ok(())
    }

    pub fn update_account_cli_alias(&self, account_id: &str, raw_alias: &str) -> Result<String> {
        let alias = crate::core::cli_shims::normalize_cli_alias(raw_alias)?;
        let mut conn = self.conn()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if !alias.is_empty() {
            let conflict: Option<String> = tx
                .query_row(
                    "SELECT email FROM accounts WHERE id != ?1 AND LOWER(cli_alias) = LOWER(?2) LIMIT 1",
                    params![account_id, alias],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(email) = conflict {
                bail!("短别名 \"{alias}\" 已被 {email} 占用");
            }
        }
        let affected = tx.execute(
            "UPDATE accounts SET cli_alias = ?1 WHERE id = ?2",
            params![alias, account_id],
        )?;
        if affected == 0 {
            bail!("账号不存在: {account_id}");
        }
        tx.commit()?;
        Ok(alias)
    }

    pub fn save_quota_snapshot(&self, account_id: &str, snapshot: &QuotaSnapshot) -> Result<()> {
        let mut conn = self.conn()?;
        let snap_json = serde_json::to_string(snapshot)?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let affected = tx.execute(
            "UPDATE accounts SET quota_json = ?1 WHERE id = ?2",
            params![snap_json, account_id],
        )?;
        if affected == 0 {
            bail!("账号不存在: {account_id}");
        }
        tx.execute(
            "INSERT INTO quota_history (account_id, tier, snapshot_json, fetched_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                account_id,
                snapshot.subscription_tier,
                snap_json,
                snapshot.fetched_at,
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_account(&self, id: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM accounts WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ---------- Switch Audit Log ----------

    pub fn record_switch_event(
        &self,
        account_id: &str,
        email: &str,
        target: &str,
        proxy_id: Option<&str>,
        local_port: Option<u16>,
        success: bool,
        message: &str,
    ) -> Result<()> {
        let conn = self.conn()?;
        let now = chrono::Utc::now().timestamp();
        conn.execute(
            "INSERT INTO switch_events (account_id, email, target, proxy_id, local_port, success, message, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                account_id,
                email,
                target,
                proxy_id,
                local_port,
                if success { 1 } else { 0 },
                message,
                now,
            ],
        )?;
        // 清理 90 天前的旧记录
        let cutoff = now - 90 * 86400;
        let _ = conn.execute("DELETE FROM switch_events WHERE created_at < ?1", params![cutoff]);
        Ok(())
    }

    pub fn list_switch_events(&self, limit: usize) -> Result<Vec<SwitchEvent>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, account_id, email, target, proxy_id, local_port, success, message, created_at
             FROM switch_events ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(SwitchEvent {
                id: row.get(0)?,
                account_id: row.get(1)?,
                email: row.get(2)?,
                target: row.get(3)?,
                proxy_id: row.get(4)?,
                local_port: row.get(5)?,
                success: row.get::<_, i64>(6)? != 0,
                message: row.get(7)?,
                created_at: row.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip_and_strict_one_to_one_binding() {
        let tmp = std::env::temp_dir().join(format!("agy_route_test_{}", uuid::Uuid::new_v4()));
        let store = Store::open_in(&tmp).expect("open store");

        let p1 = ProxyNode {
            id: "p1".into(),
            name: "test-us".into(),
            local_port: 10901,
            upstream_url: "socks5://user:secret_pass@1.2.3.4:12324".into(),
            local_hop: Some("127.0.0.1:10808".into()),
            prefer_ipv6_local_dns: false,
            nature: "US".into(),
            enabled: true,
            bridge_mode: BridgeMode::Managed,
            external_port: Some(10812),
            country_code: Some("US".into()),
            isp: Some("Demo ISP".into()),
            external_relay: None,
            source: "manual".into(),
            last_egress_ip: None,
            last_latency_ms: None,
            hk_redirected: None,
            last_checked_at: None,
            last_error: None,
            notes: String::new(),
        };
        store.upsert_proxy(&p1).expect("upsert proxy");
        let loaded_p = store.get_proxy("p1").unwrap().unwrap();
        assert_eq!(loaded_p.upstream_url, p1.upstream_url);

        let a1 = AccountRecord {
            id: "a1".into(),
            email: "first@gmail.com".into(),
            name: Some("First".into()),
            token: OAuthToken {
                access_token: "ya29.acc1".into(),
                refresh_token: "1//ref1".into(),
                expiry_timestamp: 1800000000,
                id_token: None,
                project_id: Some("proj-1".into()),
                oauth_client_key: Some("antigravity_enterprise".into()),
            },
            bound_proxy_id: Some("p1".into()),
            browser_profile_dir: None,
            device_profile: DeviceProfile::generate(),
            quota: None,
            disabled: false,
            disabled_reason: None,
            created_at: 1700000000,
            last_used_at: None,
            notes: String::new(),
            cli_alias: String::new(),
        };
        store.upsert_account(&a1).expect("upsert a1");

        let a2 = AccountRecord {
            id: "a2".into(),
            email: "second@gmail.com".into(),
            bound_proxy_id: Some("p1".into()),
            ..a1.clone()
        };
        store.upsert_account(&a2).expect("同一出口允许多号共用");
        let loaded_a2 = store.get_account("a2").unwrap().unwrap();
        assert_eq!(loaded_a2.bound_proxy_id.as_deref(), Some("p1"));

        let loaded_a1 = store.get_account("a1").unwrap().unwrap();
        assert_eq!(loaded_a1.token.refresh_token, "1//ref1");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn legacy_unique_bound_proxy_migration_preserves_browser_profile_and_cli_alias() {
        let tmp = std::env::temp_dir().join(format!("ag_legacy_mig_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("ag-switch.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            let dp_json = serde_json::to_string(&DeviceProfile::generate()).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE proxies (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL UNIQUE,
                    upstream_url TEXT NOT NULL,
                    local_port INTEGER NOT NULL UNIQUE,
                    local_hop TEXT,
                    prefer_ipv6_local_dns INTEGER NOT NULL DEFAULT 0,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    last_egress_ip TEXT,
                    last_latency_ms INTEGER,
                    hk_redirected INTEGER,
                    last_checked_at INTEGER,
                    last_error TEXT,
                    notes TEXT NOT NULL DEFAULT ''
                );
                CREATE TABLE accounts (
                    id TEXT PRIMARY KEY,
                    email TEXT NOT NULL UNIQUE COLLATE NOCASE,
                    name TEXT,
                    access_token_enc TEXT NOT NULL,
                    refresh_token_enc TEXT NOT NULL,
                    expiry_timestamp INTEGER NOT NULL DEFAULT 0,
                    id_token_enc TEXT,
                    project_id TEXT,
                    oauth_client_key TEXT,
                    bound_proxy_id TEXT UNIQUE,
                    device_profile_json TEXT NOT NULL,
                    quota_json TEXT,
                    disabled INTEGER NOT NULL DEFAULT 0,
                    disabled_reason TEXT,
                    created_at INTEGER NOT NULL,
                    last_used_at INTEGER,
                    notes TEXT NOT NULL DEFAULT '',
                    browser_profile_dir TEXT
                );
                INSERT INTO proxies (id, name, upstream_url, local_port)
                VALUES ('p1', 'node-1', 'socks5://127.0.0.1:9050', 10901);
                ",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO accounts (id, email, access_token_enc, refresh_token_enc, bound_proxy_id, device_profile_json, created_at, browser_profile_dir)
                 VALUES ('a1', 'legacy@example.com', 'tok', 'ref', 'p1', ?1, 1700000000, 'C:\\profiles\\p1')",
                params![dp_json],
            )
            .unwrap();
        }

        let store = Store::open_in(&tmp).expect("migrate legacy db");
        let acc = store.get_account("a1").unwrap().unwrap();
        assert_eq!(acc.browser_profile_dir.as_deref(), Some(r"C:\profiles\p1"));
        assert_eq!(acc.cli_alias, "");

        // 迁移后可更新 cli_alias 且支持多号共享同一代理 p1
        store.update_account_cli_alias("a1", "main").unwrap();
        assert_eq!(store.get_account("a1").unwrap().unwrap().cli_alias, "main");

        let mut acc2 = acc.clone();
        acc2.id = "a2".into();
        acc2.email = "second@example.com".into();
        acc2.cli_alias = "alt".into();
        store.upsert_account(&acc2).expect("shared proxy allowed after migration");
        assert_eq!(store.list_accounts().unwrap().len(), 2);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
