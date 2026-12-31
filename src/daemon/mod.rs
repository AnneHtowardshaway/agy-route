use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Result, anyhow};
use async_channel::{Receiver, Sender};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, RwLock, watch};

use crate::bridge::listener::{BridgeStatusSnapshot, IdeRouterSnapshot};
use crate::bridge::probe::{
    DEFAULT_PREFLIGHT_TIMEOUT_SECS, preflight_google_api_via_port, probe_node_via_bridge,
};
use crate::bridge::split::IdeSplitPolicy;
use crate::bridge::{
    BridgeManager, LocalProxyCandidate, detect_local_proxy_candidates, probe_hop_status,
};
use crate::core::autostart::{is_autostart_enabled, set_autostart};
use crate::core::autoswitch::{
    AutoSwitchCandidate, AutoSwitchStatus, merge_live_probe_into_account,
    probe_running_ide_readonly, rank_auto_switch_candidates_with_order,
};
use crate::core::cli_shims::{
    clean_legacy_ps_profile_agy_wrapper, inspect_cli_shim_status, install_cli_shims,
    sync_cli_shims_if_installed, uninstall_cli_shims,
};
use crate::core::acp_config::{
    AcpConfigStatus, inspect_acp_config_status, install_acp_to_client_with_store,
    uninstall_acp_from_client_with_store,
};
use crate::core::acp_router::{list_live_acp_sessions, run_acp_self_test};
use crate::core::mcp_config::{
    McpConfigStatus, inspect_mcp_config_status, install_mcp_to_client, uninstall_mcp_from_client,
};
use crate::core::browser::{
    CamoufoxInstallProgress, create_oauth_profile, detect_camoufox, install_camoufox_from_github,
    launch_account_browser, launch_account_browser_with_addons, launch_camoufox_profile,
    list_running_browser_profiles, sync_browser_profiles_from_registry,
};
use crate::core::discovery::{
    DetectedInstall, detect_antigravity, pick_executable_dialog, pick_folder_dialog,
};
use crate::core::fingerprint::restore_baseline;
use crate::core::gemini_bridge::{
    GeminiBridgeProbeReport, GeminiBridgeSnapshot, GeminiBridgeSupervisor, add_bridge_workspace,
    apply_agy_route_bridge_patches, approve_pairing_code, detect_firefox_addon_dir,
    install_or_repair_components, probe_bridge_endpoint, remove_bridge_workspace,
};
use crate::core::importer::{
    commit_imported_accounts, detect_browser_registry, ensure_non_empty_import,
    extract_refresh_token_input, format_import_summary, import_from_browser_registry,
    import_proxies_from_text, import_single_refresh_token, parse_accounts_from_path_report,
    parse_accounts_from_text_report,
};
use crate::core::keyring_win::capture_current_keyring_account;
use crate::core::models::{
    AccountRecord, AppSettings, BridgeMode, BrowserRegistrySummary, CamoufoxStatus, DeviceProfile,
    GEMINI_WEB_APP_URL, HopStatus, OAuthToken, ProbeResult, ProxyNode, SwitchEvent, SwitchTarget,
};
use crate::core::oauth::{
    ensure_fresh_token_via_bridge, exchange_code_via_bridge, fetch_userinfo_via_bridge,
    prepare_oauth_flow, refresh_access_token_via_bridge,
};
use crate::core::ide_ui::{
    HostCallbacks, PowertoolsHostHandle, dispose_page_overlay_surfaces, spawn_powertools_host,
};
use crate::core::process::{
    IdeRuntimeStatus, close_desktop_processes, inspect_ide_runtime, install_ide_shortcut,
    is_ide_shortcut_installed, launch_desktop_with_proxy_args, remove_ide_shortcut,
};
use crate::core::quota::{
    BanProbeResult, StatusChangeAlert, detect_account_status_change, fetch_single_account_quota,
    fetch_single_account_quota_light, fetch_single_account_quota_with_options,
    probe_single_account_ban, select_due_accounts_for_refresh,
};
use crate::core::storage::Store;
use crate::core::switcher::{
    HotReloadIdeRouteOutcome, SwitchOptions, SwitchOutcome, detect_active_system_state,
    perform_account_switch, resolve_account_query, resolve_bound_proxy,
    sync_ide_route_guarded_for_hot_reload, sync_ide_route_to_active_account,
};

/// GUI 发往独立 Tokio 后台线程的命令。
#[derive(Debug)]
pub enum BackendCmd {
    LoadAll,
    SyncBridges,
    RefreshLiveTelemetry,
    SyncBrowserRegistry {
        mode: BridgeMode,
    },
    ToggleProxyBridgeMode {
        proxy_id: String,
        mode: BridgeMode,
    },
    SaveSettings(AppSettings),
    /// 轻量持久化账号隐私一键遮蔽状态（避免触发 shims/路由重刷或覆盖 UI Toast）
    SetPrivacyMask(bool),
    /// 轻量持久化账号看板排序模式、方向与自定义顺位（避免触发 :18921 路由重载、CLI shims 重写或 Toast）
    SetAccountSort {
        mode: String,
        dir: String,
        custom_order: Vec<String>,
    },
    /// 轻量持久化外观主题、配额条样式与全局 UI 缩放配置（不触发 :18921 路由重载或 CLI shims 重写）
    SetAppearance {
        theme: String,
        theme_preset: String,
        theme_accent: String,
        ui_density: String,
        quota_bar_style: String,
        quota_color_mode: String,
        quota_reset_format: String,
        tray_title_mode: String,
        ui_zoom_pct: u16,
        sync_floating_hud_theme: bool,
    },
    /// 轻量持久化窗口尺寸与位置（防抖写入，不触发 Toast 或路由重载）
    SaveWindowBounds(crate::core::models::SavedWindowBounds),
    UpsertProxy(ProxyNode),
    /// 一键基于本机代理（Clash / FlClash / v2rayN / Xray 等）创建或复用托管代理桥接节点，降低无独立 IP 用户的上手门槛
    CreateLocalProxyNode {
        addr: Option<String>,
        bind_unbound_accounts: bool,
    },
    DeleteProxy(String),
    ProbeProxy(String),
    ImportProxiesText(String),
    BindAccountProxy {
        account_id: String,
        proxy_id: Option<String>,
    },
    /// 一键解绑指定代理节点上已停用或 TOS 永久封禁的失效账号（仅解绑出口，不删除账号）
    UnbindDeadAccountsOnProxy(String),
    DeleteAccount(String),
    ToggleAccountDisabled {
        account_id: String,
        disabled: bool,
    },
    ToggleAccountStarred {
        account_id: String,
        starred: bool,
    },
    ExportAccountsToFile {
        account_ids: Vec<String>,
        format: crate::core::importer::ExportCredentialFormat,
    },
    ExportSyncBundle {
        passphrase: String,
        with_browser_profiles: bool,
    },
    ImportSyncBundle {
        passphrase: String,
        replace: bool,
        sync_local_hop: bool,
    },
    UpdateAccountNotes {
        account_id: String,
        notes: String,
    },
    /// 轻量更新代理节点备注（仅改 SQLite `notes` 列，不重启本地桥接监听器）
    UpdateProxyNotes {
        proxy_id: String,
        notes: String,
    },
    UpdateAccountCliAlias {
        account_id: String,
        alias: String,
    },
    InstallCliShims,
    UninstallCliShims,
    InstallCliStatusline,
    UninstallCliStatusline,
    CompleteOnboarding(OnboardingOptions),
    SkipOnboarding,
    CleanLegacyPsProfile,
    InstallMcpClient(String),
    UninstallMcpClient(String),
    InstallAcpClient(String),
    UninstallAcpClient(String),
    RunAcpSelfTest(Option<String>),
    RegenerateFingerprint(String),
    RefreshSingleQuota(String),
    /// 后台错峰巡检刷新（force_all=true 时无视周期全量错峰刷新符合范围的账号）
    RefreshAllDueQuotas {
        force_all: bool,
    },
    /// 轻量更新「固定刷新周额」设置（仅写 SQLite，不触发路由重载或 CLI shim 重写）
    UpdateWeeklyAnchorSettings {
        enabled: bool,
        mode: String,
        weekday: u8,
        time: String,
        scope: String,
        include_3p: bool,
    },
    /// 手动立即检查并唤醒符合条件的周额窗口（严格过滤异常/封禁/出口异常账号）
    RunWeeklyAnchorNow,
    /// 手动对单个指定账号执行「刷周额」（经真实 agy CLI / gemini-4-hydrogen-low 启动 7 天周额周期）
    RunWeeklyAnchorForAccount(String),
    ProbeSingleBan(String),
    SwitchAccount {
        account_id: String,
        opts: SwitchOptions,
    },
    /// 一键按当前激活账号绑定的出口免 TUN 启动 Antigravity（经 18921 动态路由）
    LaunchIdeWithActiveRoute,
    /// 一键托管重启：关闭未经免 TUN 启动的 Antigravity 进程，并经 18921 隔离路由重新拉起
    TakeoverRunningIde,
    /// 重新扫描本机 Antigravity 安装路径、托管状态与本机代理端口
    DetectEnvironment,
    /// 弹出系统原生文件选择框选取客户端路径（"antigravity" | "agy" | "camoufox"）并立即保存
    PickExecutablePath {
        target: String,
    },
    /// 一键打开 PowerShell 执行 Google 官方脚本安装 `agy` 终端 CLI（自动注入所选前置代理跳板）
    InstallAgyCli {
        proxy_addr: Option<String>,
    },
    /// 实时测通用户输入的本地前置代理端口连通性与延迟
    ProbeLocalHop {
        addr: String,
    },
    /// 一键智能接力切换至最佳下一 Pro 号（同步切换 18921 出口并重启 Antigravity）
    SwitchToBestNextIde,
    /// 取消当前正在进行的自动换号 5 秒倒计时
    CancelPendingAutoSwitch,
    /// 安装 / 更新桌面「Antigravity (免TUN)」无黑框直启快捷方式
    InstallIdeShortcut,
    RemoveIdeShortcut,
    /// 开启或关闭 Windows 开机自启（静默驻留托盘 `--minimized`）
    SetAutostart(bool),
    StartOAuth {
        proxy_id: String,
        client_key: Option<String>,
    },
    /// 在隔离浏览器（Camoufox）中打开本次 OAuth 授权链接，并自动沉淀该 Profile 绑定到新账号
    OpenOAuthInBrowser {
        proxy_id: String,
        local_port: u16,
        auth_url: String,
    },
    /// 纯 Refresh Token 直录：经所选出口换取 access_token、自动反查邮箱、绑定出口并拉取配额（无需浏览器）
    ImportRefreshTokenViaProxy {
        proxy_id: String,
        raw_input: String,
    },
    CancelOAuth,
    /// 从浏览器台账（registry.json）按邮箱与 Gmail 点号归一化批量认领存量 Camoufox Profile
    SyncBrowserProfiles,
    /// 一键在线下载并安装官方最新 Camoufox Windows 独立内核至 `<data_dir>/camoufox/`
    InstallCamoufox {
        /// 可选显式下载代理（如首次初始化向导中刚选择、尚未落盘的前置跳板）；None 时沿用 settings.default_local_hop
        proxy_addr: Option<String>,
    },
    /// 手动绑定或解绑单个账号的 Camoufox Profile 目录
    BindAccountBrowserProfile {
        account_id: String,
        profile_dir: Option<String>,
    },
    /// 同出口隔离浏览器打开账号窗口（可选目标 URL，如申诉页）
    OpenAccountBrowser {
        account_id: String,
        url: Option<String>,
    },
    /// 一键过验证：先经专属桥接刷新最新未过期验证链接，再用同出口 Camoufox 直接打开
    VerifyAccountInBrowser(String),
    ImportAccountsPath(PathBuf),
    ImportAccountsText(String),
    CaptureSystemKeyring,
    ImportSingleToken {
        email: String,
        refresh_token: String,
        proxy_id: Option<String>,
    },
    RestoreBaseline,
    StartGeminiBridgeTunnel,
    StopGeminiBridgeTunnel,
    ProbeGeminiBridgeEndpoint,
    RefreshGeminiBridgeStatus,
    InstallOrRepairGeminiBridge,
    ApproveGeminiBridgeCode(String),
    AddGeminiBridgeWorkspace {
        path: Option<String>,
        make_default: bool,
    },
    RemoveGeminiBridgeWorkspace(String),
    OpenAccountGeminiBridgeWeb(String),
    /// 接力持棒：启用 / 关闭（Plan 006）
    SetBridgeRelayEnabled(bool),
    /// 接力持棒：自动换棒开关
    SetBridgeRelayAuto(bool),
    /// 接力持棒：指定持棒账号 ID（None = 收回持棒、全员只读）
    SetBridgeRelayHolder(Option<String>),
    /// 接力持棒：交给下一位
    BridgeRelayNext,
    /// 接力持棒：重新识别连接归属
    BridgeRelayRedetect,
    Shutdown,
}

#[derive(Clone, Debug, Default)]
pub struct OnboardingOptions {
    pub default_local_hop: String,
    pub create_local_proxy: bool,
    pub install_shortcut: bool,
    pub enable_autostart: bool,
    pub install_cli_shims: bool,
    pub enable_cli_statusline: bool,
    pub capture_keyring: bool,
}

#[derive(Clone, Debug)]
pub struct FullStateSnapshot {
    pub accounts: Vec<AccountRecord>,
    pub proxies: Vec<ProxyNode>,
    pub bridges: Vec<BridgeStatusSnapshot>,
    pub ide_router: IdeRouterSnapshot,
    pub auto_switch: AutoSwitchStatus,
    pub recommended_next: Option<AutoSwitchCandidate>,
    pub ide_shortcut_installed: bool,
    pub autostart_enabled: bool,
    pub cli_shims: crate::core::models::CliShimStatus,
    pub cli_statusline: crate::core::cli_statusline::StatuslineConfigStatus,
    pub mcp_config: McpConfigStatus,
    pub acp_config: AcpConfigStatus,
    pub acp_live_sessions: Vec<crate::core::models::AcpLiveSessionSnapshot>,
    pub hop_status: HopStatus,
    pub browser_registry: BrowserRegistrySummary,
    pub camoufox: CamoufoxStatus,
    pub gemini_bridge: GeminiBridgeSnapshot,
    pub running_browser_profiles: HashSet<String>,
    pub detected_antigravity: DetectedInstall,
    pub detected_agy_cli: Option<String>,
    pub ide_runtime: IdeRuntimeStatus,
    pub detected_local_hops: Vec<LocalProxyCandidate>,
    pub events: Vec<SwitchEvent>,
    pub settings: AppSettings,
    pub weekly_anchor_state: crate::core::weekly_anchor::WeeklyAnchorState,
    pub active_keyring_email: Option<String>,
    pub active_agy_installation_id: Option<String>,
}

/// 独立 Tokio 后台线程回推给 GPUI 界面的事件。
#[derive(Clone, Debug)]
pub enum BackendEvent {
    StateLoaded(Box<FullStateSnapshot>),
    TelemetryUpdated {
        bridges: Vec<BridgeStatusSnapshot>,
        ide_router: IdeRouterSnapshot,
        auto_switch: AutoSwitchStatus,
        hop_status: HopStatus,
        browser_registry: BrowserRegistrySummary,
        ide_runtime: IdeRuntimeStatus,
        running_browser_profiles: HashSet<String>,
        acp_live_sessions: Vec<crate::core::models::AcpLiveSessionSnapshot>,
        gemini_bridge: GeminiBridgeSnapshot,
    },
    AcpSelfTestDone(crate::core::models::AcpSelfTestReport),
    GeminiBridgeProbeDone(GeminiBridgeProbeReport),
    SyncBundleFinished,
    CamoufoxInstallProgress(CamoufoxInstallProgress),
    ProxyProbed(ProbeResult),
    OAuthReady {
        proxy_id: String,
        local_port: u16,
        auth_url: String,
    },
    OAuthProgress(String),
    OAuthFinished(Result<String, String>),
    SwitchCompleted(Result<SwitchOutcome, String>),
    ToastOk(String),
    ToastErr(String),
    ShowMainWindow,
}

#[derive(Clone)]
pub struct BackendHandle {
    pub cmd_tx: Sender<BackendCmd>,
    pub evt_rx: Receiver<BackendEvent>,
}

impl BackendHandle {
    pub fn send(&self, cmd: BackendCmd) {
        let _ = self.cmd_tx.send_blocking(cmd);
    }

    /// 启动独立 OS 线程承载 Tokio Runtime，不触碰 GPUI 自身 executor。
    pub fn spawn(store: Store) -> Self {
        let (cmd_tx, cmd_rx) = async_channel::unbounded::<BackendCmd>();
        let (evt_tx, evt_rx) = async_channel::unbounded::<BackendEvent>();

        std::thread::Builder::new()
            .name("agy-route-runtime".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("failed to build tokio runtime");
                rt.block_on(run_backend_loop(store, cmd_rx, evt_tx));
            })
            .expect("failed to spawn backend thread");

        Self { cmd_tx, evt_rx }
    }
}

struct AutoSwitchRuntime {
    status: RwLock<AutoSwitchStatus>,
    /// 取消或 snooze 到某个时间戳，防止反复触发
    snoozed_until: Mutex<i64>,
    last_auto_switch_at: Arc<Mutex<i64>>,
    cancel_countdown_tx: Mutex<Option<watch::Sender<bool>>>,
    /// 全局串行切号互斥锁（避免手动切号、自动换号、控制 API 并发打架）
    switch_lock: Arc<Mutex<()>>,
    /// 受管 Gemini Bridge 本地服务与 Cloudflare 隧道守护控制器
    gemini_bridge: GeminiBridgeSupervisor,
    /// Web 桥接多账号接力持棒运行态（对账防抖、最近打开网页记录）
    relay: crate::core::bridge_relay_ops::RelayRuntime,
}

impl AutoSwitchRuntime {
    fn new(settings: &AppSettings) -> Self {
        Self {
            status: RwLock::new(AutoSwitchStatus {
                enabled: settings.auto_switch_enabled,
                quota_group: settings.auto_switch_quota_group.clone(),
                trigger_pct: settings.auto_switch_trigger_pct,
                mode: settings.auto_switch_mode.clone(),
                ..Default::default()
            }),
            snoozed_until: Mutex::new(0),
            last_auto_switch_at: Arc::new(Mutex::new(0)),
            cancel_countdown_tx: Mutex::new(None),
            switch_lock: Arc::new(Mutex::new(())),
            gemini_bridge: GeminiBridgeSupervisor::new(),
            relay: crate::core::bridge_relay_ops::RelayRuntime::default(),
        }
    }

    async fn snapshot(&self, settings: &AppSettings) -> AutoSwitchStatus {
        let mut s = self.status.read().await.clone();
        s.enabled = settings.auto_switch_enabled;
        s.quota_group = settings.auto_switch_quota_group.clone();
        s.trigger_pct = settings.auto_switch_trigger_pct;
        s.mode = settings.auto_switch_mode.clone();
        let last = *self.last_auto_switch_at.lock().await;
        s.last_auto_switch_at = if last > 0 { Some(last) } else { None };
        s
    }

    async fn cancel_pending(&self) {
        if let Some(tx) = self.cancel_countdown_tx.lock().await.take() {
            let _ = tx.send(true);
        }
        *self.snoozed_until.lock().await = chrono::Utc::now().timestamp() + 180;
        let mut st = self.status.write().await;
        st.pending_target_email = None;
        st.pending_target_alias = None;
        st.pending_target_proxy = None;
        st.countdown_secs_remaining = None;
        st.idle_grace_remaining_secs = None;
        st.notify_target_id = None;
        st.notify_target_email = None;
        st.notify_target_alias = None;
        st.last_message = Some("已取消本次自动换号，3 分钟内暂停再次提醒".into());
    }
}

/// 冷启动自愈：
/// 1. 老用户数据库里已有账号或代理节点时，自动将 `onboarding_completed` 置为 true，绝不重复弹窗打扰；
/// 2. 仅对用户**已启用**的 4 类外部落点（开机自启、桌面免 TUN 快捷方式、`shims`、`agy statusLine`），
///    若检测到可执行文件路径变更（如便携文件夹搬家或覆盖升级），自动静默重签至当前最新路径。
fn heal_deployed_paths_on_startup(store: &Store, mut settings: AppSettings) -> AppSettings {
    let accounts = store.list_accounts().unwrap_or_default();
    let proxies = store.list_proxies().unwrap_or_default();

    if !settings.onboarding_completed && (!accounts.is_empty() || !proxies.is_empty()) {
        settings.onboarding_completed = true;
        let _ = store.save_settings(&settings);
    }

    // 1. 开机自启注册表路径自愈
    let auto_st = crate::core::autostart::autostart_status();
    if auto_st.enabled && !auto_st.path_matches {
        if let Err(e) = set_autostart(true) {
            tracing::warn!("自愈开机自启路径失败: {e}");
        } else {
            tracing::info!("已静默校准开机自启路径至当前可执行文件");
        }
    }

    // 2. 桌面免 TUN 快捷方式路径自愈
    if crate::core::process::heal_ide_shortcut_if_stale(&settings) {
        tracing::info!("已静默校准桌面「Antigravity 启动器」快捷方式至当前可执行文件");
    }

    // 3. agyr / agy-route-cli 终端 shims 路径自愈
    sync_cli_shims_if_installed(store.data_dir(), &accounts, settings.cli_override_agy);

    // 4. agy CLI 原生 statusLine 命令路径自愈（仅校准属于 agy-route-cli 或旧版 agy-switch-cli 的命令，绝不覆盖用户自定义脚本）
    if let Ok(sl) = crate::core::cli_statusline::inspect_statusline_config() {
        if sl.enabled && !sl.points_to_current_cli {
            let is_ours = sl
                .command
                .as_deref()
                .map(|c| {
                    let low = c.to_ascii_lowercase();
                    (low.contains("agy-route-cli") || low.contains("agy-switch-cli"))
                        && low.contains("statusline")
                })
                .unwrap_or(false);
            if is_ours {
                if let Err(e) =
                    crate::core::cli_statusline::install_statusline_config(sl.stack_with_default)
                {
                    tracing::warn!("自愈 agy CLI statusLine 路径失败: {e}");
                } else {
                    tracing::info!("已静默校准 agy CLI statusLine 路径至当前可执行文件");
                }
            }
        }
    }

    settings
}

async fn collect_snapshot(
    store: &Store,
    bridge: &BridgeManager,
    auto_rt: &Arc<AutoSwitchRuntime>,
) -> Result<FullStateSnapshot> {
    let settings = store.load_settings()?;
    let accounts = store.list_accounts()?;
    let proxies = store.list_proxies()?;
    let bridges = bridge.status_snapshots_for(&proxies).await;
    let ide_router = bridge.ide_router_snapshot(settings.ide_router_port).await;
    let auto_switch = auto_rt.snapshot(&settings).await;
    let hop_status = probe_hop_status(&settings.default_local_hop).await;
    let detected_local_hops = detect_local_proxy_candidates().await;
    let reg_raw = settings.browser_registry_path.trim().to_string();
    let settings_for_detect = settings.clone();
    let router_port = settings.ide_router_port;
    let (
        browser_registry,
        detected_antigravity,
        detected_agy_cli,
        ide_runtime,
        running_browser_profiles,
    ) = tokio::task::spawn_blocking(move || {
        let reg = if reg_raw.is_empty() {
            BrowserRegistrySummary::default()
        } else {
            detect_browser_registry(&PathBuf::from(&reg_raw))
        };
        let detected = detect_antigravity(SwitchTarget::Classic, &settings_for_detect);
        let agy_cli = crate::core::process::detect_agy_cli_path(&settings_for_detect)
            .map(|p| p.display().to_string());
        let runtime = inspect_ide_runtime(SwitchTarget::Classic, router_port);
        let running_profiles = list_running_browser_profiles();
        (reg, detected, agy_cli, runtime, running_profiles)
    })
    .await
    .unwrap_or_default();
    let camoufox = detect_camoufox(&settings, store.data_dir());
    let mut gemini_bridge = auto_rt.gemini_bridge.snapshot(store.data_dir()).await;
    gemini_bridge.relay = auto_rt.relay.summary(store).await;
    let events = store.list_switch_events(120)?;
    let (active_keyring_email, active_agy_installation_id) = detect_active_system_state(&settings);
    let recommended_next = rank_auto_switch_candidates_with_order(
        &accounts,
        &proxies,
        None,
        active_keyring_email.as_deref(),
        "",
        auto_switch.active_model.as_deref().unwrap_or(""),
        &settings.auto_switch_quota_group,
        settings.auto_switch_min_pct,
        settings.auto_switch_trigger_pct,
        &settings.auto_switch_order,
        settings.auto_switch_fallback_pool,
        chrono::Utc::now().timestamp(),
    )
    .into_iter()
    .next();
    let ide_shortcut_installed = is_ide_shortcut_installed();
    let autostart_enabled = is_autostart_enabled();
    let cli_shims = inspect_cli_shim_status(store.data_dir(), settings.cli_override_agy);
    let cli_statusline = crate::core::cli_statusline::inspect_statusline_config().unwrap_or_default();
    let mcp_config = inspect_mcp_config_status();
    let acp_config = inspect_acp_config_status(&settings);
    let acp_live_sessions = list_live_acp_sessions(store.data_dir());
    let weekly_anchor_state = store.load_weekly_anchor_state().unwrap_or_default();

    Ok(FullStateSnapshot {
        accounts,
        proxies,
        bridges,
        ide_router,
        auto_switch,
        recommended_next,
        ide_shortcut_installed,
        autostart_enabled,
        cli_shims,
        cli_statusline,
        mcp_config,
        acp_config,
        acp_live_sessions,
        hop_status,
        browser_registry,
        camoufox,
        gemini_bridge,
        running_browser_profiles,
        detected_antigravity,
        detected_agy_cli,
        ide_runtime,
        detected_local_hops,
        events,
        settings,
        weekly_anchor_state,
        active_keyring_email,
        active_agy_installation_id,
    })
}

async fn emit_state(
    store: &Store,
    bridge: &BridgeManager,
    auto_rt: &Arc<AutoSwitchRuntime>,
    evt_tx: &Sender<BackendEvent>,
) {
    if let Ok(snap) = collect_snapshot(store, bridge, auto_rt).await {
        let _ = evt_tx.send(BackendEvent::StateLoaded(Box::new(snap))).await;
    }
}

/// 在启动或托管重启 Antigravity 之前，经动态路由端口执行端到端 Google API TLS 预检（Fail-Closed）。
/// 预检失败时回写代理节点 `last_error` 与 `last_checked_at`，并保留当前运行中的窗口不关停。
async fn preflight_active_ide_route(
    store: &Store,
    acc: &AccountRecord,
    proxy: &ProxyNode,
    router_port: u16,
    action_label: &str,
) -> Result<u64> {
    let checked_at = chrono::Utc::now().timestamp();
    match preflight_google_api_via_port(router_port, DEFAULT_PREFLIGHT_TIMEOUT_SECS).await {
        Ok(latency_ms) => {
            let _ = store.update_proxy_preflight_status(
                &proxy.id,
                Some(latency_ms),
                None,
                checked_at,
            );
            Ok(latency_ms)
        }
        Err(e) => {
            let node_err = format!("Google API 预检失败: {e}");
            let _ = store.update_proxy_preflight_status(
                &proxy.id,
                None,
                Some(&node_err),
                checked_at,
            );
            anyhow::bail!(
                "已中止{action_label}（保留当前运行窗口）：账号 {} 绑定的出口「{}」(:{} · 动态路由 :{}) 无法连通 Google API（{e}）。请在代理工具切换可用节点，或在「代理桥」页更换健康出口后重试",
                acc.email,
                proxy.name,
                proxy.effective_port(),
                router_port
            );
        }
    }
}

/// 拉起任意隔离 Camoufox 窗口（OAuth 登录 / 过验证 / 去申诉 / Gemini Web）前执行无凭据 Google API TLS 预检。
/// 预检结果通过轻量 `update_proxy_preflight_status` 回写，避免覆盖节点既有的出口 IP、送中标记或 SOCKS5 状态。
async fn preflight_proxy_port_for_browser(
    store: &Store,
    proxy: &ProxyNode,
    port: u16,
    action_label: &str,
) -> Result<u64> {
    let checked_at = chrono::Utc::now().timestamp();
    match preflight_google_api_via_port(port, DEFAULT_PREFLIGHT_TIMEOUT_SECS).await {
        Ok(latency_ms) => {
            let _ = store.update_proxy_preflight_status(
                &proxy.id,
                Some(latency_ms),
                None,
                checked_at,
            );
            Ok(latency_ms)
        }
        Err(e) => {
            let node_err = format!("Google API 预检失败: {e}");
            let _ = store.update_proxy_preflight_status(
                &proxy.id,
                None,
                Some(&node_err),
                checked_at,
            );
            anyhow::bail!(
                "已拦截{action_label}：出口「{}」(127.0.0.1:{port}) 无法连通 Google API（{e}）。请切换可用节点或更换健康出口后重试",
                proxy.name
            );
        }
    }
}

async fn launch_ide_with_active_route_inner(
    store: &Store,
    bridge: &BridgeManager,
    extra_args: &[String],
) -> Result<String> {
    let settings = store.load_settings()?;
    let Some((acc, proxy, router_port)) = sync_ide_route_to_active_account(store, bridge).await?
    else {
        anyhow::bail!(
            "当前系统 Keyring 账号未收录或尚未绑定有效出口，已阻止直连启动（Fail-Closed）。请先在 agy-route 中为账号绑定出口并切号"
        );
    };
    // 确保 External 外部桥接端口在线（Managed 已由 18921 直拨上游无需额外端口）
    if proxy.bridge_mode == BridgeMode::External {
        bridge.ensure_node_running(&proxy).await?;
    }
    // Fail-Closed 出口健康门禁：启动前确认 :18921 -> 账号出口 -> Google API TLS 握手畅通（预检失败前绝不误杀旧进程）
    preflight_active_ide_route(store, &acc, &proxy, router_port, "启动 Antigravity").await?;
    // 单实例锁护栏：若本机已有未托管运行的 Antigravity 实例，Electron 会静默吞掉新传入的
    // `--proxy-server` 与 `--host-resolver-rules` 参数导致裸连。先执行受控冷关（失败即 Fail-Closed 中止）。
    let runtime = tokio::task::spawn_blocking(move || {
        inspect_ide_runtime(SwitchTarget::Classic, router_port)
    })
    .await
    .map_err(|e| anyhow!("检测运行中 IDE 状态异常: {e}"))?;
    let mut closed_unmanaged = 0usize;
    if runtime.running && !runtime.managed {
        closed_unmanaged = tokio::task::spawn_blocking(|| {
            close_desktop_processes(SwitchTarget::Classic, 15)
        })
        .await
        .map_err(|e| anyhow!("关闭未托管 Antigravity 进程任务异常: {e}"))??;
    }
    let exe = launch_desktop_with_proxy_args(SwitchTarget::Classic, router_port, &settings, extra_args)?;
    let closed_note = if closed_unmanaged > 0 {
        format!(" · 已先接管关闭 {closed_unmanaged} 个未托管旧进程")
    } else {
        String::new()
    };
    Ok(format!(
        "已按独立路由拉起 {} · 当前号 {} -> 127.0.0.1:{router_port} ({}){}",
        exe.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Antigravity"),
        acc.email,
        proxy.name,
        closed_note
    ))
}

async fn takeover_running_ide_inner(
    store: &Store,
    bridge: &BridgeManager,
    auto_rt: &Arc<AutoSwitchRuntime>,
) -> Result<String> {
    let _guard = auto_rt.switch_lock.lock().await;
    let settings = store.load_settings()?;
    let Some((acc, proxy, router_port)) = sync_ide_route_to_active_account(store, bridge).await?
    else {
        anyhow::bail!(
            "当前账号未收录或未绑定有效代理出口，无法执行独立路由托管重启（请先为账号绑定出口）"
        );
    };
    if proxy.bridge_mode == BridgeMode::External {
        bridge.ensure_node_running(&proxy).await?;
    }
    // Fail-Closed 出口健康门禁：务必在关闭用户当前正常 Antigravity 进程之前校验链路通畅
    preflight_active_ide_route(store, &acc, &proxy, router_port, "托管重启 Antigravity").await?;
    let closed = tokio::task::spawn_blocking(|| close_desktop_processes(SwitchTarget::Classic, 15))
        .await
        .map_err(|e| anyhow!("托管重启任务异常: {e}"))??;
    let exe = launch_desktop_with_proxy_args(SwitchTarget::Classic, router_port, &settings, &[])?;
    Ok(format!(
        "已托管重启 {}（关闭 {closed} 个未托管进程）· {} -> 127.0.0.1:{router_port} ({})",
        exe.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Antigravity"),
        acc.email,
        proxy.name
    ))
}

async fn switch_to_best_next_ide_inner(
    store: &Store,
    bridge: &BridgeManager,
    auto_rt: &Arc<AutoSwitchRuntime>,
    depleted_group_override: Option<&str>,
    active_model_override: Option<&str>,
    group_mode_override: Option<&str>,
) -> Result<SwitchOutcome> {
    let _guard = auto_rt.switch_lock.lock().await;
    let settings = store.load_settings()?;
    let accounts = store.list_accounts()?;
    let proxies = store.list_proxies()?;
    let (active_email, _) = detect_active_system_state(&settings);
    let group_mode = group_mode_override.unwrap_or(&settings.auto_switch_quota_group);
    let active_model = active_model_override.unwrap_or("");
    let depleted = depleted_group_override.unwrap_or("");

    let candidates = rank_auto_switch_candidates_with_order(
        &accounts,
        &proxies,
        None,
        active_email.as_deref(),
        depleted,
        active_model,
        group_mode,
        settings.auto_switch_min_pct,
        settings.auto_switch_trigger_pct,
        &settings.auto_switch_order,
        settings.auto_switch_fallback_pool,
        chrono::Utc::now().timestamp(),
    );
    let eff_min = settings.auto_switch_min_pct.max(settings.auto_switch_trigger_pct);
    let best = candidates.into_iter().next().ok_or_else(|| {
        anyhow!(
            "没有找到符合条件的接力候选账号（需启用、已绑可用未送中出口、非受限且剩余配额 > {}%）",
            eff_min
        )
    })?;

    perform_account_switch(
        store,
        bridge,
        &best.account_id,
        SwitchOptions {
            target: SwitchTarget::Classic,
            launch_after_switch: true,
            agy_continue: false,
            force_if_agy_running: false,
        },
    )
    .await
}

fn json_http_response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
}

struct ParsedHttpRequest {
    first_line: String,
    headers: HashMap<String, String>,
    body: String,
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn is_loopback_host(host: &str, port: u16) -> bool {
    let h = host.trim().to_ascii_lowercase();
    h == format!("127.0.0.1:{port}")
        || h == format!("localhost:{port}")
        || h == format!("[::1]:{port}")
        || h == "127.0.0.1"
        || h == "localhost"
        || h == "[::1]"
}

/// 校验本地控制面 HTTP 请求安全性：防止跨站 CSRF、DNS Rebinding 与未授权本地调用。
fn validate_control_request(
    req: &ParsedHttpRequest,
    port: u16,
    expected_token: &str,
    require_token: bool,
) -> std::result::Result<(), (&'static str, &'static str)> {
    // 1. Host 校验（防 DNS Rebinding）
    let Some(host) = req.headers.get("host") else {
        return Err(("400 Bad Request", "missing Host header"));
    };
    if !is_loopback_host(host, port) {
        return Err(("403 Forbidden", "non-loopback Host rejected"));
    }

    // 2. 禁止任何浏览器跨站请求（含 no-cors 简单请求）
    if req.headers.contains_key("origin") {
        return Err(("403 Forbidden", "browser Origin header rejected"));
    }
    if let Some(sfs) = req.headers.get("sec-fetch-site") {
        let s = sfs.trim().to_ascii_lowercase();
        if s != "none" {
            return Err(("403 Forbidden", "cross-site Sec-Fetch-Site rejected"));
        }
    }

    // 3. 令牌校验（`/api/*` 强制校验 X-Agy-Token）
    if require_token {
        let provided = req
            .headers
            .get("x-agy-token")
            .map(String::as_str)
            .unwrap_or("");
        if expected_token.is_empty()
            || !constant_time_eq(provided.as_bytes(), expected_token.as_bytes())
        {
            return Err(("401 Unauthorized", "invalid or missing X-Agy-Token"));
        }
    }

    // 4. 带非空请求体的 POST 强制要求 application/json（拒绝 text/plain 简单请求）
    if req.first_line.starts_with("POST ") && !req.body.is_empty() {
        let ct = req
            .headers
            .get("content-type")
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if !ct.starts_with("application/json") {
            return Err(("415 Unsupported Media Type", "POST body requires application/json"));
        }
    }

    Ok(())
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> Option<ParsedHttpRequest> {
    const MAX_REQ_BYTES: usize = 2 * 1024 * 1024;
    let mut data: Vec<u8> = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            break;
        }
        let remain = deadline - now;
        let Ok(Ok(n)) = tokio::time::timeout(remain, stream.read(&mut chunk)).await else {
            break;
        };
        if n == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..n]);
        if header_end.is_none() {
            if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let header_str = String::from_utf8_lossy(&data[..pos]);
                for line in header_str.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            if let Ok(len) = v.trim().parse::<usize>() {
                                content_length = len.min(MAX_REQ_BYTES);
                            }
                        }
                    }
                }
            }
        }
        if let Some(h_end) = header_end {
            if data.len() >= h_end + content_length {
                break;
            }
        }
        if data.len() >= MAX_REQ_BYTES {
            break;
        }
    }

    let h_end = header_end?;
    let header_str = String::from_utf8_lossy(&data[..h_end - 4]);
    let mut lines = header_str.lines();
    let first_line = lines.next()?.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let body_end = (h_end + content_length).min(data.len());
    let body = String::from_utf8_lossy(&data[h_end..body_end])
        .trim()
        .to_string();
    Some(ParsedHttpRequest {
        first_line,
        headers,
        body,
    })
}

/// 轻量本地回环控制端口：用于单实例唤醒、IDE 免 TUN 直启/切号代理、查询动态路由状态与 CLI 协同热刷新。
async fn spawn_control_server(
    port: u16,
    store: Store,
    bridge: BridgeManager,
    auto_rt: Arc<AutoSwitchRuntime>,
    pt_host: PowertoolsHostHandle,
    evt_tx: Sender<BackendEvent>,
) {
    let control_token = match crate::core::storage::ensure_control_token(store.data_dir()) {
        Ok(tok) => Arc::new(tok),
        Err(e) => {
            tracing::error!(error = %e, "failed to initialize control API token, skipping control server");
            return;
        }
    };
    let addr = format!("127.0.0.1:{port}");
    let Ok(listener) = TcpListener::bind(&addr).await else {
        tracing::warn!(port, "control port bind skipped (already in use)");
        let _ = evt_tx
            .send(BackendEvent::ToastErr(format!(
                "本地控制端口 127.0.0.1:{port} 已被占用（请先退出旧版 agy-switch 或冲突实例）"
            )))
            .await;
        return;
    };
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = match listener.accept().await {
                Ok(pair) => pair,
                Err(e) => {
                    tracing::warn!(port, error = %e, "control server accept error, retrying");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            let st = store.clone();
            let b = bridge.clone();
            let art = auto_rt.clone();
            let host = pt_host.clone();
            let tx = evt_tx.clone();
            let expected_tok = control_token.clone();
            tokio::spawn(async move {
                let Some(req) = read_http_request(&mut stream).await else {
                    return;
                };
                let first = req.first_line.as_str();
                let req_body = req.body.as_str();

                let is_oauth_callback = first.starts_with("GET /oauth-callback");
                if let Err((status, reason)) =
                    validate_control_request(&req, port, expected_tok.as_str(), !is_oauth_callback)
                {
                    let payload = serde_json::json!({ "ok": false, "error": reason });
                    let resp = json_http_response(status, &payload.to_string());
                    let _ = stream.write_all(resp.as_bytes()).await;
                    return;
                }

                let resp = if first.starts_with("POST /api/window/show") {
                    let _ = tx.send(BackendEvent::ShowMainWindow).await;
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                        .to_string()
                } else if first.starts_with("POST /api/reload") {
                    if let Ok(proxies) = st.list_proxies() {
                        let _ = b.sync_nodes(&proxies).await;
                        b.refresh_ide_route_from_nodes(&proxies).await;
                    }
                    let _ = sync_ide_route_guarded_for_hot_reload(&st, &b).await;
                    let settings = st.load_settings().unwrap_or_default();
                    host.set_enabled(settings.ide_enhance_enabled);
                    host.broadcast_settings(st.data_dir(), &settings).await;
                    emit_state(&st, &b, &art, &tx).await;
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                        .to_string()
                } else if first.starts_with("GET /api/ide/status") {
                    let settings = st.load_settings().unwrap_or_default();
                    let accounts = st.list_accounts().unwrap_or_default();
                    let proxies = st.list_proxies().unwrap_or_default();
                    let (active_email, _) = detect_active_system_state(&settings);
                    let router = b.ide_router_snapshot(settings.ide_router_port).await;
                    let auto_status = art.snapshot(&settings).await;
                    let ide_runtime = inspect_ide_runtime(SwitchTarget::Classic, settings.ide_router_port);
                    let detected_ag = detect_antigravity(SwitchTarget::Classic, &settings);
                    let overlay_connected = host.is_connected();
                    let next = rank_auto_switch_candidates_with_order(
                        &accounts,
                        &proxies,
                        None,
                        active_email.as_deref(),
                        "",
                        auto_status.active_model.as_deref().unwrap_or(""),
                        &settings.auto_switch_quota_group,
                        settings.auto_switch_min_pct,
                        settings.auto_switch_trigger_pct,
                        &settings.auto_switch_order,
                        settings.auto_switch_fallback_pool,
                        chrono::Utc::now().timestamp(),
                    )
                    .into_iter()
                    .next();
                    let payload = serde_json::json!({
                        "ok": true,
                        "ide_running": ide_runtime.running,
                        "ide_managed": ide_runtime.managed,
                        "cdp_ready": ide_runtime.cdp_ready,
                        "ide_pids": ide_runtime.running_pids,
                        "detected_antigravity": detected_ag,
                        "active_keyring_email": active_email,
                        "ide_force_http1": settings.ide_force_http1,
                        "ide_enhance_enabled": settings.ide_enhance_enabled,
                        "overlay_connected": overlay_connected,
                        "shortcut_installed": is_ide_shortcut_installed(),
                        "autostart_enabled": is_autostart_enabled(),
                        "ide_router": router,
                        "auto_switch": auto_status,
                        "recommended_next": next,
                    });
                    json_http_response("200 OK", &payload.to_string())
                } else if first.starts_with("POST /api/ide/launch") {
                    let parsed: serde_json::Value =
                        serde_json::from_str(req_body).unwrap_or_else(|_| serde_json::json!({}));
                    let extra_args: Vec<String> = parsed["args"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                                .collect()
                        })
                        .unwrap_or_default();
                    match crate::core::process::sanitize_ide_launch_args(&extra_args) {
                        Err(e) => {
                            let payload = serde_json::json!({ "ok": false, "error": e.to_string() });
                            json_http_response("400 Bad Request", &payload.to_string())
                        }
                        Ok(safe_args) => {
                            match launch_ide_with_active_route_inner(&st, &b, &safe_args).await {
                                Ok(msg) => {
                                    let _ = tx.send(BackendEvent::ToastOk(msg.clone())).await;
                                    emit_state(&st, &b, &art, &tx).await;
                                    let payload = serde_json::json!({ "ok": true, "message": msg });
                                    json_http_response("200 OK", &payload.to_string())
                                }
                                Err(e) => {
                                    let msg = e.to_string();
                                    let _ = tx.send(BackendEvent::ToastErr(msg.clone())).await;
                                    emit_state(&st, &b, &art, &tx).await;
                                    let payload = serde_json::json!({ "ok": false, "error": msg });
                                    json_http_response("400 Bad Request", &payload.to_string())
                                }
                            }
                        }
                    }
                } else if first.starts_with("POST /api/ide/takeover") {
                    match takeover_running_ide_inner(&st, &b, &art).await {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg.clone())).await;
                            emit_state(&st, &b, &art, &tx).await;
                            let payload = serde_json::json!({ "ok": true, "message": msg });
                            json_http_response("200 OK", &payload.to_string())
                        }
                        Err(e) => {
                            let msg = e.to_string();
                            let _ = tx.send(BackendEvent::ToastErr(msg.clone())).await;
                            emit_state(&st, &b, &art, &tx).await;
                            let payload = serde_json::json!({ "ok": false, "error": msg });
                            json_http_response("400 Bad Request", &payload.to_string())
                        }
                    }
                } else if first.starts_with("POST /api/ide/route") {
                    let parsed: serde_json::Value =
                        serde_json::from_str(req_body).unwrap_or_else(|_| serde_json::json!({}));
                    let res: Result<serde_json::Value> = async {
                        let account_id = parsed["account_id"]
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| anyhow!("缺少 account_id 参数"))?;
                        let acc = st
                            .get_account(account_id)?
                            .ok_or_else(|| anyhow!("目标账号不存在: {account_id}"))?;
                        let proxy = crate::core::switcher::resolve_bound_proxy(&st, &acc)?;
                        let settings = st.load_settings().unwrap_or_default();
                        let actual_port = b
                            .ensure_ide_router_running(settings.ide_router_port)
                            .await?;
                        b.set_ide_route(&acc.id, &acc.email, proxy.clone()).await?;
                        let snap = b.ide_router_snapshot(actual_port).await;
                        emit_state(&st, &b, &art, &tx).await;
                        Ok(serde_json::json!({
                            "ok": true,
                            "account_id": acc.id,
                            "account_email": acc.email,
                            "proxy_name": proxy.name,
                            "ide_router_port": actual_port,
                            "generation": snap.generation,
                        }))
                    }
                    .await;
                    match res {
                        Ok(payload) => json_http_response("200 OK", &payload.to_string()),
                        Err(e) => {
                            let payload = serde_json::json!({ "ok": false, "error": e.to_string() });
                            json_http_response("400 Bad Request", &payload.to_string())
                        }
                    }
                } else if first.starts_with("POST /api/ide/switch") {
                    let parsed: serde_json::Value =
                        serde_json::from_str(req_body).unwrap_or_else(|_| serde_json::json!({}));
                    let is_auto = parsed["auto"].as_bool() == Some(true);
                    let target = match parsed["target"].as_str() {
                        Some("ide") => SwitchTarget::Ide,
                        Some("agy") => SwitchTarget::Agy,
                        _ => SwitchTarget::Classic,
                    };
                    let res = if parsed["best_next"].as_bool() == Some(true) {
                        let group_override = parsed["group"].as_str();
                        switch_to_best_next_ide_inner(&st, &b, &art, None, None, group_override)
                            .await
                    } else if let Some(q) = parsed["query"].as_str() {
                        let _guard = art.switch_lock.lock().await;
                        match resolve_account_query(&st, q) {
                            Ok(acc) => {
                                perform_account_switch(
                                    &st,
                                    &b,
                                    &acc.id,
                                    SwitchOptions {
                                        target,
                                        launch_after_switch: parsed["launch"]
                                            .as_bool()
                                            .unwrap_or(true),
                                        agy_continue: false,
                                        force_if_agy_running: parsed["force"]
                                            .as_bool()
                                            .unwrap_or(false),
                                    },
                                )
                                .await
                            }
                            Err(e) => Err(e),
                        }
                    } else {
                        Err(anyhow!("缺少 query 或 best_next 参数"))
                    };
                    match res {
                        Ok(out) => {
                            if is_auto {
                                *art.last_auto_switch_at.lock().await =
                                    chrono::Utc::now().timestamp();
                            }
                            let _ = tx.send(BackendEvent::SwitchCompleted(Ok(out.clone()))).await;
                            emit_state(&st, &b, &art, &tx).await;
                            let payload = serde_json::json!({
                                "ok": true,
                                "email": out.email,
                                "proxy_name": out.proxy_name,
                                "local_port": out.local_port,
                                "ide_router_port": out.ide_router_port,
                                "launched": out.launched,
                                "scope_cleared": out.scope_cleared,
                                "app_storage_synced": out.app_storage_synced,
                            });
                            json_http_response("200 OK", &payload.to_string())
                        }
                        Err(e) => {
                            let msg = e.to_string();
                            let _ = tx
                                .send(BackendEvent::SwitchCompleted(Err(msg.clone())))
                                .await;
                            emit_state(&st, &b, &art, &tx).await;
                            let payload = serde_json::json!({ "ok": false, "error": msg });
                            json_http_response("400 Bad Request", &payload.to_string())
                        }
                    }
                } else if is_oauth_callback {
                    let body = "<html><head><meta charset='utf-8'><title>OAuth Callback Ready</title></head><body style='font-family:sans-serif;text-align:center;padding:48px'><h2 id='oauth-done' style='color:#10b981'>Antigravity OAuth 授权码已捕获</h2><p>正在经专属桥接换取令牌并刷新配额...</p></body></html>";
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    )
                } else if first.starts_with("GET /api/bridges") {
                    let snaps = b.status_snapshots().await;
                    let ports: Vec<u16> = snaps.into_iter().map(|s| s.local_port).collect();
                    let body = serde_json::to_string(&ports).unwrap_or_else(|_| "[]".into());
                    json_http_response("200 OK", &body)
                } else {
                    let payload = serde_json::json!({ "ok": false, "error": "not found" });
                    json_http_response("404 Not Found", &payload.to_string())
                };
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
}

/// 零风控本地只读 IDE 自动换号守护循环：
/// 仅读本地 `DevToolsActivePort` 回环、SQLite 活跃会话库与日志尾部，绝不向 Google 发后台轮询请求。
/// 支持自定义触发阈值、常用账号编排顺位、三层防打断锁（前端 + SQLite + 连续空闲缓冲 + 倒计时逐秒复核）以及半自动提醒模式。
fn spawn_auto_switch_monitor(
    store: Store,
    bridge: BridgeManager,
    auto_rt: Arc<AutoSwitchRuntime>,
    pt_host: PowertoolsHostHandle,
    evt_tx: Sender<BackendEvent>,
    mut stop_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut idle_since: Option<i64> = None;
        let mut last_notified_key: Option<String> = None;
        loop {
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                _ = interval.tick() => {
                    let settings = store.load_settings().unwrap_or_default();
                    let trigger_pct = settings.auto_switch_trigger_pct.clamp(0, 50);
                    let probe = probe_running_ide_readonly(&settings.auto_switch_quota_group, trigger_pct).await;
                    let now = chrono::Utc::now().timestamp();

                    // 将只读拿到的实时额度同步到当前账号本地缓存（零外网请求）
                    if probe.cdp_connected && !probe.quota_groups.is_empty() {
                        if let Some(ref em) = probe.email {
                            if let Ok(Some(mut acc)) = store.find_account_by_email(em) {
                                if merge_live_probe_into_account(&mut acc, &probe) {
                                    let _ = store.upsert_account(&acc);
                                }
                            }
                        }
                    }

                    // 更新只读运行态快照
                    {
                        let mut st = auto_rt.status.write().await;
                        st.enabled = settings.auto_switch_enabled;
                        st.quota_group = settings.auto_switch_quota_group.clone();
                        st.trigger_pct = trigger_pct;
                        st.mode = settings.auto_switch_mode.clone();
                        st.ide_running = probe.ide_running;
                        st.cdp_connected = probe.cdp_connected;
                        st.live_email = probe.email.clone();
                        st.active_model = probe.active_model.clone();
                        st.is_turn_running = probe.is_turn_running;
                        st.active_agent_count = probe.active_agent_count;
                        st.depleted_group = probe.depleted_group.clone();
                        st.trigger_remaining_pct = probe.trigger_remaining_pct;
                    }

                    // 原版前端长驻宿主在线时，由页面内原生倒计时条经 `accounts.switch`（共用 switch_lock 与 SQLite 活跃兜底锁）主导自动换号，防双重触发
                    if pt_host.is_connected() && settings.ide_enhance_enabled && probe.cdp_connected {
                        idle_since = None;
                        continue;
                    }

                    if !settings.auto_switch_enabled || !probe.ide_running {
                        idle_since = None;
                        last_notified_key = None;
                        let mut st = auto_rt.status.write().await;
                        st.idle_grace_remaining_secs = None;
                        st.notify_target_id = None;
                        st.notify_target_email = None;
                        st.notify_target_alias = None;
                        continue;
                    }

                    // 确认是否存在低于阈值或耗尽信号
                    let depleted_key = if let Some(ref dg) = probe.depleted_group {
                        Some(dg.clone())
                    } else if probe.log_quota_error {
                        Some(
                            probe
                                .active_model
                                .as_deref()
                                .map(crate::core::autoswitch::resolve_model_quota_group)
                                .filter(|s| !s.is_empty())
                                .unwrap_or("gemini")
                                .to_string(),
                        )
                    } else {
                        None
                    };

                    let Some(depleted_group) = depleted_key else {
                        idle_since = None;
                        last_notified_key = None;
                        let mut st = auto_rt.status.write().await;
                        st.idle_grace_remaining_secs = None;
                        st.notify_target_id = None;
                        st.notify_target_email = None;
                        st.notify_target_alias = None;
                        continue;
                    };

                    // 冷却与 snooze 校验
                    if now < *auto_rt.snoozed_until.lock().await {
                        idle_since = None;
                        continue;
                    }
                    let last_sw = *auto_rt.last_auto_switch_at.lock().await;
                    if last_sw > 0
                        && (now - last_sw) < settings.auto_switch_cooldown_secs.max(30) as i64
                    {
                        idle_since = None;
                        continue;
                    }

                    let rem_desc = match probe.trigger_remaining_pct {
                        Some(p) if trigger_pct > 0 => format!("剩余 {p}% (≤ {trigger_pct}%)"),
                        _ => "已耗尽".to_string(),
                    };

                    // 防打断第 1+2 层：前端或 SQLite 存在活跃 Agent 时绝对不打断，清零空闲计时并挂起等待
                    if probe.is_turn_running {
                        idle_since = None;
                        let busy_cnt = probe.active_agent_count.max(1);
                        let mut st = auto_rt.status.write().await;
                        st.idle_grace_remaining_secs = None;
                        st.last_message = Some(format!(
                            "检测到 {} {}，有 {} 个 Agent 正在工作，已挂起等待本轮结束",
                            depleted_group, rem_desc, busy_cnt
                        ));
                        continue;
                    }

                    // 防打断第 3 层：要求全部 Agent 连续空闲达到缓冲秒数（防工具调用间隙误判）
                    let grace_secs = settings.auto_switch_idle_grace_secs.clamp(0, 60) as i64;
                    if grace_secs > 0 {
                        let start = *idle_since.get_or_insert(now);
                        let elapsed = (now - start).max(0);
                        if elapsed < grace_secs {
                            let rem_grace = (grace_secs - elapsed) as u64;
                            let mut st = auto_rt.status.write().await;
                            st.idle_grace_remaining_secs = Some(rem_grace);
                            st.last_message = Some(format!(
                                "检测到 {} {}，Agent 刚结束，静默确认空闲中（剩余 {}s）",
                                depleted_group, rem_desc, rem_grace
                            ));
                            continue;
                        }
                    }
                    {
                        let mut st = auto_rt.status.write().await;
                        st.idle_grace_remaining_secs = None;
                    }

                    // 挑选最佳接力候选（优先用户编排队列）
                    let accounts = store.list_accounts().unwrap_or_default();
                    let proxies = store.list_proxies().unwrap_or_default();
                    let (keyring_email, _) = detect_active_system_state(&settings);
                    let current_email = probe.email.as_deref().or(keyring_email.as_deref());
                    let candidates = rank_auto_switch_candidates_with_order(
                        &accounts,
                        &proxies,
                        None,
                        current_email,
                        &depleted_group,
                        probe.active_model.as_deref().unwrap_or(""),
                        &settings.auto_switch_quota_group,
                        settings.auto_switch_min_pct,
                        trigger_pct,
                        &settings.auto_switch_order,
                        settings.auto_switch_fallback_pool,
                        now,
                    );
                    let Some(best) = candidates.into_iter().next() else {
                        let mut st = auto_rt.status.write().await;
                        st.last_message = Some(format!(
                            "当前账号 {} {}，但暂无可用的接力候选账号{}",
                            depleted_group,
                            rem_desc,
                            if !settings.auto_switch_order.is_empty() && !settings.auto_switch_fallback_pool {
                                "（已设为严格仅限编排队列）"
                            } else {
                                ""
                            }
                        ));
                        continue;
                    };

                    let target_display = if best.cli_alias.is_empty() {
                        best.email.clone()
                    } else {
                        format!("[{}] {}", best.cli_alias, best.email)
                    };
                    let target_alias = if best.cli_alias.is_empty() {
                        None
                    } else {
                        Some(best.cli_alias.clone())
                    };

                    // 半自动模式（notify）：仅提醒建议切换，绝不自动重启 IDE
                    if settings.auto_switch_mode.eq_ignore_ascii_case("notify") {
                        let notify_key = format!(
                            "{}:{}:{}",
                            current_email.unwrap_or(""),
                            depleted_group,
                            best.account_id
                        );
                        {
                            let mut st = auto_rt.status.write().await;
                            st.notify_target_id = Some(best.account_id.clone());
                            st.notify_target_email = Some(best.email.clone());
                            st.notify_target_alias = target_alias;
                            st.last_message = Some(format!(
                                "检测到 {} {}，建议手动切换至 {} ({})",
                                depleted_group, rem_desc, target_display, best.reason
                            ));
                        }
                        if last_notified_key.as_deref() != Some(notify_key.as_str()) {
                            last_notified_key = Some(notify_key);
                            let _ = evt_tx
                                .send(BackendEvent::ToastOk(format!(
                                    "提醒：{} {}，建议在总览一键切至 {} ({})",
                                    depleted_group, rem_desc, target_display, best.proxy_name
                                )))
                                .await;
                        }
                        continue;
                    }

                    // 全自动模式：进入 5 秒可取消倒计时缓冲，期间每秒复核 SQLite 防打断
                    let (cancel_tx, mut cancel_rx) = watch::channel(false);
                    {
                        *auto_rt.cancel_countdown_tx.lock().await = Some(cancel_tx);
                        let mut st = auto_rt.status.write().await;
                        st.pending_target_email = Some(best.email.clone());
                        st.pending_target_alias = target_alias;
                        st.pending_target_proxy = Some(best.proxy_name.clone());
                        st.countdown_secs_remaining = Some(5);
                        st.last_message = Some(format!(
                            "检测到 {} {}，5 秒后自动切换至 {} ({}) 并重启 Antigravity",
                            depleted_group, rem_desc, target_display, best.proxy_name
                        ));
                    }
                    let _ = evt_tx
                        .send(BackendEvent::ToastOk(format!(
                            "检测到 {} {}，5 秒后自动切至 {} ({})（可在总览取消）",
                            depleted_group, rem_desc, target_display, best.proxy_name
                        )))
                        .await;

                    let mut cancelled = false;
                    let mut aborted_by_agent = false;
                    for rem in (1..=5u64).rev() {
                        // 倒计时期间实时检查 SQLite 活跃会话（遇加锁报错 Fail-Closed 视为繁忙中止）
                        let busy_now = tokio::task::spawn_blocking(
                            crate::core::session_telemetry::detect_active_agent_activity_checked,
                        )
                        .await
                        .ok()
                        .and_then(|r| r.ok())
                        .map(|a| a.active_count > 0)
                        .unwrap_or(true);
                        if busy_now {
                            aborted_by_agent = true;
                            cancelled = true;
                            break;
                        }
                        {
                            let mut st = auto_rt.status.write().await;
                            st.countdown_secs_remaining = Some(rem);
                        }
                        tokio::select! {
                            _ = stop_rx.changed() => {
                                if *stop_rx.borrow() {
                                    cancelled = true;
                                    break;
                                }
                            }
                            _ = cancel_rx.changed() => {
                                if *cancel_rx.borrow() {
                                    cancelled = true;
                                    break;
                                }
                            }
                            _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                        }
                    }

                    *auto_rt.cancel_countdown_tx.lock().await = None;
                    {
                        let mut st = auto_rt.status.write().await;
                        st.pending_target_email = None;
                        st.pending_target_alias = None;
                        st.pending_target_proxy = None;
                        st.countdown_secs_remaining = None;
                        if aborted_by_agent {
                            st.last_message = Some("检测到新 Agent 任务启动，已自动中止切号倒计时并继续等待".into());
                        }
                    }
                    if cancelled {
                        idle_since = None;
                        continue;
                    }

                    // 倒计时结束前二次复核：是否仍开启、仍触发阈值、仍空闲
                    let latest_settings = store.load_settings().unwrap_or_default();
                    if !latest_settings.auto_switch_enabled
                        || latest_settings.auto_switch_mode.eq_ignore_ascii_case("notify")
                    {
                        idle_since = None;
                        continue;
                    }
                    let latest_trigger_pct = latest_settings.auto_switch_trigger_pct.clamp(0, 50);
                    let recheck = probe_running_ide_readonly(
                        &latest_settings.auto_switch_quota_group,
                        latest_trigger_pct,
                    )
                    .await;
                    if !recheck.ide_running || recheck.is_turn_running {
                        idle_since = None;
                        continue;
                    }
                    if recheck.depleted_group.is_none() && !recheck.log_quota_error {
                        idle_since = None;
                        continue;
                    }

                    // 执行串行切换（切换 18921 出口 + 换凭据/指纹 + 重启 IDE）
                    let res = {
                        let _guard = auto_rt.switch_lock.lock().await;
                        perform_account_switch(
                            &store,
                            &bridge,
                            &best.account_id,
                            SwitchOptions {
                                target: SwitchTarget::Classic,
                                launch_after_switch: true,
                                agy_continue: false,
                                force_if_agy_running: false,
                            },
                        )
                        .await
                    };

                    idle_since = None;
                    last_notified_key = None;
                    *auto_rt.last_auto_switch_at.lock().await = chrono::Utc::now().timestamp();
                    match res {
                        Ok(outcome) => {
                            {
                                let mut st = auto_rt.status.write().await;
                                st.last_message = Some(format!(
                                    "已自动接力切换至 {} ({}) 并按独立路由重启 Antigravity",
                                    outcome.email, outcome.proxy_name
                                ));
                            }
                            let _ = evt_tx
                                .send(BackendEvent::SwitchCompleted(Ok(outcome)))
                                .await;
                        }
                        Err(e) => {
                            let msg = format!("自动换号失败: {e}");
                            {
                                let mut st = auto_rt.status.write().await;
                                st.last_message = Some(msg.clone());
                            }
                            let _ = evt_tx.send(BackendEvent::ToastErr(msg)).await;
                        }
                    }
                    emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
                }
            }
        }
    });
}

async fn run_backend_loop(
    store: Store,
    cmd_rx: Receiver<BackendCmd>,
    evt_tx: Sender<BackendEvent>,
) {
    // 启动时先检查是否存在上次 MCP 进程崩溃/强杀残留的 Keyring 暂借租约，若有则先自动无损还原
    {
        let data_dir = store.data_dir().to_path_buf();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(lock) = crate::core::keyring_win::CrossProcessKeyringLock::acquire(5_000) {
                crate::core::keyring_win::recover_stale_keyring_lease_if_any(
                    &data_dir,
                    lock.was_abandoned(),
                );
            }
        })
        .await;
    }

    let bridge = BridgeManager::new();
    let settings = store.load_settings().unwrap_or_default();
    let auto_rt = Arc::new(AutoSwitchRuntime::new(&settings));
    let (monitor_stop_tx, monitor_stop_rx) = watch::channel(false);

    // 启动纯 Rust 长驻 Powertools CDP Binding 宿主（100% 完整原版前端，零 Node.js 依赖）
    let pt_host = {
        let tx_show = evt_tx.clone();
        let st_cb = store.clone();
        let br_cb = bridge.clone();
        let art_cb = auto_rt.clone();
        let tx_state = evt_tx.clone();
        let tx_toast = evt_tx.clone();
        let tx_sw = evt_tx.clone();
        let rt_handle = tokio::runtime::Handle::current();
        spawn_powertools_host(HostCallbacks {
            store: store.clone(),
            bridge: bridge.clone(),
            switch_lock: auto_rt.switch_lock.clone(),
            last_auto_switch_at: auto_rt.last_auto_switch_at.clone(),
            on_show_window: Arc::new(move || {
                let _ = tx_show.try_send(BackendEvent::ShowMainWindow);
            }),
            on_state_changed: Arc::new(move || {
                let st = st_cb.clone();
                let br = br_cb.clone();
                let art = art_cb.clone();
                let tx = tx_state.clone();
                rt_handle.spawn(async move {
                    emit_state(&st, &br, &art, &tx).await;
                });
            }),
            on_toast: Arc::new(move |ok, msg| {
                let evt = if ok {
                    BackendEvent::ToastOk(msg)
                } else {
                    BackendEvent::ToastErr(msg)
                };
                let _ = tx_toast.try_send(evt);
            }),
            on_switch_done: Arc::new(move |res| {
                let _ = tx_sw.try_send(BackendEvent::SwitchCompleted(res));
            }),
        })
    };

    spawn_control_server(
        settings.control_port,
        store.clone(),
        bridge.clone(),
        auto_rt.clone(),
        pt_host.clone(),
        evt_tx.clone(),
    )
    .await;

    // 冷启动路径自愈（<2ms）：老用户自动跳过引导；若便携目录搬家则静默校准已启用的快捷方式/自启/shims/statusLine
    let mut settings = settings;
    {
        let store_heal = store.clone();
        let settings_heal = settings.clone();
        if let Ok(updated) = tokio::task::spawn_blocking(move || {
            heal_deployed_paths_on_startup(&store_heal, settings_heal)
        })
        .await
        {
            settings = updated;
        }
    }

    // 启动即同步所有已启用出口端口、热加载分流策略并将 IDE 动态路由口 (18921) 对齐至当前激活账号（绝不发起发往 Google 的并发请求）
    bridge
        .set_ide_split_policy(IdeSplitPolicy::from_settings(&settings))
        .await;
    if let Ok(proxies) = store.list_proxies() {
        let _ = bridge.sync_nodes(&proxies).await;
    }
    let _ = sync_ide_route_to_active_account(&store, &bridge).await;

    let refresh_pass_lock = Arc::new(Mutex::new(()));
    let refresh_backoff: Arc<Mutex<HashMap<String, i64>>> = Arc::new(Mutex::new(HashMap::new()));
    let anchor_pass_lock = Arc::new(Mutex::new(()));
    let anchor_backoff: Arc<Mutex<HashMap<String, i64>>> = Arc::new(Mutex::new(HashMap::new()));

    spawn_auto_switch_monitor(
        store.clone(),
        bridge.clone(),
        auto_rt.clone(),
        pt_host.clone(),
        evt_tx.clone(),
        monitor_stop_rx,
    );

    spawn_quota_auto_refresh_loop(
        store.clone(),
        bridge.clone(),
        auto_rt.clone(),
        evt_tx.clone(),
        refresh_pass_lock.clone(),
        refresh_backoff.clone(),
        monitor_stop_tx.subscribe(),
    );

    spawn_weekly_anchor_loop(
        store.clone(),
        bridge.clone(),
        auto_rt.clone(),
        evt_tx.clone(),
        anchor_pass_lock.clone(),
        anchor_backoff.clone(),
        monitor_stop_tx.subscribe(),
    );

    spawn_bridge_relay_reconciler(
        store.clone(),
        auto_rt.clone(),
        evt_tx.clone(),
        monitor_stop_tx.subscribe(),
    );

    emit_state(&store, &bridge, &auto_rt, &evt_tx).await;

    let oauth_cancel: Arc<tokio::sync::Mutex<Option<watch::Sender<bool>>>> =
        Arc::new(tokio::sync::Mutex::new(None));
    let oauth_profile_dir: Arc<tokio::sync::Mutex<Option<PathBuf>>> =
        Arc::new(tokio::sync::Mutex::new(None));
    let camoufox_installing = Arc::new(AtomicBool::new(false));

    while let Ok(cmd) = cmd_rx.recv().await {
        match cmd {
            BackendCmd::LoadAll => {
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::RefreshLiveTelemetry => {
                let settings = store.load_settings().unwrap_or_default();
                let proxies = store.list_proxies().unwrap_or_default();
                let bridges = bridge.status_snapshots_for(&proxies).await;
                let ide_router = bridge.ide_router_snapshot(settings.ide_router_port).await;
                let auto_switch = auto_rt.snapshot(&settings).await;
                let hop_status = probe_hop_status(&settings.default_local_hop).await;
                let reg_raw = settings.browser_registry_path.trim().to_string();
                let router_port = settings.ide_router_port;
                let data_dir_for_acp = store.data_dir().to_path_buf();
                let (browser_registry, ide_runtime, running_browser_profiles, acp_live_sessions) =
                    tokio::task::spawn_blocking(move || {
                        let reg = if reg_raw.is_empty() {
                            BrowserRegistrySummary::default()
                        } else {
                            detect_browser_registry(&PathBuf::from(&reg_raw))
                        };
                        let runtime = inspect_ide_runtime(SwitchTarget::Classic, router_port);
                        let running_profiles = list_running_browser_profiles();
                        let acp_sessions = list_live_acp_sessions(&data_dir_for_acp);
                        (reg, runtime, running_profiles, acp_sessions)
                    })
                    .await
                    .unwrap_or_default();
                let mut gemini_bridge = auto_rt.gemini_bridge.snapshot(store.data_dir()).await;
                gemini_bridge.relay = auto_rt.relay.summary(&store).await;
                let _ = evt_tx
                    .send(BackendEvent::TelemetryUpdated {
                        bridges,
                        ide_router,
                        auto_switch,
                        hop_status,
                        browser_registry,
                        ide_runtime,
                        running_browser_profiles,
                        acp_live_sessions,
                        gemini_bridge,
                    })
                    .await;
            }
            BackendCmd::SyncBrowserRegistry { mode } => {
                let settings = store.load_settings().unwrap_or_default();
                let reg_raw = settings.browser_registry_path.trim().to_string();
                if reg_raw.is_empty() {
                    let _ = evt_tx
                        .send(BackendEvent::ToastErr(
                            "尚未配置外部代理台账文件路径，请先在设置页填写或在代理页手动添加节点".into(),
                        ))
                        .await;
                    continue;
                }
                let reg_path = PathBuf::from(&reg_raw);
                let hop_opt = {
                    let h = settings.default_local_hop.trim();
                    if h.is_empty() { None } else { Some(h) }
                };
                match import_from_browser_registry(
                    &store,
                    &reg_path,
                    mode,
                    hop_opt,
                ) {
                    Ok((added, updated, warns)) => {
                        if let Ok(proxies) = store.list_proxies() {
                            let _ = bridge.sync_nodes(&proxies).await;
                        }
                        let mut msg = format!(
                            "已同步外部代理台账（{}）：新增 {added}，更新 {updated}",
                            mode.label()
                        );
                        if !warns.is_empty() {
                            msg.push_str(&format!("，已自动拦截禁用 {} 条风险/清退节点", warns.len()));
                        }
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                if let Ok(proxies) = store.list_proxies() {
                    bridge.refresh_ide_route_from_nodes(&proxies).await;
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::ToggleProxyBridgeMode { proxy_id, mode } => {
                match store.get_proxy(&proxy_id) {
                    Ok(Some(mut node)) => {
                        if mode == BridgeMode::External && node.external_port.is_none() {
                            let _ = evt_tx
                                .send(BackendEvent::ToastErr(format!(
                                    "节点 {} 未关联外部 108XX 端口，请先在编辑中填写外部端口或使用内置 109XX 托管",
                                    node.name
                                )))
                                .await;
                        } else {
                            node.bridge_mode = mode;
                            if let Err(e) = store.upsert_proxy(&node) {
                                let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                            } else {
                                if let Ok(proxies) = store.list_proxies() {
                                    let _ = bridge.sync_nodes(&proxies).await;
                                    bridge.refresh_ide_route_from_nodes(&proxies).await;
                                }
                                let _ = evt_tx
                                    .send(BackendEvent::ToastOk(format!(
                                        "{} 已切换为 {} (127.0.0.1:{})",
                                        node.name,
                                        mode.label(),
                                        node.effective_port()
                                    )))
                                    .await;
                            }
                        }
                    }
                    Ok(None) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr("节点不存在".into())).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::SyncBridges => {
                match store.list_proxies() {
                    Ok(proxies) => {
                        let results = bridge.sync_nodes(&proxies).await;
                        bridge.refresh_ide_route_from_nodes(&proxies).await;
                        let _ = sync_ide_route_to_active_account(&store, &bridge).await;
                        let failed: Vec<String> = results
                            .into_iter()
                            .filter_map(|(id, r)| r.err().map(|e| format!("{id}: {e}")))
                            .collect();
                        if failed.is_empty() {
                            let _ = evt_tx
                                .send(BackendEvent::ToastOk("全部已启用出口桥接与 Antigravity 动态路由已同步在线".into()))
                                .await;
                        } else {
                            let _ = evt_tx
                                .send(BackendEvent::ToastErr(format!(
                                    "部分桥接端口监听失败: {}",
                                    failed.join("; ")
                                )))
                                .await;
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::SaveSettings(s) => {
                // 接力持棒字段只允许经专用命令修改：保留库中当前值，防止设置页用旧快照覆盖（含 CLI 改动）
                let mut s = s;
                if let Ok(cur) = store.load_settings() {
                    s.gemini_bridge_relay_enabled = cur.gemini_bridge_relay_enabled;
                    s.gemini_bridge_relay_auto_switch = cur.gemini_bridge_relay_auto_switch;
                    s.gemini_bridge_relay_observer_read = cur.gemini_bridge_relay_observer_read;
                    s.gemini_bridge_relay_cooldown_minutes = cur.gemini_bridge_relay_cooldown_minutes;
                    if s.window_bounds.is_none() {
                        s.window_bounds = cur.window_bounds;
                    }
                }
                match store.save_settings(&s) {
                    Ok(()) => {
                        bridge
                            .set_ide_split_policy(IdeSplitPolicy::from_settings(&s))
                            .await;
                        let _ = sync_ide_route_to_active_account(&store, &bridge).await;
                        pt_host.set_enabled(s.ide_enhance_enabled);
                        pt_host.broadcast_settings(store.data_dir(), &s).await;
                        if let Ok(accs) = store.list_accounts() {
                            sync_cli_shims_if_installed(store.data_dir(), &accs, s.cli_override_agy);
                        }
                        let _ = evt_tx.send(BackendEvent::ToastOk("系统设置已保存".into())).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::SetPrivacyMask(enabled) => {
                let mut s = store.load_settings().unwrap_or_default();
                if s.privacy_mask_accounts != enabled {
                    s.privacy_mask_accounts = enabled;
                    if let Err(e) = store.save_settings(&s) {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::SetAccountSort {
                mode,
                dir,
                custom_order,
            } => {
                let norm_mode = crate::core::models::normalize_account_sort_mode(&mode).to_string();
                let norm_dir = crate::core::models::normalize_account_sort_dir(&dir).to_string();
                let norm_order = crate::core::models::normalize_account_custom_order(&custom_order);
                let mut s = store.load_settings().unwrap_or_default();
                if s.account_sort_mode != norm_mode
                    || s.account_sort_dir != norm_dir
                    || s.account_custom_order != norm_order
                {
                    s.account_sort_mode = norm_mode;
                    s.account_sort_dir = norm_dir;
                    s.account_custom_order = norm_order;
                    if let Err(e) = store.save_settings(&s) {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::SetAppearance {
                theme,
                theme_preset,
                theme_accent,
                ui_density,
                quota_bar_style,
                quota_color_mode,
                quota_reset_format,
                tray_title_mode,
                ui_zoom_pct,
                sync_floating_hud_theme,
            } => {
                let ui_zoom_pct = crate::core::models::clamp_ui_zoom_pct(ui_zoom_pct);
                let mut s = store.load_settings().unwrap_or_default();
                let changed = s.theme != theme
                    || s.theme_preset != theme_preset
                    || s.theme_accent != theme_accent
                    || s.ui_density != ui_density
                    || s.quota_bar_style != quota_bar_style
                    || s.quota_color_mode != quota_color_mode
                    || s.quota_reset_format != quota_reset_format
                    || s.tray_title_mode != tray_title_mode
                    || s.ui_zoom_pct != ui_zoom_pct
                    || s.sync_floating_hud_theme != sync_floating_hud_theme;
                if changed {
                    s.theme = theme;
                    s.theme_preset = theme_preset;
                    s.theme_accent = theme_accent;
                    s.ui_density = ui_density;
                    s.quota_bar_style = quota_bar_style;
                    s.quota_color_mode = quota_color_mode;
                    s.quota_reset_format = quota_reset_format;
                    s.tray_title_mode = tray_title_mode;
                    s.ui_zoom_pct = ui_zoom_pct;
                    s.sync_floating_hud_theme = sync_floating_hud_theme;
                    if let Err(e) = store.save_settings(&s) {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::SaveWindowBounds(bounds) => {
                if bounds.width.is_finite()
                    && bounds.height.is_finite()
                    && bounds.width >= 600.0
                    && bounds.height >= 420.0
                {
                    let mut s = store.load_settings().unwrap_or_default();
                    if s.window_bounds.as_ref() != Some(&bounds) {
                        s.window_bounds = Some(bounds);
                        let _ = store.save_settings(&s);
                    }
                }
            }
            BackendCmd::UpsertProxy(node) => {
                match store.upsert_proxy(&node) {
                    Ok(()) => {
                        if let Ok(proxies) = store.list_proxies() {
                            let _ = bridge.sync_nodes(&proxies).await;
                            bridge.refresh_ide_route_from_nodes(&proxies).await;
                        }
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk(format!(
                                "已保存出口 {} (127.0.0.1:{})",
                                node.name, node.local_port
                            )))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::CreateLocalProxyNode {
                addr,
                bind_unbound_accounts,
            } => {
                match create_or_reuse_local_proxy_node(
                    &store,
                    &bridge,
                    addr.as_deref(),
                    bind_unbound_accounts,
                )
                .await
                {
                    Ok(msg) => {
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::DeleteProxy(pid) => {
                match store.delete_proxy(&pid) {
                    Ok(()) => {
                        if let Ok(proxies) = store.list_proxies() {
                            let _ = bridge.sync_nodes(&proxies).await;
                            bridge.refresh_ide_route_from_nodes(&proxies).await;
                        }
                        let _ = evt_tx.send(BackendEvent::ToastOk("已删除出口节点".into())).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::ProbeProxy(pid) => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let Ok(Some(node)) = st.get_proxy(&pid) else {
                        let _ = tx.send(BackendEvent::ToastErr("出口节点不存在".into())).await;
                        return;
                    };
                    if let Err(e) = br.ensure_node_running(&node).await {
                        let _ = tx
                            .send(BackendEvent::ToastErr(format!("启动本地桥接失败: {e}")))
                            .await;
                        return;
                    }
                    let res = probe_node_via_bridge(&node).await;
                    let _ = st.update_proxy_probe(&res);
                    if let Ok(proxies) = st.list_proxies() {
                        br.refresh_ide_route_from_nodes(&proxies).await;
                    }
                    let _ = tx.send(BackendEvent::ProxyProbed(res)).await;
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::ImportProxiesText(raw) => {
                let hop = store
                    .load_settings()
                    .map(|s| s.default_local_hop)
                    .unwrap_or_default();
                match import_proxies_from_text(&store, &raw, Some(&hop)) {
                    Ok((added, skipped, warns)) => {
                        if let Ok(proxies) = store.list_proxies() {
                            let _ = bridge.sync_nodes(&proxies).await;
                        }
                        let mut msg = format!("出口导入完成：新增 {added}，跳过 {skipped}");
                        if !warns.is_empty() {
                            msg.push_str(&format!("（{} 条风险节点已默认禁用）", warns.len()));
                        }
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::BindAccountProxy {
                account_id,
                proxy_id,
            } => {
                match store.bind_account_proxy(&account_id, proxy_id.as_deref()) {
                    Ok(()) => {
                        match sync_ide_route_guarded_for_hot_reload(&store, &bridge).await {
                            Ok(HotReloadIdeRouteOutcome::DeferredWhileIdeRunning {
                                current_proxy,
                                pending_proxy,
                                ..
                            }) => {
                                let _ = evt_tx
                                    .send(BackendEvent::ToastOk(format!(
                                        "已更新绑定出口（{pending_proxy}）；当前 IDE 正在使用 {current_proxy} 运行，为防会话中途跳 IP 暂未热切，请切 IDE 或托管重启生效"
                                    )))
                                    .await;
                            }
                            _ => {
                                let _ = evt_tx
                                    .send(BackendEvent::ToastOk("已更新账号绑定出口".into()))
                                    .await;
                            }
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::UnbindDeadAccountsOnProxy(proxy_id) => {
                let proxy_name = store
                    .get_proxy(&proxy_id)
                    .ok()
                    .flatten()
                    .map(|p| p.name)
                    .unwrap_or_else(|| proxy_id.clone());
                let settings = store.load_settings().unwrap_or_default();
                let (active_email, _) = detect_active_system_state(&settings);
                let mut unbound = 0usize;
                if let Ok(accounts) = store.list_accounts() {
                    for acc in accounts {
                        if acc.bound_proxy_id.as_deref() != Some(proxy_id.as_str()) {
                            continue;
                        }
                        let is_dead =
                            acc.disabled || acc.quota.as_ref().is_some_and(|q| q.is_banned());
                        let is_current_active = active_email
                            .as_deref()
                            .is_some_and(|e| e.eq_ignore_ascii_case(&acc.email));
                        if is_dead && !is_current_active {
                            if store.bind_account_proxy(&acc.id, None).is_ok() {
                                unbound += 1;
                            }
                        }
                    }
                }
                if unbound > 0 {
                    let _ = evt_tx
                        .send(BackendEvent::ToastOk(format!(
                            "已从 {proxy_name} 解绑 {unbound} 个已封禁/停用账号"
                        )))
                        .await;
                } else {
                    let _ = evt_tx
                        .send(BackendEvent::ToastOk(format!(
                            "{proxy_name} 当前无需要解绑的封禁/停用账号"
                        )))
                        .await;
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::DeleteAccount(aid) => {
                match store.delete_account(&aid) {
                    Ok(()) => {
                        let _ = sync_ide_route_to_active_account(&store, &bridge).await;
                        let _ = evt_tx.send(BackendEvent::ToastOk("已移除账号记录".into())).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::ToggleAccountDisabled {
                account_id,
                disabled,
            } => {
                if let Ok(Some(mut acc)) = store.get_account(&account_id) {
                    acc.disabled = disabled;
                    if !disabled {
                        acc.disabled_reason = None;
                    }
                    let _ = store.upsert_account(&acc);
                    let _ = sync_ide_route_to_active_account(&store, &bridge).await;
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::ToggleAccountStarred {
                account_id,
                starred,
            } => {
                if let Err(e) = store.set_account_starred(&account_id, starred) {
                    let _ = evt_tx
                        .send(BackendEvent::ToastErr(format!("更新收藏状态失败: {e}")))
                        .await;
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::ExportAccountsToFile {
                account_ids,
                format,
            } => {
                let st = store.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let all = match st.list_accounts() {
                        Ok(list) => list,
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::ToastErr(format!("读取账号库失败: {e}")))
                                .await;
                            return;
                        }
                    };
                    let selected: Vec<AccountRecord> = account_ids
                        .iter()
                        .filter_map(|id| all.iter().find(|a| &a.id == id).cloned())
                        .collect();
                    let refs: Vec<&AccountRecord> = selected.iter().collect();
                    let content =
                        match crate::core::importer::format_accounts_credentials(&refs, format) {
                            Ok(c) => c,
                            Err(e) => {
                                let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                                return;
                            }
                        };
                    let default_name = crate::core::importer::suggest_export_filename(&refs, format);
                    let (filter_label, pattern) = format.dialog_filter();
                    let def_ext = format.file_ext();
                    let picked = tokio::task::spawn_blocking(move || {
                        crate::core::discovery::save_file_dialog(
                            "导出账号凭据",
                            &default_name,
                            filter_label,
                            pattern,
                            def_ext,
                        )
                    })
                    .await
                    .ok()
                    .flatten();
                    let Some(path) = picked else {
                        return;
                    };
                    let write_res = (|| -> anyhow::Result<()> {
                        crate::core::keyring_win::atomic_write(&path, content.as_bytes())?;
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::PermissionsExt;
                            let _ = std::fs::set_permissions(
                                &path,
                                std::fs::Permissions::from_mode(0o600),
                            );
                        }
                        Ok(())
                    })();
                    match write_res {
                        Ok(()) => {
                            let _ = tx
                                .send(BackendEvent::ToastOk(format!(
                                    "已导出 {} 个账号凭据至 {}",
                                    refs.len(),
                                    path.display()
                                )))
                                .await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::ToastErr(format!("保存凭据文件失败: {e}")))
                                .await;
                        }
                    }
                });
            }
            BackendCmd::ExportSyncBundle {
                passphrase,
                with_browser_profiles,
            } => {
                let st = store.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    if passphrase.chars().count() < 4 {
                        let _ = tx
                            .send(BackendEvent::ToastErr("加密口令至少需要 4 个字符".into()))
                            .await;
                        let _ = tx.send(BackendEvent::SyncBundleFinished).await;
                        return;
                    }
                    let default_name = format!(
                        "agy-route-sync-{}.agybundle",
                        chrono::Local::now().format("%Y%m%d-%H%M")
                    );
                    let picked = tokio::task::spawn_blocking(move || {
                        crate::core::discovery::save_file_dialog(
                            "导出加密同步包",
                            &default_name,
                            "agy-route 加密同步包 (*.agybundle)",
                            "*.agybundle",
                            "agybundle",
                        )
                    })
                    .await
                    .ok()
                    .flatten();
                    let Some(path) = picked else {
                        let _ = tx.send(BackendEvent::SyncBundleFinished).await;
                        return;
                    };
                    let opts = crate::core::bundle::BundleExportOptions {
                        with_browser_profiles,
                        ..Default::default()
                    };
                    let path_for_task = path.clone();
                    let res = tokio::task::spawn_blocking(move || {
                        crate::core::bundle::export_bundle(&st, &path_for_task, &passphrase, &opts)
                    })
                    .await;
                    match res {
                        Ok(Ok(summary)) => {
                            let kb = (summary.file_size_bytes as f64) / 1024.0;
                            let size_label = if kb >= 1024.0 {
                                format!("{:.2} MB", kb / 1024.0)
                            } else {
                                format!("{:.1} KB", kb)
                            };
                            let prof_note = if summary.browser_profile_count > 0 {
                                format!("、{} 个浏览器态", summary.browser_profile_count)
                            } else {
                                String::new()
                            };
                            let _ = tx
                                .send(BackendEvent::ToastOk(format!(
                                    "同步包已加密导出（{} 代理、{} 账号{}，{}）→ {}",
                                    summary.proxy_count,
                                    summary.account_count,
                                    prof_note,
                                    size_label,
                                    summary.output_path
                                )))
                                .await;
                        }
                        Ok(Err(e)) => {
                            let _ = tx
                                .send(BackendEvent::ToastErr(format!("导出同步包失败: {e}")))
                                .await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::ToastErr(format!("导出任务异常: {e}")))
                                .await;
                        }
                    }
                    let _ = tx.send(BackendEvent::SyncBundleFinished).await;
                });
            }
            BackendCmd::ImportSyncBundle {
                passphrase,
                replace,
                sync_local_hop,
            } => {
                let st = store.clone();
                let br = bridge.clone();
                let ar = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    if passphrase.chars().count() < 4 {
                        let _ = tx
                            .send(BackendEvent::ToastErr("解密口令至少需要 4 个字符".into()))
                            .await;
                        let _ = tx.send(BackendEvent::SyncBundleFinished).await;
                        return;
                    }
                    let picked = tokio::task::spawn_blocking(|| {
                        crate::core::discovery::pick_executable_dialog(
                            "选择加密同步包",
                            "agy-route 加密同步包 (*.agybundle)",
                            "*.agybundle",
                        )
                    })
                    .await
                    .ok()
                    .flatten();
                    let Some(path) = picked else {
                        let _ = tx.send(BackendEvent::SyncBundleFinished).await;
                        return;
                    };
                    let opts = crate::core::bundle::BundleImportOptions {
                        mode: Some(if replace {
                            crate::core::bundle::BundleImportMode::Replace
                        } else {
                            crate::core::bundle::BundleImportMode::Merge
                        }),
                        sync_local_hop,
                        sync_settings: true,
                    };
                    let st_task = st.clone();
                    let res = tokio::task::spawn_blocking(move || {
                        crate::core::bundle::import_bundle(&st_task, &path, &passphrase, &opts)
                    })
                    .await;
                    match res {
                        Ok(Ok(summary)) => {
                            emit_state(&st, &br, &ar, &tx).await;
                            let prof_note = if summary.browser_profiles_restored > 0 {
                                format!("、恢复 {} 个浏览器态", summary.browser_profiles_restored)
                            } else {
                                String::new()
                            };
                            let _ = tx
                                .send(BackendEvent::ToastOk(format!(
                                    "同步包导入完成（来源 {}，模式 {}）：新增/更新代理 {}/{}、账号 {}/{}{}",
                                    summary.source_os,
                                    summary.mode,
                                    summary.proxies_added,
                                    summary.proxies_updated,
                                    summary.accounts_added,
                                    summary.accounts_updated,
                                    prof_note
                                )))
                                .await;
                        }
                        Ok(Err(e)) => {
                            let _ = tx
                                .send(BackendEvent::ToastErr(format!("导入同步包失败: {e}")))
                                .await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::ToastErr(format!("导入任务异常: {e}")))
                                .await;
                        }
                    }
                    let _ = tx.send(BackendEvent::SyncBundleFinished).await;
                });
            }
            BackendCmd::RegenerateFingerprint(aid) => {
                if let Ok(Some(mut acc)) = store.get_account(&aid) {
                    acc.device_profile = DeviceProfile::generate();
                    if store.upsert_account(&acc).is_ok() {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk(format!(
                                "已为 {} 生成全新双层设备指纹",
                                acc.email
                            )))
                            .await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::RefreshSingleQuota(aid) => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let res = refresh_single_quota_inner(&st, &br, &aid).await;
                    match res {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::RefreshAllDueQuotas { force_all } => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                let lock = refresh_pass_lock.clone();
                let backoff = refresh_backoff.clone();
                let stop_rx = monitor_stop_tx.subscribe();
                tokio::spawn(async move {
                    run_staggered_quota_refresh_pass(
                        &st, &br, &art, &tx, &lock, &backoff, stop_rx, force_all,
                    )
                    .await;
                });
            }
            BackendCmd::UpdateWeeklyAnchorSettings {
                enabled,
                mode,
                weekday,
                time,
                scope,
                include_3p,
            } => {
                let mut s = store.load_settings().unwrap_or_default();
                s.weekly_anchor_enabled = enabled;
                s.weekly_anchor_mode =
                    crate::core::weekly_anchor::normalize_weekly_anchor_mode(&mode).to_string();
                s.weekly_anchor_weekday = weekday.clamp(1, 7);
                s.weekly_anchor_time = crate::core::weekly_anchor::normalize_hhmm(&time);
                s.weekly_anchor_scope =
                    crate::core::weekly_anchor::normalize_weekly_anchor_scope(&scope).to_string();
                s.weekly_anchor_include_3p = include_3p;
                if let Err(e) = store.save_settings(&s) {
                    let _ = evt_tx
                        .send(BackendEvent::ToastErr(format!("保存周额唤醒设置失败: {e}")))
                        .await;
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::RunWeeklyAnchorNow => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                let lock = anchor_pass_lock.clone();
                let backoff = anchor_backoff.clone();
                let stop_rx = monitor_stop_tx.subscribe();
                tokio::spawn(async move {
                    run_weekly_anchor_pass(
                        &st, &br, &art, &tx, &lock, &backoff, stop_rx, true,
                    )
                    .await;
                });
            }
            BackendCmd::RunWeeklyAnchorForAccount(aid) => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                let lock = anchor_pass_lock.clone();
                tokio::spawn(async move {
                    let Ok(_guard) = lock.try_lock() else {
                        let _ = tx
                            .send(BackendEvent::ToastOk("周额任务正在执行中，请稍候".into()))
                            .await;
                        return;
                    };
                    let settings = st.load_settings().unwrap_or_default();
                    let mut state = st.load_weekly_anchor_state().unwrap_or_default();
                    let now = chrono::Utc::now().timestamp();
                    match execute_single_weekly_anchor(
                        &st, &br, &settings, &aid, "manual", None, &mut state, now,
                    )
                    .await
                    {
                        Ok(Some((msg, _))) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Ok(None) => {
                            let _ = tx
                                .send(BackendEvent::ToastErr(
                                    "无法刷周额：账号不存在、已停用，或绑定出口异常/送中".into(),
                                ))
                                .await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::ToastErr(format!("刷周额失败: {e}")))
                                .await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::ProbeSingleBan(aid) => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let res = probe_single_ban_inner(&st, &br, &aid).await;
                    match res {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::SwitchAccount { account_id, opts } => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let _guard = art.switch_lock.lock().await;
                    match perform_account_switch(&st, &br, &account_id, opts).await {
                        Ok(outcome) => {
                            let _ = tx.send(BackendEvent::SwitchCompleted(Ok(outcome))).await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::SwitchCompleted(Err(e.to_string())))
                                .await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::LaunchIdeWithActiveRoute => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    match launch_ide_with_active_route_inner(&st, &br, &[]).await {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::TakeoverRunningIde => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    match takeover_running_ide_inner(&st, &br, &art).await {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::DetectEnvironment => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    emit_state(&st, &br, &art, &tx).await;
                    let _ = tx
                        .send(BackendEvent::ToastOk(
                            "已刷新本机 Antigravity 路径、托管状态与本地代理端口探测".into(),
                        ))
                        .await;
                });
            }
            BackendCmd::PickExecutablePath { target } => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let (title, label, pattern) = if cfg!(target_os = "macos") {
                        match target.as_str() {
                            "camoufox" => (
                                "选择 Camoufox.app 应用包或可执行文件",
                                "Camoufox (Camoufox.app)",
                                "*.app",
                            ),
                            "agy" => (
                                "选择 Antigravity CLI 可执行文件 (agy)",
                                "Antigravity CLI (agy)",
                                "*",
                            ),
                            _ => (
                                "选择 Antigravity.app 应用包或可执行文件",
                                "Antigravity (Antigravity.app)",
                                "*.app",
                            ),
                        }
                    } else {
                        match target.as_str() {
                            "camoufox" => (
                                "选择 Camoufox 可执行文件 (camoufox.exe)",
                                "Camoufox (camoufox.exe)",
                                "camoufox.exe;*.exe",
                            ),
                            "agy" => (
                                "选择 Antigravity CLI 可执行文件 (agy.exe)",
                                "Antigravity CLI (agy.exe)",
                                "agy.exe;*.exe",
                            ),
                            _ => (
                                "选择 Antigravity 可执行文件 (Antigravity.exe)",
                                "Antigravity (Antigravity.exe)",
                                "Antigravity.exe;*.exe",
                            ),
                        }
                    };
                    let picked = tokio::task::spawn_blocking(move || {
                        pick_executable_dialog(title, label, pattern)
                    })
                    .await
                    .ok()
                    .flatten();
                    if let Some(path) = picked {
                        let mut s = st.load_settings().unwrap_or_default();
                        let path_str = path.to_string_lossy().to_string();
                        if target == "camoufox" {
                            s.camoufox_executable = path_str.clone();
                        } else if target == "agy" {
                            s.agy_executable = path_str.clone();
                        } else {
                            s.antigravity_classic_executable = path_str.clone();
                        }
                        if let Err(e) = st.save_settings(&s) {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        } else {
                            let _ = tx
                                .send(BackendEvent::ToastOk(format!(
                                    "已更新客户端路径: {path_str}"
                                )))
                                .await;
                        }
                        emit_state(&st, &br, &art, &tx).await;
                    }
                });
            }
            BackendCmd::InstallAgyCli { proxy_addr } => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let norm_proxy = proxy_addr
                        .as_deref()
                        .map(crate::bridge::normalize_local_hop_input)
                        .filter(|s| !s.is_empty());
                    let toast_init = if cfg!(target_os = "macos") {
                        "正在打开终端执行官方 agy CLI 安装脚本，完成后将自动刷新状态..."
                    } else {
                        "正在打开 PowerShell 执行官方 agy CLI 安装脚本，完成后将自动刷新状态..."
                    };
                    let _ = tx.send(BackendEvent::ToastOk(toast_init.into())).await;
                    let res = tokio::task::spawn_blocking(move || -> Result<()> {
                        #[cfg(windows)]
                        {
                            let proxy_url = norm_proxy.as_deref().map(|raw| {
                                if raw.contains("://") {
                                    raw.to_string()
                                } else {
                                    format!("http://{raw}")
                                }
                            });
                            let mut cmd = std::process::Command::new("powershell.exe");
                            cmd.args([
                                "-NoProfile",
                                "-ExecutionPolicy",
                                "Bypass",
                                "-Command",
                                "Write-Host '[agy-route] 正在运行 Google 官方 Antigravity CLI 安装脚本...' -ForegroundColor Cyan; \
                                 irm https://antigravity.google/cli/install.ps1 | iex; \
                                 Write-Host ''; Write-Host '安装流程结束，可关闭本窗口返回 agy-route。' -ForegroundColor Green; \
                                 Start-Sleep -Seconds 2",
                            ]);
                            if let Some(ref p) = proxy_url {
                                cmd.env("HTTP_PROXY", p);
                                cmd.env("HTTPS_PROXY", p);
                                cmd.env("ALL_PROXY", p);
                                cmd.env("http_proxy", p);
                                cmd.env("https_proxy", p);
                                cmd.env("all_proxy", p);
                            }
                            let mut child = cmd
                                .spawn()
                                .map_err(|e| anyhow!("启动 PowerShell 安装窗口失败: {e}"))?;
                            let _ = child.wait();
                            Ok(())
                        }
                        #[cfg(target_os = "macos")]
                        {
                            let done_marker = std::env::temp_dir().join(format!(
                                "agy-route-cli-install-{}.done",
                                uuid::Uuid::new_v4()
                            ));
                            let _ = std::fs::remove_file(&done_marker);
                            let marker_q = format!("'{}'", done_marker.display().to_string().replace('\'', "'\\''"));
                            let proxy_prefix = norm_proxy
                                .as_deref()
                                .map(|raw| {
                                    let u = if raw.contains("://") {
                                        raw.to_string()
                                    } else {
                                        format!("http://{raw}")
                                    };
                                    let q = format!("'{}'", u.replace('\'', "'\\''"));
                                    format!(
                                        "export HTTP_PROXY={q} HTTPS_PROXY={q} ALL_PROXY={q} http_proxy={q} https_proxy={q} all_proxy={q} && "
                                    )
                                })
                                .unwrap_or_default();
                            let shell_cmd = format!(
                                "{proxy_prefix}printf '\\033[36m[agy-route] 正在执行 Google 官方 Antigravity CLI 安装脚本...\\033[0m\\n' && \
                                 (curl -fsSL https://antigravity.google/cli/install.sh | bash); \
                                 touch {marker_q}; \
                                 printf '\\n\\033[32m安装流程已结束，可关闭本窗口返回 agy-route。\\033[0m\\n'"
                            );
                            let apple_script = r#"
                                set cmdText to system attribute "AGY_INSTALL_CMD"
                                tell application "Terminal"
                                    activate
                                    do script cmdText
                                end tell
                            "#;
                            let out = std::process::Command::new("/usr/bin/osascript")
                                .arg("-e")
                                .arg(apple_script)
                                .env("AGY_INSTALL_CMD", shell_cmd)
                                .output()
                                .map_err(|e| anyhow!("启动 macOS Terminal 安装窗口失败: {e}"))?;
                            if !out.status.success() {
                                let err = String::from_utf8_lossy(&out.stderr);
                                anyhow::bail!("拉起 macOS Terminal 失败: {}", err.trim());
                            }
                            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
                            while std::time::Instant::now() < deadline {
                                if done_marker.exists() {
                                    let _ = std::fs::remove_file(&done_marker);
                                    break;
                                }
                                std::thread::sleep(std::time::Duration::from_millis(500));
                            }
                            Ok(())
                        }
                        #[cfg(not(any(windows, target_os = "macos")))]
                        {
                            let _ = norm_proxy;
                            anyhow::bail!("当前平台暂不支持一键安装 agy CLI")
                        }
                    })
                    .await
                    .map_err(|e| anyhow!("安装线程异常: {e}"))
                    .and_then(|r| r);

                    match res {
                        Ok(()) => {
                            let s = st.load_settings().unwrap_or_default();
                            if let Some(p) = crate::core::process::detect_agy_cli_path(&s) {
                                let _ = tx
                                    .send(BackendEvent::ToastOk(format!(
                                        "agy CLI 安装成功：{}",
                                        p.display()
                                    )))
                                    .await;
                            } else {
                                let _ = tx
                                    .send(BackendEvent::ToastOk(
                                        "安装窗口已关闭；若刚完成安装，可点击右上角「重新探测」刷新"
                                            .into(),
                                    ))
                                    .await;
                            }
                            emit_state(&st, &br, &art, &tx).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                });
            }
            BackendCmd::ProbeLocalHop { addr } => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let norm = crate::bridge::normalize_local_hop_input(&addr);
                    if norm.is_empty() {
                        let _ = tx
                            .send(BackendEvent::ToastOk(
                                "当前为直连模式（不使用本地前置跳板）".into(),
                            ))
                            .await;
                        return;
                    }
                    let stripped = norm
                        .trim_start_matches("http://")
                        .trim_start_matches("https://")
                        .trim_start_matches("socks5://")
                        .trim_start_matches("socks5h://")
                        .trim_end_matches('/');
                    let parsed = stripped.rsplit_once(':').and_then(|(h, p)| {
                        let host = h.trim().trim_matches(['[', ']']);
                        p.trim().parse::<u16>().ok().map(|port| (host.to_string(), port))
                    });
                    let Some((host, port)) = parsed else {
                        let _ = tx
                            .send(BackendEvent::ToastErr(format!(
                                "代理地址格式无效：{addr}（请填纯端口号如 7890，或 127.0.0.1:7890）"
                            )))
                            .await;
                        return;
                    };
                    match crate::bridge::check_local_port_open(&host, port, 800).await {
                        Some(ms) => {
                            let _ = tx
                                .send(BackendEvent::ToastOk(format!(
                                    "前置代理 {host}:{port} 已在线连通（{ms}ms）"
                                )))
                                .await;
                            emit_state(&st, &br, &art, &tx).await;
                        }
                        None => {
                            let _ = tx
                                .send(BackendEvent::ToastErr(format!(
                                    "端口 {host}:{port} 当前未监听，请确认代理客户端已启动且端口一致"
                                )))
                                .await;
                        }
                    }
                });
            }
            BackendCmd::SwitchToBestNextIde => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    match switch_to_best_next_ide_inner(&st, &br, &art, None, None, None).await {
                        Ok(outcome) => {
                            let _ = tx.send(BackendEvent::SwitchCompleted(Ok(outcome))).await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::SwitchCompleted(Err(e.to_string())))
                                .await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::CancelPendingAutoSwitch => {
                auto_rt.cancel_pending().await;
                let _ = evt_tx
                    .send(BackendEvent::ToastOk("已取消本次自动换号（3 分钟内暂停提醒）".into()))
                    .await;
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::InstallIdeShortcut => {
                let s = store.load_settings().unwrap_or_default();
                match install_ide_shortcut(&s) {
                    Ok(p) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk(format!(
                                "已创建桌面「Antigravity 启动器」快捷方式: {}",
                                p.display()
                            )))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::RemoveIdeShortcut => {
                match remove_ide_shortcut() {
                    Ok(true) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk("已移除桌面「Antigravity 启动器」快捷方式".into()))
                            .await;
                    }
                    Ok(false) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk("桌面「Antigravity 启动器」快捷方式不存在".into()))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::SetAutostart(enabled) => {
                match set_autostart(enabled) {
                    Ok(st) => {
                        let msg = if st.enabled {
                            format!(
                                "已开启开机自启（登录时静默驻留托盘并守护 18921 路由）: {}",
                                st.command.unwrap_or(st.expected_command)
                            )
                        } else {
                            "已关闭 Windows 开机自启".to_string()
                        };
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::StartOAuth {
                proxy_id,
                client_key,
            } => {
                *oauth_profile_dir.lock().await = None;
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                let cancel_slot = oauth_cancel.clone();
                let profile_slot = oauth_profile_dir.clone();
                tokio::spawn(async move {
                    let res = run_oauth_task(
                        &st,
                        &br,
                        &proxy_id,
                        client_key.as_deref(),
                        &tx,
                        &cancel_slot,
                        &profile_slot,
                    )
                    .await;
                    match res {
                        Ok(email) => {
                            let _ = tx.send(BackendEvent::OAuthFinished(Ok(email))).await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::OAuthFinished(Err(e.to_string())))
                                .await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::OpenOAuthInBrowser {
                proxy_id,
                local_port,
                auth_url,
            } => {
                let st = store.clone();
                let br = bridge.clone();
                let tx = evt_tx.clone();
                let profile_slot = oauth_profile_dir.clone();
                tokio::spawn(async move {
                    let res: Result<String> = async {
                        let settings = st.load_settings()?;
                        let proxy = st
                            .get_proxy(&proxy_id)?
                            .ok_or_else(|| anyhow!("所选出口代理不存在"))?;
                        let port = if local_port > 0
                            && crate::bridge::check_local_port_open("127.0.0.1", local_port, 150)
                                .await
                                .is_some()
                        {
                            local_port
                        } else {
                            ensure_or_reuse_proxy_port(&br, &proxy).await?
                        };
                        preflight_proxy_port_for_browser(
                            &st,
                            &proxy,
                            port,
                            "拉起 OAuth 隔离浏览器",
                        )
                        .await?;
                        let existing_dir = profile_slot.lock().await.clone();
                        let dir = match existing_dir {
                            Some(d) if d.is_dir() => d,
                            _ => {
                                let created = create_oauth_profile(&settings, st.data_dir(), &proxy)?;
                                *profile_slot.lock().await = Some(created.clone());
                                created
                            }
                        };
                        let outcome = launch_camoufox_profile(
                            &settings,
                            st.data_dir(),
                            &dir,
                            proxy.country_code.as_deref(),
                            port,
                            Some(&auth_url),
                        )?;
                        let action = if outcome.reused_running {
                            "已在运行中的隔离窗口打开授权页"
                        } else {
                            "已拉起同出口 Camoufox 隔离浏览器"
                        };
                        Ok(format!(
                            "{action} · 经 127.0.0.1:{} ({})，授权完成后将自动绑定该窗口",
                            outcome.local_port, proxy.name
                        ))
                    }
                    .await;
                    match res {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::OAuthProgress(msg.clone())).await;
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                });
            }
            BackendCmd::ImportRefreshTokenViaProxy {
                proxy_id,
                raw_input,
            } => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let res = import_refresh_token_via_proxy_inner(
                        &st,
                        &br,
                        &proxy_id,
                        &raw_input,
                        Some(&tx),
                    )
                    .await;
                    match res {
                        Ok(summary) => {
                            let _ = tx.send(BackendEvent::OAuthFinished(Ok(summary))).await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::OAuthFinished(Err(e.to_string())))
                                .await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::CancelOAuth => {
                if let Some(cancel) = oauth_cancel.lock().await.take() {
                    let _ = cancel.send(true);
                }
                *oauth_profile_dir.lock().await = None;
            }
            BackendCmd::InstallCamoufox { proxy_addr } => {
                if camoufox_installing.swap(true, Ordering::SeqCst) {
                    let _ = evt_tx
                        .send(BackendEvent::ToastOk("Camoufox 内核正在下载安装中，请稍候…".into()))
                        .await;
                    continue;
                }
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                let flag = camoufox_installing.clone();
                tokio::spawn(async move {
                    let settings = st.load_settings().unwrap_or_default();
                    let data_dir = st.data_dir().to_path_buf();
                    // 自动选路：优先显式传入的代理（如向导当前选中的跳板）-> 已保存的本机前置 hop -> 首个在线桥接端口 -> 直连
                    let explicit_proxy = proxy_addr
                        .as_deref()
                        .map(crate::bridge::normalize_local_hop_input)
                        .filter(|s| !s.is_empty());
                    let proxy_override = if explicit_proxy.is_some() {
                        explicit_proxy
                    } else if !settings.default_local_hop.trim().is_empty() {
                        Some(settings.default_local_hop.trim().to_string())
                    } else {
                        let snaps = br.status_snapshots().await;
                        snaps
                            .into_iter()
                            .find(|b| b.listening)
                            .map(|b| format!("http://127.0.0.1:{}", b.local_port))
                    };
                    let tx_prog = tx.clone();
                    let res = install_camoufox_from_github(
                        &data_dir,
                        proxy_override.as_deref(),
                        move |prog| {
                            let _ = tx_prog.try_send(BackendEvent::CamoufoxInstallProgress(prog));
                        },
                    )
                    .await;
                    flag.store(false, Ordering::SeqCst);
                    match res {
                        Ok((exe, ver)) => {
                            let _ = tx
                                .send(BackendEvent::ToastOk(format!(
                                    "Camoufox 内核安装完成 ({}) · {}",
                                    ver.as_deref().unwrap_or("最新版"),
                                    exe.display()
                                )))
                                .await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(BackendEvent::CamoufoxInstallProgress(
                                    CamoufoxInstallProgress::default(),
                                ))
                                .await;
                            let _ = tx
                                .send(BackendEvent::ToastErr(format!("安装 Camoufox 失败: {e}")))
                                .await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::SyncBrowserProfiles => {
                let settings = store.load_settings().unwrap_or_default();
                let reg_path = PathBuf::from(&settings.browser_registry_path);
                match sync_browser_profiles_from_registry(&store, &reg_path) {
                    Ok(rep) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk(format!(
                                "存量浏览器 Profile 认领完成：新绑定 {} 个，已绑定 {} 个（台账含 {} 个 Camoufox）",
                                rep.matched_updated, rep.already_bound, rep.total_camoufox_in_registry
                            )))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::BindAccountBrowserProfile {
                account_id,
                profile_dir,
            } => {
                let cleaned = profile_dir
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let valid_res = if let Some(ref dir) = cleaned {
                    let p = PathBuf::from(dir);
                    if !p.is_dir() {
                        Err(anyhow!("指定 Profile 目录不存在: {}", p.display()))
                    } else {
                        let abs = std::fs::canonicalize(&p).unwrap_or(p);
                        let norm = abs
                            .to_string_lossy()
                            .trim_start_matches(r"\\?\")
                            .to_string();
                        store.bind_account_browser_profile(&account_id, Some(&norm))
                    }
                } else {
                    store.bind_account_browser_profile(&account_id, None)
                };
                match valid_res {
                    Ok(()) => {
                        let msg = if cleaned.is_none() {
                            "已解绑该账号的隔离浏览器 Profile".to_string()
                        } else {
                            "已绑定隔离浏览器 Profile 目录".to_string()
                        };
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::UpdateAccountNotes { account_id, notes } => {
                match store.update_account_notes(&account_id, &notes) {
                    Ok(()) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk("已保存账号备注".into()))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::UpdateProxyNotes { proxy_id, notes } => {
                match store.update_proxy_notes(&proxy_id, &notes) {
                    Ok(()) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk("已保存代理备注".into()))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::UpdateAccountCliAlias { account_id, alias } => {
                match store.update_account_cli_alias(&account_id, &alias) {
                    Ok(saved) => {
                        let s = store.load_settings().unwrap_or_default();
                        if let Ok(accs) = store.list_accounts() {
                            sync_cli_shims_if_installed(store.data_dir(), &accs, s.cli_override_agy);
                        }
                        let msg = if saved.is_empty() {
                            "已清除终端短别名".to_string()
                        } else if s.cli_override_agy {
                            format!("已保存别名：终端可用 agyr-{saved} / agy-{saved}")
                        } else {
                            format!("已保存别名：终端可用 agyr-{saved}")
                        };
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::InstallCliShims => {
                let s = store.load_settings().unwrap_or_default();
                let accs = store.list_accounts().unwrap_or_default();
                match install_cli_shims(store.data_dir(), &accs, s.cli_override_agy) {
                    Ok(st) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk(format!(
                                "已安装终端启动器（{} 个命令），新开终端即可直接输入 agyr",
                                st.generated_commands.len()
                            )))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::UninstallCliShims => {
                match uninstall_cli_shims(store.data_dir()) {
                    Ok(_) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk("已卸载 agyr 终端启动器并清理 PATH".into()))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::InstallCliStatusline => {
                match crate::core::cli_statusline::install_statusline_config(false) {
                    Ok(_) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk(
                                "已启用 agy CLI 原生 2 行遥测状态栏，重启 agy / agyr 立即生效"
                                    .into(),
                            ))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::UninstallCliStatusline => {
                match crate::core::cli_statusline::uninstall_statusline_config() {
                    Ok(_) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk(
                                "已移除 agy CLI 自定义遥测状态栏，恢复默认内置状态栏".into(),
                            ))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::SkipOnboarding => {
                let mut s = store.load_settings().unwrap_or_default();
                if !s.onboarding_completed {
                    s.onboarding_completed = true;
                    let _ = store.save_settings(&s);
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::CompleteOnboarding(opts) => {
                let mut s = store.load_settings().unwrap_or_default();
                s.default_local_hop =
                    crate::bridge::normalize_local_hop_input(&opts.default_local_hop);
                s.onboarding_completed = true;
                let _ = store.save_settings(&s);
                bridge
                    .set_ide_split_policy(IdeSplitPolicy::from_settings(&s))
                    .await;

                let mut done_items: Vec<&'static str> = Vec::new();
                let mut errs: Vec<String> = Vec::new();

                if opts.install_shortcut {
                    match install_ide_shortcut(&s) {
                        Ok(_) => done_items.push("Antigravity 启动器"),
                        Err(e) => errs.push(format!("快捷方式: {e}")),
                    }
                }
                if opts.enable_autostart {
                    match set_autostart(true) {
                        Ok(_) => done_items.push("开机自启"),
                        Err(e) => errs.push(format!("开机自启: {e}")),
                    }
                }
                if opts.install_cli_shims {
                    let accs = store.list_accounts().unwrap_or_default();
                    match install_cli_shims(store.data_dir(), &accs, s.cli_override_agy) {
                        Ok(_) => done_items.push("agyr命令"),
                        Err(e) => errs.push(format!("agyr命令: {e}")),
                    }
                }
                if opts.enable_cli_statusline {
                    match crate::core::cli_statusline::install_statusline_config(false) {
                        Ok(_) => done_items.push("CLI状态栏"),
                        Err(e) => errs.push(format!("CLI状态栏: {e}")),
                    }
                }
                if opts.capture_keyring {
                    match capture_current_keyring_account()
                        .and_then(|item| commit_imported_accounts(&store, vec![item]))
                    {
                        Ok(_) => done_items.push("捕获当前账号"),
                        Err(e) => errs.push(format!("捕获账号: {e}")),
                    }
                }
                if opts.create_local_proxy {
                    let hop_opt = if s.default_local_hop.trim().is_empty() {
                        None
                    } else {
                        Some(s.default_local_hop.as_str())
                    };
                    match create_or_reuse_local_proxy_node(&store, &bridge, hop_opt, true).await {
                        Ok(_) => done_items.push("本机代理节点"),
                        Err(e) => errs.push(format!("本机代理: {e}")),
                    }
                }

                if errs.is_empty() {
                    let msg = if done_items.is_empty() {
                        "初始化已完成，欢迎使用 agy-route".to_string()
                    } else {
                        format!("初始化完成：已就绪 {}", done_items.join(" · "))
                    };
                    let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                } else {
                    let prefix = if done_items.is_empty() {
                        String::new()
                    } else {
                        format!("已完成 {}；", done_items.join(" · "))
                    };
                    let _ = evt_tx
                        .send(BackendEvent::ToastErr(format!(
                            "{prefix}部分项失败：{}",
                            errs.join("；")
                        )))
                        .await;
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::CleanLegacyPsProfile => {
                match clean_legacy_ps_profile_agy_wrapper() {
                    Ok(msg) => {
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::InstallMcpClient(target) => {
                match install_mcp_to_client(&target) {
                    Ok(msg) => {
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::UninstallMcpClient(target) => {
                match uninstall_mcp_from_client(&target) {
                    Ok(msg) => {
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::InstallAcpClient(target) => {
                let settings = store.load_settings().unwrap_or_default();
                match install_acp_to_client_with_store(&target, &store, &settings) {
                    Ok(items) => {
                        let msg = format!("已接入 ACP：{}", items.join("、"));
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::UninstallAcpClient(target) => {
                match uninstall_acp_from_client_with_store(&target, &store) {
                    Ok(items) => {
                        let msg = if items.is_empty() {
                            "未检测到可移除的 ACP 配置条目".to_string()
                        } else {
                            format!("已移除 ACP：{}", items.join("、"))
                        };
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::RunAcpSelfTest(account_query) => {
                let st = store.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let report = run_acp_self_test(&st, account_query.as_deref()).await;
                    let toast = if report.ok {
                        BackendEvent::ToastOk(format!(
                            "ACP 握手自检通过（{}ms · agy v{} · {} 个模型）",
                            report.latency_ms, report.agy_version, report.models_count
                        ))
                    } else {
                        BackendEvent::ToastErr(format!(
                            "ACP 自检失败: {}",
                            report.error.as_deref().unwrap_or("未知错误")
                        ))
                    };
                    let _ = tx.send(BackendEvent::AcpSelfTestDone(report)).await;
                    let _ = tx.send(toast).await;
                });
            }
            BackendCmd::OpenAccountBrowser { account_id, url } => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    match open_account_browser_inner(&st, &br, &account_id, url.as_deref()).await {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::VerifyAccountInBrowser(account_id) => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    match verify_account_in_browser_inner(&st, &br, &account_id).await {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::ImportAccountsPath(path) => {
                match parse_accounts_from_path_report(&path).and_then(|report| {
                    ensure_non_empty_import(&report)?;
                    let (added, updated) =
                        commit_imported_accounts(&store, report.accounts.clone())?;
                    Ok(format_import_summary(added, updated, &report))
                }) {
                    Ok(msg) => {
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::ImportAccountsText(raw) => {
                match parse_accounts_from_text_report(&raw, None).and_then(|report| {
                    ensure_non_empty_import(&report)?;
                    let (added, updated) =
                        commit_imported_accounts(&store, report.accounts.clone())?;
                    Ok(format_import_summary(added, updated, &report))
                }) {
                    Ok(msg) => {
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::CaptureSystemKeyring => {
                match capture_current_keyring_account()
                    .and_then(|item| commit_imported_accounts(&store, vec![item]))
                {
                    Ok((added, updated)) => {
                        let _ = sync_ide_route_to_active_account(&store, &bridge).await;
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk(format!(
                                "已捕获当前系统凭据（新增 {added}，更新 {updated}），请为其绑定出口"
                            )))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::ImportSingleToken {
                email,
                refresh_token,
                proxy_id,
            } => {
                match import_single_refresh_token(&store, &email, &refresh_token, proxy_id.as_deref())
                {
                    Ok(rec) => {
                        let _ = evt_tx
                            .send(BackendEvent::ToastOk(format!("已录入账号 {}", rec.email)))
                            .await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::RestoreBaseline => {
                match restore_baseline(&store) {
                    Ok(items) => {
                        let _ = sync_ide_route_to_active_account(&store, &bridge).await;
                        let msg = if items.is_empty() {
                            "未找到可恢复的基线备份".to_string()
                        } else {
                            format!("已回滚基线状态：{}", items.join("、"))
                        };
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    Err(e) => {
                        let _ = evt_tx.send(BackendEvent::ToastErr(e.to_string())).await;
                    }
                }
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::StartGeminiBridgeTunnel => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let settings = st.load_settings().unwrap_or_default();
                    let tunnel_proxy = resolve_preferred_tunnel_http_proxy(&st, &settings).await;
                    match art
                        .gemini_bridge
                        .start(st.data_dir(), &settings, tunnel_proxy.as_deref())
                        .await
                    {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::StopGeminiBridgeTunnel => {
                auto_rt.gemini_bridge.stop().await;
                let _ = evt_tx
                    .send(BackendEvent::ToastOk("已停止受管 Gemini Bridge 服务".into()))
                    .await;
                emit_state(&store, &bridge, &auto_rt, &evt_tx).await;
            }
            BackendCmd::ProbeGeminiBridgeEndpoint => {
                let st = store.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let settings = st.load_settings().unwrap_or_default();
                    let snap = art.gemini_bridge.snapshot(st.data_dir()).await;
                    let proxy_opt = resolve_preferred_tunnel_http_proxy(&st, &settings).await;
                    let report = probe_bridge_endpoint(
                        &settings,
                        snap.public_origin.as_deref(),
                        proxy_opt.as_deref(),
                    )
                    .await;
                    let ok = report.local_port_ok && report.public_ok;
                    let summary = report.summary.clone();
                    let _ = tx.send(BackendEvent::GeminiBridgeProbeDone(report)).await;
                    if ok {
                        let _ = tx
                            .send(BackendEvent::ToastOk(format!("Web 桥接检测通过：{summary}")))
                            .await;
                    } else {
                        let _ = tx
                            .send(BackendEvent::ToastErr(format!("Web 桥接检测异常：{summary}")))
                            .await;
                    }
                });
            }
            BackendCmd::RefreshGeminiBridgeStatus => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let _ = apply_agy_route_bridge_patches(st.data_dir());
                    let snap = art.gemini_bridge.snapshot(st.data_dir()).await;
                    let settings = st.load_settings().unwrap_or_default();
                    let msg = if snap.pending_pairing_waiting_continue > 0 {
                        format!(
                            "已刷新：检测到 {} 个配对码已放行，请切回隔离浏览器的「Approved on this computer」页点击「Continue to application」完成绑定",
                            snap.pending_pairing_waiting_continue
                        )
                    } else if snap.pending_pairing_waiting_approve > 0 {
                        format!(
                            "已刷新：检测到 {} 个网页待批准配对码，请复制配对码粘贴到下方点击「批准网页配对码」",
                            snap.pending_pairing_waiting_approve
                        )
                    } else if snap.service_running {
                        format!(
                            "已刷新 Web 桥接状态：隧道在线 :{} · 已配对 {} · 待审批 {}",
                            snap.active_port.unwrap_or(settings.gemini_bridge_port),
                            snap.paired_connections,
                            snap.pending_approvals
                        )
                    } else {
                        "已刷新 Web 桥接状态：当前隧道未启动".to_string()
                    };
                    emit_state(&st, &br, &art, &tx).await;
                    let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                });
            }
            BackendCmd::InstallOrRepairGeminiBridge => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let settings = st.load_settings().unwrap_or_default();
                    let need_cf = settings.gemini_bridge_tunnel_mode.requires_cloudflared();
                    let _ = tx
                        .send(BackendEvent::ToastOk(if need_cf {
                            "正在后台检查并安装/修复 Gemini Bridge 与 cloudflared 组件…".into()
                        } else {
                            "正在后台检查并安装/修复 Gemini Bridge 组件（自定义反代模式跳过 cloudflared）…".into()
                        }))
                        .await;
                    let proxy_opt = resolve_preferred_tunnel_http_proxy(&st, &settings).await;
                    match install_or_repair_components(st.data_dir(), proxy_opt.as_deref(), need_cf)
                        .await
                    {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::ApproveGeminiBridgeCode(code) => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    match approve_pairing_code(st.data_dir(), &code).await {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::AddGeminiBridgeWorkspace { path, make_default } => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let target_dir = match path.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                        Some(raw) => Some(PathBuf::from(raw)),
                        None => tokio::task::spawn_blocking(|| {
                            pick_folder_dialog("选择允许 Gemini Bridge 受控访问的本地项目文件夹")
                        })
                        .await
                        .ok()
                        .flatten(),
                    };
                    let Some(folder) = target_dir else {
                        return;
                    };
                    match add_bridge_workspace(st.data_dir(), &folder, None, make_default).await {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::RemoveGeminiBridgeWorkspace(project_id) => {
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    match remove_bridge_workspace(st.data_dir(), &project_id).await {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::OpenAccountGeminiBridgeWeb(account_id) => {
                auto_rt.relay.note_web_open(&account_id).await;
                let st = store.clone();
                let br = bridge.clone();
                let art = auto_rt.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    let _ = apply_agy_route_bridge_patches(st.data_dir());
                    match open_account_gemini_bridge_web_inner(&st, &br, &account_id).await {
                        Ok(msg) => {
                            let _ = tx.send(BackendEvent::ToastOk(msg)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::ToastErr(e.to_string())).await;
                        }
                    }
                    emit_state(&st, &br, &art, &tx).await;
                });
            }
            BackendCmd::SetBridgeRelayEnabled(on) => {
                spawn_relay_cmd(&store, &bridge, &auto_rt, &evt_tx, RelayCmd::Enable(on));
            }
            BackendCmd::SetBridgeRelayAuto(on) => {
                spawn_relay_cmd(&store, &bridge, &auto_rt, &evt_tx, RelayCmd::Auto(on));
            }
            BackendCmd::SetBridgeRelayHolder(target) => {
                spawn_relay_cmd(&store, &bridge, &auto_rt, &evt_tx, RelayCmd::Holder(target));
            }
            BackendCmd::BridgeRelayNext => {
                spawn_relay_cmd(&store, &bridge, &auto_rt, &evt_tx, RelayCmd::Next);
            }
            BackendCmd::BridgeRelayRedetect => {
                spawn_relay_cmd(&store, &bridge, &auto_rt, &evt_tx, RelayCmd::Redetect);
            }
            BackendCmd::Shutdown => {
                let _ = monitor_stop_tx.send(true);
                pt_host.stop();
                auto_rt.gemini_bridge.stop().await;
                let _ = dispose_page_overlay_surfaces().await;
                bridge.stop_all().await;
                break;
            }
        }
    }
}

async fn ensure_or_reuse_proxy_port(
    bridge: &BridgeManager,
    proxy: &ProxyNode,
) -> Result<u16> {
    let eff_port = proxy.effective_port();
    if crate::bridge::check_local_port_open("127.0.0.1", eff_port, 150)
        .await
        .is_some()
    {
        return Ok(eff_port);
    }
    bridge.ensure_node_running(proxy).await
}

fn build_local_proxy_node_name(port: u16, detected_label: Option<&str>) -> String {
    if let Some(lbl) = detected_label.map(str::trim).filter(|s| !s.is_empty()) {
        let short = lbl.split('/').next().unwrap_or(lbl).trim();
        format!("本机代理 ({short} :{port})")
    } else {
        format!("本机代理 (:{port})")
    }
}

/// 一键基于本机代理（Clash / FlClash / v2rayN / Xray 等）创建或复用托管双协议桥接节点。
/// 自动支持 SOCKS5 / HTTP 混合端口，绝不发生前置 hop 套娃自环，让无独立住宅 IP 的用户 10 秒开箱即用。
async fn create_or_reuse_local_proxy_node(
    store: &Store,
    bridge: &BridgeManager,
    explicit_addr: Option<&str>,
    bind_unbound_accounts: bool,
) -> Result<String> {
    let settings = store.load_settings().unwrap_or_default();
    let detected = crate::bridge::detect_local_proxy_candidates().await;

    let raw_addr = explicit_addr
        .map(crate::bridge::normalize_local_hop_input)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let h = crate::bridge::normalize_local_hop_input(&settings.default_local_hop);
            if h.is_empty() { None } else { Some(h) }
        })
        .or_else(|| detected.first().map(|h| h.addr.clone()))
        .ok_or_else(|| {
            anyhow!(
                "未检测到本机代理端口（Clash / FlClash / v2rayN / Xray），请先启动本机代理或在「设置 → 代理与协议」填写本机跳板端口"
            )
        })?;

    let (host, port) = if raw_addr.contains("://") {
        let parsed = crate::bridge::upstream::parse_upstream_url(&raw_addr)?;
        (parsed.host, parsed.port)
    } else {
        let sa: std::net::SocketAddr = raw_addr
            .parse()
            .map_err(|_| anyhow!("无效本机代理地址: {raw_addr}"))?;
        (sa.ip().to_string(), sa.port())
    };

    let upstream_url = format!("socks5://{host}:{port}");
    let mut proxies = store.list_proxies().unwrap_or_default();

    let target_node = if let Some(existing) = proxies.iter_mut().find(|p| {
        crate::bridge::upstream::parse_upstream_url(&p.upstream_url)
            .ok()
            .is_some_and(|u| {
                (u.host.eq_ignore_ascii_case(&host)
                    || (u.host == "localhost" && host == "127.0.0.1"))
                    && u.port == port
            })
    }) {
        existing.enabled = true;
        existing.local_hop = None;
        if existing.nature.trim().is_empty() {
            existing.nature = "本机代理".to_string();
        }
        let cloned = existing.clone();
        store.upsert_proxy(&cloned)?;
        cloned
    } else {
        let used_ports: std::collections::HashSet<u16> =
            proxies.iter().map(|p| p.local_port).collect();
        let local_port = (10900u16..=10999u16)
            .find(|p| !used_ports.contains(p))
            .ok_or_else(|| anyhow!("本地桥接端口池 10900-10999 已满"))?;
        let detected_label = detected
            .iter()
            .find(|h| h.addr.ends_with(&format!(":{port}")))
            .map(|h| h.label.as_str());
        let node = ProxyNode {
            id: uuid::Uuid::new_v4().to_string(),
            name: build_local_proxy_node_name(port, detected_label),
            local_port,
            upstream_url: upstream_url.clone(),
            local_hop: None,
            prefer_ipv6_local_dns: false,
            nature: "本机代理".to_string(),
            enabled: true,
            bridge_mode: BridgeMode::Managed,
            external_port: None,
            country_code: None,
            isp: None,
            external_relay: None,
            source: "local_proxy".to_string(),
            last_egress_ip: None,
            last_latency_ms: None,
            hk_redirected: None,
            last_checked_at: None,
            last_error: None,
            notes: format!("复用本机代理 {host}:{port}（如需防多号连坐，可随时改绑独立节点）"),
        };
        store.upsert_proxy(&node)?;
        node
    };

    if let Ok(all_proxies) = store.list_proxies() {
        let _ = bridge.sync_nodes(&all_proxies).await;
        bridge.refresh_ide_route_from_nodes(&all_proxies).await;
    }

    let mut bound_cnt = 0usize;
    if bind_unbound_accounts {
        if let Ok(accs) = store.list_accounts() {
            for mut a in accs {
                if a.bound_proxy_id.is_none() {
                    a.bound_proxy_id = Some(target_node.id.clone());
                    if store.upsert_account(&a).is_ok() {
                        bound_cnt += 1;
                    }
                }
            }
        }
        let _ = sync_ide_route_to_active_account(store, bridge).await;
    }

    let bind_note = if bound_cnt > 0 {
        format!("，已自动绑定 {bound_cnt} 个待绑账号")
    } else {
        String::new()
    };
    Ok(format!(
        "已就绪 {}（本地监听 :{} → {host}:{port}{bind_note}）",
        target_node.name, target_node.local_port
    ))
}

pub async fn refresh_single_quota_inner(
    store: &Store,
    bridge: &BridgeManager,
    account_id: &str,
) -> Result<String> {
    let settings = store.load_settings()?;
    let mut acc = store
        .get_account(account_id)?
        .ok_or_else(|| anyhow::anyhow!("账号不存在"))?;
    let proxy = resolve_bound_proxy(store, &acc)?;
    let port = ensure_or_reuse_proxy_port(bridge, &proxy).await?;

    let (fresh, refreshed) = ensure_fresh_token_via_bridge(&acc.token, port).await?;
    if refreshed {
        acc.token = fresh;
        store.upsert_account(&acc)?;
    }

    let was_banned = acc.quota.as_ref().is_some_and(|q| q.is_banned());
    let (mut snap, pid) = if was_banned {
        // 对已标 TOS 封禁账号手动点「刷额度」时顺带做一次数据面解封复检
        fetch_single_account_quota_with_options(
            &acc.token.access_token,
            acc.token.project_id.as_deref(),
            port,
            &settings.hub_user_agent(),
            true,
        )
        .await?
    } else {
        fetch_single_account_quota(
            &acc.token.access_token,
            acc.token.project_id.as_deref(),
            port,
            &settings.hub_user_agent(),
        )
        .await?
    };

    crate::core::quota::preserve_tier_if_lca_missing(&mut snap, acc.quota.as_ref());
    crate::core::quota::preserve_cached_gemini_group_if_missing(&mut snap, acc.quota.as_ref());
    // 若本次数据面探针因网络抖动/限流返回 Unknown（ban_probe_status 为 None），保留上次探针状态；
    // 且若上次已确认 TOS 封禁，对齐 Antigravity Tools 绝不允许被控制面 200 反向洗白。
    if let Some(ref old) = acc.quota {
        if snap.ban_probe_status.is_none() {
            snap.ban_probe_status = old.ban_probe_status.clone();
            snap.ban_probe_at = old.ban_probe_at;
            if old.is_banned() {
                snap.is_forbidden = true;
                snap.ide_ineligible = true;
                if snap.ineligible_reason_code.is_none() {
                    snap.ineligible_reason_code = old.ineligible_reason_code.clone();
                }
                if snap.ineligible_reason_message.is_none() {
                    snap.ineligible_reason_message = old.ineligible_reason_message.clone();
                }
                if snap.forbidden_reason.is_none() {
                    snap.forbidden_reason = old.forbidden_reason.clone();
                }
                if snap.validation_url.is_none() {
                    snap.validation_url = old.validation_url.clone();
                }
            }
        }
    }

    if let Some(p) = pid {
        acc.token.project_id = Some(p);
    }
    acc.quota = Some(snap.clone());
    store.upsert_account(&acc)?;
    store.save_quota_snapshot(&acc.id, &snap)?;

    let tier = snap.subscription_tier.as_deref().unwrap_or("UNKNOWN");
    if was_banned && !snap.has_ide_issue() && snap.ban_probe_status.as_deref() == Some("ok") {
        return Ok(format!(
            "{} 解封复检通过，已恢复可用 [{tier}]（{} 模型）",
            acc.email,
            snap.models.len()
        ));
    }
    if snap.has_ide_issue() {
        let badge = snap.short_issue_badge().unwrap_or("受限");
        let summary = snap.issue_summary().unwrap_or_else(|| badge.to_string());
        let url_hint = snap
            .validation_url
            .as_deref()
            .map(|u| {
                if snap.is_banned() {
                    format!(" | 申诉链接: {u}")
                } else {
                    format!(" | 验证链接: {u}")
                }
            })
            .unwrap_or_default();
        Ok(format!(
            "{} [{tier}] 异常 ({badge} · {summary})，经 127.0.0.1:{port} 完成查询{url_hint}",
            acc.email
        ))
    } else {
        Ok(format!(
            "{} [{tier}] 额度与数据面验封已刷新（{} 个模型 / {} 配额组，未封禁，经 127.0.0.1:{port}）",
            acc.email,
            snap.models.len(),
            snap.quota_groups.len()
        ))
    }
}

/// 后台定时错峰巡检调度器：
/// - 启动后等待 30 秒让代理桥接稳定，立即执行首轮过期补检；
/// - 之后每 60 秒扫描本地 `fetched_at` 与配额重置点，只串行刷新到期账号，每号随机错峰 8~18 秒。
/// 接力持棒命令（统一在后台任务中执行，完成后回推 Toast 与最新状态）。
enum RelayCmd {
    Enable(bool),
    Auto(bool),
    Holder(Option<String>),
    Next,
    Redetect,
}

fn spawn_relay_cmd(
    store: &Store,
    bridge: &BridgeManager,
    auto_rt: &Arc<AutoSwitchRuntime>,
    evt_tx: &Sender<BackendEvent>,
    cmd: RelayCmd,
) {
    let st = store.clone();
    let br = bridge.clone();
    let art = auto_rt.clone();
    let tx = evt_tx.clone();
    tokio::spawn(async move {
        use crate::core::bridge_relay::SwitchReason;
        use crate::core::bridge_relay_ops as ops;
        let res: Result<String> = match cmd {
            RelayCmd::Enable(on) => ops::set_enabled(&st, &art.relay, on).await,
            RelayCmd::Auto(on) => (|| -> Result<String> {
                let mut s = st.load_settings()?;
                s.gemini_bridge_relay_auto_switch = on;
                st.save_settings(&s)?;
                if on {
                    // 打开自动即视为用户确认：解除熔断暂停与安全态
                    let mut state = st.load_relay_state()?;
                    state.auto_paused_reason = None;
                    state.safe_mode_reason = None;
                    st.save_relay_state(&state)?;
                }
                Ok(if on { "已开启接力自动换棒".into() } else { "已关闭接力自动换棒（仅手动换棒）".into() })
            })(),
            RelayCmd::Holder(target) => ops::set_holder(&st, target, SwitchReason::Manual).await,
            RelayCmd::Next => ops::hand_to_next(&st).await,
            RelayCmd::Redetect => ops::redetect(&st, &art.relay).await,
        };
        let evt = match res {
            Ok(msg) => BackendEvent::ToastOk(msg),
            Err(e) => BackendEvent::ToastErr(format!("{e:#}")),
        };
        let _ = tx.send(evt).await;
        emit_state(&st, &br, &art, &tx).await;
    });
}

/// 接力持棒对账循环：总开关打开时每 10 秒对账一次（关闭时只做轻量判断，不调用 Native Host）。
fn spawn_bridge_relay_reconciler(
    store: Store,
    auto_rt: Arc<AutoSwitchRuntime>,
    evt_tx: Sender<BackendEvent>,
    mut stop_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(10));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_error: Option<String> = None;
        loop {
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                _ = tick.tick() => {
                    let out = crate::core::bridge_relay_ops::tick(&store, &auto_rt.relay).await;
                    if let Some(msg) = out.notice {
                        let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                    }
                    // 同一错误只提示一次，避免每 10 秒刷屏
                    if out.error != last_error {
                        if let Some(ref msg) = out.error {
                            let _ = evt_tx.send(BackendEvent::ToastErr(msg.clone())).await;
                        }
                        last_error = out.error;
                    }
                }
            }
        }
    });
}

fn spawn_quota_auto_refresh_loop(
    store: Store,
    bridge: BridgeManager,
    auto_rt: Arc<AutoSwitchRuntime>,
    evt_tx: Sender<BackendEvent>,
    pass_lock: Arc<Mutex<()>>,
    backoff: Arc<Mutex<HashMap<String, i64>>>,
    mut stop_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        // 启动宽限 30 秒，避免与启动同步桥接争抢
        tokio::select! {
            _ = stop_rx.changed() => {
                if *stop_rx.borrow() {
                    return;
                }
            }
            _ = tokio::time::sleep(Duration::from_secs(30)) => {}
        }

        let mut tick = tokio::time::interval(Duration::from_secs(60));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                _ = tick.tick() => {
                    run_staggered_quota_refresh_pass(
                        &store,
                        &bridge,
                        &auto_rt,
                        &evt_tx,
                        &pass_lock,
                        &backoff,
                        stop_rx.clone(),
                        false,
                    )
                    .await;
                }
            }
        }
    });
}

fn spawn_weekly_anchor_loop(
    store: Store,
    bridge: BridgeManager,
    auto_rt: Arc<AutoSwitchRuntime>,
    evt_tx: Sender<BackendEvent>,
    pass_lock: Arc<Mutex<()>>,
    backoff: Arc<Mutex<HashMap<String, i64>>>,
    mut stop_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        // 启动宽限 60 秒，避开启动初期桥接与常规配额首轮巡检
        tokio::select! {
            _ = stop_rx.changed() => {
                if *stop_rx.borrow() {
                    return;
                }
            }
            _ = tokio::time::sleep(Duration::from_secs(60)) => {}
        }

        let mut tick = tokio::time::interval(Duration::from_secs(60));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                _ = tick.tick() => {
                    run_weekly_anchor_pass(
                        &store,
                        &bridge,
                        &auto_rt,
                        &evt_tx,
                        &pass_lock,
                        &backoff,
                        stop_rx.clone(),
                        false,
                    )
                    .await;
                }
            }
        }
    });
}

fn anchor_jitter_delay_secs(account_id: &str) -> u64 {
    let now_ms = chrono::Utc::now().timestamp_millis() as u64;
    let mut h: u64 = 14695981039346656037;
    for b in account_id.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    crate::core::weekly_anchor::ANCHOR_JITTER_MIN_SECS
        + ((now_ms ^ h) % crate::core::weekly_anchor::ANCHOR_JITTER_SPAN_SECS)
}

#[allow(clippy::too_many_arguments)]
async fn run_weekly_anchor_pass(
    store: &Store,
    bridge: &BridgeManager,
    auto_rt: &Arc<AutoSwitchRuntime>,
    evt_tx: &Sender<BackendEvent>,
    pass_lock: &Arc<Mutex<()>>,
    backoff: &Arc<Mutex<HashMap<String, i64>>>,
    mut stop_rx: watch::Receiver<bool>,
    force_all: bool,
) {
    let Ok(_guard) = pass_lock.try_lock() else {
        if force_all {
            let _ = evt_tx
                .send(BackendEvent::ToastOk("周额唤醒任务正在执行中，请稍候".into()))
                .await;
        }
        return;
    };

    let settings = store.load_settings().unwrap_or_default();
    if !force_all && !settings.weekly_anchor_enabled {
        return;
    }
    let accounts = store.list_accounts().unwrap_or_default();
    let proxies = store.list_proxies().unwrap_or_default();
    let mut state = store.load_weekly_anchor_state().unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    let local_dt = chrono::Local::now();
    let backoff_snap = backoff.lock().await.clone();

    let candidates = crate::core::weekly_anchor::select_weekly_anchor_candidates(
        &accounts,
        &proxies,
        &settings,
        &state,
        now,
        local_dt,
        &backoff_snap,
        force_all,
    );
    if candidates.is_empty() {
        if force_all {
            let _ = evt_tx
                .send(BackendEvent::ToastOk(
                    "当前无需要唤醒周额的账号（仅处理健康且周额未起算/到点的绑定账号）".into(),
                ))
                .await;
        }
        return;
    }

    if force_all {
        let _ = evt_tx
            .send(BackendEvent::ToastOk(format!(
                "已开始串行检查并唤醒周额（{} 个候选账号，经各自独立代理）",
                candidates.len()
            )))
            .await;
    }

    let total = candidates.len();
    let mut ok_cnt = 0usize;
    let mut skip_cnt = 0usize;
    let mut fail_cnt = 0usize;

    for (idx, cand) in candidates.into_iter().enumerate() {
        if *stop_rx.borrow() {
            break;
        }
        if !force_all
            && !store
                .load_settings()
                .map(|s| s.weekly_anchor_enabled)
                .unwrap_or(false)
        {
            break;
        }

        let aid = cand.account_id.clone();
        let attempt_now = chrono::Utc::now().timestamp();
        let res = execute_single_weekly_anchor(
            store,
            bridge,
            &settings,
            &aid,
            cand.reason,
            cand.slot_key.clone(),
            &mut state,
            attempt_now,
        )
        .await;
        match res {
            Ok(Some((msg, is_skip))) => {
                if is_skip {
                    skip_cnt += 1;
                } else {
                    ok_cnt += 1;
                }
                backoff.lock().await.remove(&aid);
                if force_all && !is_skip {
                    let _ = evt_tx.send(BackendEvent::ToastOk(msg)).await;
                }
            }
            Ok(None) => {
                skip_cnt += 1;
            }
            Err(e) => {
                fail_cnt += 1;
                let until =
                    chrono::Utc::now().timestamp() + crate::core::weekly_anchor::WEEKLY_ANCHOR_FAILURE_BACKOFF_SECS;
                backoff.lock().await.insert(aid.clone(), until);
                let _ = evt_tx
                    .send(BackendEvent::ToastErr(format!("周额唤醒异常: {e}")))
                    .await;
            }
        }
        emit_state(store, bridge, auto_rt, evt_tx).await;

        if idx + 1 < total {
            let delay = anchor_jitter_delay_secs(&aid);
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                _ = tokio::time::sleep(Duration::from_secs(delay)) => {}
            }
        }
    }

    if force_all {
        let _ = evt_tx
            .send(BackendEvent::ToastOk(format!(
                "周额唤醒完成：已触发 {ok_cnt} / 跳过 {skip_cnt} / 异常 {fail_cnt}"
            )))
            .await;
    }
}

#[allow(clippy::too_many_arguments)]
async fn execute_single_weekly_anchor(
    store: &Store,
    bridge: &BridgeManager,
    settings: &AppSettings,
    account_id: &str,
    reason: &'static str,
    slot_key: Option<String>,
    state: &mut crate::core::weekly_anchor::WeeklyAnchorState,
    now: i64,
) -> Result<Option<(String, bool)>> {
    let mut acc = match store.get_account(account_id)? {
        Some(a) if !a.disabled => a,
        _ => return Ok(None),
    };
    let proxy = resolve_bound_proxy(store, &acc)?;
    if !proxy.enabled || proxy.hk_redirected == Some(true) {
        return Ok(None);
    }
    let port = ensure_or_reuse_proxy_port(bridge, &proxy).await?;

    // Fail-Closed Google API TLS 预检，出口异常直接止损不发请求
    if let Err(e) = crate::bridge::probe::preflight_google_api_via_port(
        port,
        crate::bridge::probe::DEFAULT_PREFLIGHT_TIMEOUT_SECS,
    )
    .await
    {
        let err_msg = format!("Google API 预检失败: {e}");
        let _ = store.update_proxy_preflight_status(&proxy.id, None, Some(&err_msg), now);
        anyhow::bail!("代理 {} 预检失败: {e}", proxy.name);
    }

    let (fresh, refreshed) = ensure_fresh_token_via_bridge(&acc.token, port).await?;
    if refreshed {
        acc.token = fresh;
        store.upsert_account(&acc)?;
    }

    // 1. 先只读拉取一次最新控制面额度，防止对已经开始消耗的周额桶误发推理请求
    let (mut pre_snap, pid) = fetch_single_account_quota_light(
        &acc.token.access_token,
        acc.token.project_id.as_deref(),
        port,
        &settings.hub_user_agent(),
    )
    .await?;
    crate::core::quota::preserve_tier_if_lca_missing(&mut pre_snap, acc.quota.as_ref());
    crate::core::quota::preserve_cached_gemini_group_if_missing(&mut pre_snap, acc.quota.as_ref());
    if let Some(p) = pid {
        acc.token.project_id = Some(p);
    }
    acc.quota = Some(pre_snap.clone());
    store.upsert_account(&acc)?;
    store.save_quota_snapshot(&acc.id, &pre_snap)?;

    if pre_snap.has_ide_issue() {
        return Ok(Some(("账号存在异常/受限，已跳过周额唤醒".into(), true)));
    }

    let (need_g, need_3p) = crate::core::weekly_anchor::inspect_weekly_buckets_need_anchor(
        &pre_snap,
        now,
        settings.weekly_anchor_include_3p,
    );
    let send_gemini = need_g || reason == "schedule";
    let send_3p = need_3p || (reason == "schedule" && settings.weekly_anchor_include_3p);
    if reason != "schedule" && !send_gemini && !send_3p {
        return Ok(Some(("最新周额已在计时中，已跳过".into(), true)));
    }
    let models = crate::core::weekly_anchor::pick_anchor_models(
        Some(&pre_snap),
        send_gemini,
        send_3p,
    );
    if models.is_empty() {
        return Ok(Some(("无匹配可用轻量模型，已跳过".into(), true)));
    }

    // 2. 先校验本机真实 `agy` CLI 可用（拒绝静默回退到 reqwest/rustls 伪造 HTTP 指纹请求）
    let agy_exe = crate::core::process::find_agy_executable(settings);
    if !agy_exe.is_file() {
        anyhow::bail!(
            "未检测到本机 agy CLI（{}），已中止周额唤醒（拒绝降级直发伪造 HTTP 请求）",
            agy_exe.display()
        );
    }

    // 3. 先落盘账号与出口代理尝试记录（防崩溃/重启重复触发，并强制同代理 60m 冷却）
    let entry = state.accounts.entry(acc.id.clone()).or_default();
    entry.last_attempt_at = now;
    if let Some(ref sk) = slot_key {
        entry.last_slot_key = Some(sk.clone());
    }
    entry.last_result = format!("正在经 agy CLI 唤醒 ({})", models.join(", "));
    state.proxy_last_attempt_at.insert(proxy.id.clone(), now);
    let _ = store.save_weekly_anchor_state(state);

    // 4. 通过真实官方 `agy` CLI（完整 TLS/HTTP2/系统提示/工具定义指纹 + 随机短提问 + 隔离空目录 + 专属 :109XX 代理）发送唤醒
    let slot_tag = slot_key
        .clone()
        .unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());
    let mut triggered_models = Vec::new();
    let mut issue_hit: Option<String> = None;
    for model in &models {
        let prompt = crate::core::weekly_anchor::pick_natural_anchor_prompt(&acc.id, &format!("{slot_tag}:{model}"));
        match run_real_agy_anchor_once(store, settings, &agy_exe, &acc, port, model, prompt).await {
            Ok(()) => {
                triggered_models.push(model.clone());
            }
            Err(err_note) => {
                issue_hit = Some(err_note);
                break;
            }
        }
    }

    if let Some(err_note) = issue_hit {
        let entry = state.accounts.entry(acc.id.clone()).or_default();
        entry.last_result = format!("中止: {err_note}");
        let _ = store.save_weekly_anchor_state(state);
        let _ = store.record_switch_event(
            &acc.id,
            &acc.email,
            "weekly-anchor",
            Some(&proxy.id),
            Some(port),
            false,
            &format!("周额唤醒中止（{reason}）：{err_note}"),
        );
        anyhow::bail!("{err_note}");
    }

    // 4. 短暂等待后回刷只读额度快照，核验新的周额 reset_time 是否已起算
    tokio::time::sleep(Duration::from_secs(2)).await;
    let mut reset_summary = None;
    if let Ok((mut post_snap, pid2)) = fetch_single_account_quota_light(
        &acc.token.access_token,
        acc.token.project_id.as_deref(),
        port,
        &settings.hub_user_agent(),
    )
    .await
    {
        crate::core::quota::preserve_tier_if_lca_missing(&mut post_snap, acc.quota.as_ref());
        crate::core::quota::preserve_cached_gemini_group_if_missing(
            &mut post_snap,
            acc.quota.as_ref(),
        );
        if let Some(p) = pid2 {
            acc.token.project_id = Some(p);
        }
        reset_summary = crate::core::weekly_anchor::extract_weekly_reset_summary(&post_snap);
        acc.quota = Some(post_snap.clone());
        let _ = store.upsert_account(&acc);
        let _ = store.save_quota_snapshot(&acc.id, &post_snap);
    }

    let detail = match reset_summary {
        Some(ref rs) => format!("已唤醒 [{}] · {rs}", triggered_models.join(", ")),
        None => format!("已唤醒 [{}]（待服务端同步 resetTime）", triggered_models.join(", ")),
    };
    let entry = state.accounts.entry(acc.id.clone()).or_default();
    entry.last_success_at = Some(now);
    entry.last_result = detail.clone();
    entry.last_reset_after = reset_summary;
    let _ = store.save_weekly_anchor_state(state);

    let _ = store.record_switch_event(
        &acc.id,
        &acc.email,
        "weekly-anchor",
        Some(&proxy.id),
        Some(port),
        true,
        &format!("固定刷新周额（{reason}）：{detail}"),
    );
    Ok(Some((format!("已唤醒 {} 周额：{detail}", acc.email), false)))
}

/// 通过真实官方 `agy` CLI 发送一次低消耗自然提问，彻底规避 `reqwest/rustls` TLS 指纹与固定 `"hi"` 合成载荷。
/// 全程复用 `CrossProcessKeyringLock` + `KeyringLeaseGuard`（兼容 `antigravity-unified` 双槽位）+ 握手确认后秒还原 + 隔离空目录。
async fn run_real_agy_anchor_once(
    store: &Store,
    settings: &AppSettings,
    agy_exe: &std::path::Path,
    account: &AccountRecord,
    local_port: u16,
    model: &str,
    prompt: &str,
) -> std::result::Result<(), String> {
    let run_id = &uuid::Uuid::new_v4().simple().to_string()[..10];
    let empty_dir = std::env::temp_dir().join(format!("agy-anchor-empty-{run_id}"));
    let log_file = std::env::temp_dir().join(format!("agy-anchor-{run_id}.log"));
    let _ = std::fs::create_dir_all(&empty_dir);
    let _ = std::fs::remove_file(&log_file);

    struct TempCleanup(PathBuf, PathBuf);
    impl Drop for TempCleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    let _cleanup = TempCleanup(log_file.clone(), empty_dir.clone());

    let proxy_url = format!("http://127.0.0.1:{local_port}");
    let mut cmd = tokio::process::Command::new(agy_exe);
    cmd.current_dir(&empty_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env("HTTP_PROXY", &proxy_url)
        .env("HTTPS_PROXY", &proxy_url)
        .env("ALL_PROXY", &proxy_url)
        .env("http_proxy", &proxy_url)
        .env("https_proxy", &proxy_url)
        .env("all_proxy", &proxy_url)
        .env("NO_PROXY", "127.0.0.1,localhost,::1")
        .env("no_proxy", "127.0.0.1,localhost,::1")
        .arg("--no-server")
        .arg("--disable-slash-commands")
        .arg("--mode")
        .arg("plan")
        .arg("--output-format")
        .arg("text")
        .arg("--print-timeout")
        .arg("60s")
        .arg("--log-file")
        .arg(&log_file)
        .arg("--model")
        .arg(model)
        .arg("--print")
        .arg(prompt);

    if settings.ide_force_http1 {
        cmd.env("GODEBUG", "http2client=0");
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        cmd.process_group(0);
    }

    // 跨进程串行原子借用 Keyring，握手日志确认目标邮箱后立刻还原
    let (spawned, tree_guard) = {
        let cross_lock = tokio::task::spawn_blocking(|| {
            crate::core::keyring_win::CrossProcessKeyringLock::acquire(25_000)
        })
        .await
        .map_err(|e| format!("等待 Keyring 锁异常: {e}"))?
        .map_err(|e| format!("获取 Keyring 锁失败: {e}"))?;
        crate::core::keyring_win::recover_stale_keyring_lease_if_any(
            store.data_dir(),
            cross_lock.was_abandoned(),
        );

        let (cur_em, cur_inst) =
            crate::core::switcher::detect_active_system_state_with_store(Some(store), settings);
        let mut lease = crate::core::mcp_runner::KeyringLeaseGuard::acquire_if_needed(
            account,
            cur_em.as_deref(),
            cur_inst.as_deref(),
            Some(store.data_dir()),
        )
        .map_err(|e| format!("暂借 Keyring 失败: {e}"))?;

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 agy CLI 失败: {e}"))?;
        let guard = crate::core::process::ProcessTreeGuard::attach(&child);

        let auth_res = crate::core::mcp_runner::wait_for_target_auth_handshake(
            &mut child,
            &log_file,
            &account.email,
            Duration::from_millis(crate::core::mcp_runner::AUTH_HANDSHAKE_TIMEOUT_MS),
        )
        .await;
        lease.restore();
        drop(cross_lock);

        if let Err(e) = auth_res {
            if let Some(ref g) = guard {
                g.terminate();
            }
            let _ = child.kill().await;
            return Err(format!("agy 认证握手失败: {e}"));
        }
        (child, guard)
    };

    let wait_res = tokio::time::timeout(Duration::from_secs(75), spawned.wait_with_output()).await;
    let output = match wait_res {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => {
            if let Some(ref g) = tree_guard {
                g.terminate();
            }
            return Err(format!("等待 agy CLI 结束失败: {e}"));
        }
        Err(_) => {
            if let Some(ref g) = tree_guard {
                g.terminate();
            }
            return Err("agy CLI 周额唤醒超时（75s）".to_string());
        }
    };
    if let Some(ref g) = tree_guard {
        g.terminate();
    }

    if output.status.success() {
        return Ok(());
    }

    let stderr_tail = String::from_utf8_lossy(&output.stderr);
    let combined_lower = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        stderr_tail
    )
    .to_ascii_lowercase();
    if combined_lower.contains("tos_violation")
        || combined_lower.contains("terms_of_service_violation")
    {
        return Err("TOS_VIOLATION (agy 返回封禁)".to_string());
    }
    if combined_lower.contains("validation_required")
        || combined_lower.contains("verify your account")
    {
        return Err("VALIDATION_REQUIRED (agy 返回需验证)".to_string());
    }
    let first_err = stderr_tail
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("非零退出")
        .trim()
        .chars()
        .take(160)
        .collect::<String>();
    Err(format!("agy 退出异常 ({:?}): {first_err}", output.status.code()))
}

fn jitter_delay_secs(account_id: &str) -> u64 {
    let now_ms = chrono::Utc::now().timestamp_millis() as u64;
    let mut h: u64 = 14695981039346656037;
    for b in account_id.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    8 + ((now_ms ^ h) % 11)
}

#[allow(clippy::too_many_arguments)]
async fn run_staggered_quota_refresh_pass(
    store: &Store,
    bridge: &BridgeManager,
    auto_rt: &Arc<AutoSwitchRuntime>,
    evt_tx: &Sender<BackendEvent>,
    pass_lock: &Arc<Mutex<()>>,
    backoff: &Arc<Mutex<HashMap<String, i64>>>,
    mut stop_rx: watch::Receiver<bool>,
    force_all: bool,
) {
    let Ok(_guard) = pass_lock.try_lock() else {
        if force_all {
            let _ = evt_tx
                .send(BackendEvent::ToastOk("后台巡检正在进行中，请稍候".into()))
                .await;
        }
        return;
    };

    let settings = store.load_settings().unwrap_or_default();
    if !force_all && !settings.quota_auto_refresh_enabled {
        return;
    }
    let accounts = store.list_accounts().unwrap_or_default();
    let proxies = store.list_proxies().unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    let backoff_snap = backoff.lock().await.clone();

    let due_ids = select_due_accounts_for_refresh(
        &accounts,
        &proxies,
        &settings,
        now,
        &backoff_snap,
        force_all,
    );
    if due_ids.is_empty() {
        if force_all {
            let _ = evt_tx
                .send(BackendEvent::ToastOk(
                    "无可巡检账号（已跳过禁用、封禁及异常出口）".into(),
                ))
                .await;
        }
        return;
    }

    if force_all {
        let _ = evt_tx
            .send(BackendEvent::ToastOk(format!(
                "已启动错峰巡检（{} 个账号，串行低频检测）",
                due_ids.len()
            )))
            .await;
    }

    let total = due_ids.len();
    let mut ok_cnt = 0usize;
    let mut fail_cnt = 0usize;
    let mut change_cnt = 0usize;

    for (idx, aid) in due_ids.into_iter().enumerate() {
        if *stop_rx.borrow() {
            break;
        }
        if !force_all {
            let cur_enabled = store
                .load_settings()
                .map(|s| s.quota_auto_refresh_enabled)
                .unwrap_or(true);
            if !cur_enabled {
                break;
            }
        }

        match refresh_single_quota_light_with_diff(store, bridge, &aid).await {
            Ok((email, proxy_id, port, alert_opt)) => {
                ok_cnt += 1;
                backoff.lock().await.remove(&aid);
                if let Some(alert) = alert_opt {
                    change_cnt += 1;
                    let _ = store.record_switch_event(
                        &aid,
                        &email,
                        "auto-check",
                        Some(&proxy_id),
                        Some(port),
                        !alert.severe,
                        &alert.summary,
                    );
                    let evt = if alert.severe {
                        BackendEvent::ToastErr(format!("状态巡检：{}", alert.summary))
                    } else {
                        BackendEvent::ToastOk(format!("状态巡检：{}", alert.summary))
                    };
                    let _ = evt_tx.send(evt).await;
                }
                emit_state(store, bridge, auto_rt, evt_tx).await;
            }
            Err(_) => {
                fail_cnt += 1;
                // 单号失败静默退避 30 分钟，避免网络波动时反复重打
                let until = chrono::Utc::now().timestamp() + 1800;
                backoff.lock().await.insert(aid.clone(), until);
            }
        }

        if idx + 1 < total {
            let delay = if force_all {
                jitter_delay_secs(&aid).min(10).max(4)
            } else {
                jitter_delay_secs(&aid)
            };
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                _ = tokio::time::sleep(Duration::from_secs(delay)) => {}
            }
        }
    }

    if force_all {
        let summary = if change_cnt > 0 {
            format!("巡检完成：成功 {ok_cnt} / 失败 {fail_cnt}（发现 {change_cnt} 项状态变更）")
        } else {
            format!("巡检完成：成功 {ok_cnt} / 失败 {fail_cnt}，状态无异常变更")
        };
        let _ = evt_tx.send(BackendEvent::ToastOk(summary)).await;
    }
}

async fn refresh_single_quota_light_with_diff(
    store: &Store,
    bridge: &BridgeManager,
    account_id: &str,
) -> Result<(String, String, u16, Option<StatusChangeAlert>)> {
    let settings = store.load_settings()?;
    let mut acc = store
        .get_account(account_id)?
        .ok_or_else(|| anyhow!("账号不存在"))?;
    let proxy = resolve_bound_proxy(store, &acc)?;
    let port = ensure_or_reuse_proxy_port(bridge, &proxy).await?;

    let (fresh, refreshed) = ensure_fresh_token_via_bridge(&acc.token, port).await?;
    if refreshed {
        acc.token = fresh;
        store.upsert_account(&acc)?;
    }

    let old_quota = acc.quota.clone();
    let (mut snap, pid) = fetch_single_account_quota_light(
        &acc.token.access_token,
        acc.token.project_id.as_deref(),
        port,
        &settings.hub_user_agent(),
    )
    .await?;

    crate::core::quota::preserve_tier_if_lca_missing(&mut snap, old_quota.as_ref());
    crate::core::quota::preserve_cached_gemini_group_if_missing(&mut snap, old_quota.as_ref());
    // 保留上次数据面探针状态与确认封禁标记（绝不被控制面 200 反向洗白）
    if let Some(ref old) = old_quota {
        if snap.ban_probe_status.is_none() {
            snap.ban_probe_status = old.ban_probe_status.clone();
            snap.ban_probe_at = old.ban_probe_at;
            if old.is_banned() {
                snap.is_forbidden = true;
                snap.ide_ineligible = true;
                if snap.ineligible_reason_code.is_none() {
                    snap.ineligible_reason_code = old.ineligible_reason_code.clone();
                }
                if snap.ineligible_reason_message.is_none() {
                    snap.ineligible_reason_message = old.ineligible_reason_message.clone();
                }
                if snap.forbidden_reason.is_none() {
                    snap.forbidden_reason = old.forbidden_reason.clone();
                }
                if snap.validation_url.is_none() {
                    snap.validation_url = old.validation_url.clone();
                }
            }
        }
    }

    if let Some(p) = pid {
        acc.token.project_id = Some(p);
    }
    let alert = detect_account_status_change(&acc.email, old_quota.as_ref(), &snap);
    acc.quota = Some(snap.clone());
    store.upsert_account(&acc)?;
    store.save_quota_snapshot(&acc.id, &snap)?;

    Ok((acc.email, proxy.id, port, alert))
}

pub async fn probe_single_ban_inner(
    store: &Store,
    bridge: &BridgeManager,
    account_id: &str,
) -> Result<String> {
    let settings = store.load_settings()?;
    let mut acc = store
        .get_account(account_id)?
        .ok_or_else(|| anyhow::anyhow!("账号不存在"))?;
    let proxy = resolve_bound_proxy(store, &acc)?;
    let port = ensure_or_reuse_proxy_port(bridge, &proxy).await?;

    let (fresh, refreshed) = ensure_fresh_token_via_bridge(&acc.token, port).await?;
    if refreshed {
        acc.token = fresh;
        store.upsert_account(&acc)?;
    }

    let outcome = probe_single_account_ban(
        &acc.token.access_token,
        acc.token.project_id.as_deref(),
        port,
        &settings.hub_user_agent(),
    )
    .await?;

    let mut snap = acc.quota.clone().unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    snap.ban_probe_at = Some(now);
    let was_banned = snap.is_banned();
    let msg = match outcome {
        BanProbeResult::NotBanned => {
            snap.ban_probe_status = Some("ok".into());
            if was_banned {
                snap.is_forbidden = false;
                snap.ide_ineligible = false;
                snap.validation_required = false;
                snap.validation_url = None;
                snap.ineligible_reason_code = None;
                snap.ineligible_reason_message = None;
                snap.forbidden_reason = None;
            }
            format!("{} 推理探活通过（未封禁，经 127.0.0.1:{port}）", acc.email)
        }
        BanProbeResult::ValidationRequired(url) => {
            snap.ban_probe_status = Some("validation".into());
            if was_banned {
                snap.is_forbidden = false;
                snap.forbidden_reason = None;
                snap.ineligible_reason_code = Some("VALIDATION_REQUIRED".into());
                snap.ineligible_reason_message = None;
                snap.validation_url = None;
            }
            snap.validation_required = true;
            snap.ide_ineligible = true;
            if snap.ineligible_reason_code.is_none() {
                snap.ineligible_reason_code = Some("VALIDATION_REQUIRED".into());
            }
            if url.is_some() {
                snap.validation_url = url;
            }
            format!("{} 需要身份验证 (verify-account)", acc.email)
        }
        BanProbeResult::Banned(info) => {
            let summary = format!("{}: {}", info.code, info.message);
            snap.ban_probe_status = Some("banned".into());
            snap.is_forbidden = true;
            snap.ide_ineligible = true;
            snap.validation_required = false;
            snap.ineligible_reason_code = Some(info.code);
            snap.ineligible_reason_message = Some(info.message);
            if info.appeal_url.is_some() {
                snap.validation_url = info.appeal_url;
            }
            snap.forbidden_reason = Some(info.raw_body);
            format!("{} 推理入口返回 403 TOS 封禁 ({summary})", acc.email)
        }
        BanProbeResult::Unknown(note) => {
            snap.ban_probe_status = Some("unknown".into());
            format!("{} 探活结果未知 ({note})", acc.email)
        }
    };
    acc.quota = Some(snap.clone());
    store.upsert_account(&acc)?;
    store.save_quota_snapshot(&acc.id, &snap)?;
    Ok(msg)
}

pub async fn open_account_browser_inner(
    store: &Store,
    bridge: &BridgeManager,
    account_id: &str,
    url: Option<&str>,
) -> Result<String> {
    let settings = store.load_settings()?;
    let acc = store
        .get_account(account_id)?
        .ok_or_else(|| anyhow!("账号不存在"))?;
    let proxy = resolve_bound_proxy(store, &acc)?;
    let port = ensure_or_reuse_proxy_port(bridge, &proxy).await?;
    preflight_proxy_port_for_browser(store, &proxy, port, "拉起隔离浏览器").await?;
    let outcome = launch_account_browser(store, &settings, &acc, &proxy, port, url)?;
    let action = if outcome.reused_running {
        "已复用运行中窗口"
    } else if outcome.created_profile {
        "已自动创建并拉起独立窗口"
    } else {
        "已拉起隔离窗口"
    };
    Ok(format!(
        "{action} {} -> 127.0.0.1:{} ({})",
        acc.email, outcome.local_port, proxy.name
    ))
}

/// 优先选择可用的本地 HTTP 代理供下载组件或可选 `cloudflared` 隧道出站复用。
async fn resolve_preferred_tunnel_http_proxy(
    store: &Store,
    settings: &AppSettings,
) -> Option<String> {
    let hop = settings.default_local_hop.trim();
    if !hop.is_empty() {
        let probe = probe_hop_status(hop).await;
        if probe.online {
            return Some(if hop.contains("://") {
                hop.to_string()
            } else {
                format!("http://{hop}")
            });
        }
    }
    if let Ok(proxies) = store.list_proxies() {
        for p in proxies {
            if p.enabled && p.hk_redirected != Some(true) {
                let port = p.effective_port();
                if crate::bridge::check_local_port_open("127.0.0.1", port, 150)
                    .await
                    .is_some()
                {
                    return Some(format!("http://127.0.0.1:{port}"));
                }
            }
        }
    }
    None
}

/// 为指定账号经专属 `:109XX` 出口（含 Google TLS 连通预检）拉起预挂载 Gemini Bridge 扩展的隔离 Camoufox 直达 `gemini.google.com/app`。
pub async fn open_account_gemini_bridge_web_inner(
    store: &Store,
    bridge: &BridgeManager,
    account_id: &str,
) -> Result<String> {
    let settings = store.load_settings()?;
    let addon_dir = detect_firefox_addon_dir(store.data_dir()).ok_or_else(|| {
        anyhow!("未检测到 Gemini Bridge Firefox 隔离扩展（dist/firefox），请先在「Web 桥接」页点击一键安装/修复")
    })?;
    let acc = store
        .get_account(account_id)?
        .ok_or_else(|| anyhow!("账号不存在"))?;
    let proxy = resolve_bound_proxy(store, &acc)?;
    let port = ensure_or_reuse_proxy_port(bridge, &proxy).await?;

    // Fail-Closed 预检该出口到 Google API 的真实 TLS 可达性，轻量回写状态且防止打开黑洞窗口
    preflight_proxy_port_for_browser(store, &proxy, port, "拉起 Gemini Web 隔离窗口").await?;

    let outcome = launch_account_browser_with_addons(
        store,
        &settings,
        &acc,
        &proxy,
        port,
        Some(GEMINI_WEB_APP_URL),
        std::slice::from_ref(&addon_dir),
    )?;
    let action = if outcome.reused_running {
        "已在运行中隔离窗口新开 Gemini 标签页"
    } else if outcome.created_profile {
        "已初始化独立指纹 Profile、挂载 Bridge 扩展并拉起隔离窗口"
    } else {
        "已挂载 Bridge 扩展并拉起同出口隔离窗口"
    };
    Ok(format!(
        "{action}：{} -> 127.0.0.1:{} ({})",
        acc.email, outcome.local_port, proxy.name
    ))
}

/// 一键过验证闭环：先经专属桥接刷新最新未过期 `validation_url`，再拉起同出口 Camoufox 打开。
pub async fn verify_account_in_browser_inner(
    store: &Store,
    bridge: &BridgeManager,
    account_id: &str,
) -> Result<String> {
    let refresh_msg = refresh_single_quota_inner(store, bridge, account_id).await?;
    let acc = store
        .get_account(account_id)?
        .ok_or_else(|| anyhow!("账号不存在"))?;
    let snap = acc.quota.as_ref();
    let fresh_url = snap
        .and_then(|q| q.validation_url.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if let Some(url) = fresh_url {
        let open_msg = open_account_browser_inner(store, bridge, account_id, Some(&url)).await?;
        Ok(format!("已刷取最新验证链接并打开浏览器：{open_msg}"))
    } else if snap.map(|q| !q.has_ide_issue()).unwrap_or(false) {
        Ok(format!("{} 刷新后已恢复健康，无需验证", acc.email))
    } else {
        Ok(format!("刷新完成但未返回验证链接：{refresh_msg}"))
    }
}

/// 纯 Refresh Token 直录：经所选代理端口自动换票、反查邮箱、绑出口并刷新首轮配额。
pub async fn import_refresh_token_via_proxy_inner(
    store: &Store,
    bridge: &BridgeManager,
    proxy_id: &str,
    raw_input: &str,
    evt_tx: Option<&Sender<BackendEvent>>,
) -> Result<String> {
    let rt = extract_refresh_token_input(raw_input)?;
    let proxy = store
        .get_proxy(proxy_id)?
        .ok_or_else(|| anyhow!("所选出口代理不存在"))?;
    if !proxy.enabled {
        anyhow::bail!("所选出口 {} 已被禁用", proxy.name);
    }
    if proxy.hk_redirected == Some(true) {
        anyhow::bail!("所选出口 {} 已送中，禁止用于凭证导入", proxy.name);
    }

    let port = ensure_or_reuse_proxy_port(bridge, &proxy).await?;
    if let Some(tx) = evt_tx {
        let _ = tx
            .send(BackendEvent::OAuthProgress(format!(
                "正在经 127.0.0.1:{port} ({}) 验证 refresh_token 并换取令牌...",
                proxy.name
            )))
            .await;
    }

    let seed = OAuthToken {
        access_token: String::new(),
        refresh_token: rt,
        expiry_timestamp: 0,
        id_token: None,
        project_id: None,
        oauth_client_key: None,
    };
    let fresh = refresh_access_token_via_bridge(&seed, port).await?;

    if let Some(tx) = evt_tx {
        let _ = tx
            .send(BackendEvent::OAuthProgress(format!(
                "令牌有效，正在经 127.0.0.1:{port} 自动识别邮箱与档位..."
            )))
            .await;
    }
    let userinfo = fetch_userinfo_via_bridge(&fresh.access_token, port).await?;
    let now = chrono::Utc::now().timestamp();

    let acc_id = if let Some(mut existing) = store.find_account_by_email(&userinfo.email)? {
        existing.token = fresh;
        existing.name = userinfo.display_name().or(existing.name);
        existing.bound_proxy_id = Some(proxy.id.clone());
        existing.disabled = false;
        existing.disabled_reason = None;
        store.upsert_account(&existing)?;
        existing.id
    } else {
        let id = uuid::Uuid::new_v4().to_string();
        let rec = AccountRecord {
            id: id.clone(),
            email: userinfo.email.clone(),
            name: userinfo.display_name(),
            token: fresh,
            bound_proxy_id: Some(proxy.id.clone()),
            browser_profile_dir: None,
            device_profile: DeviceProfile::generate(),
            quota: None,
            disabled: false,
            disabled_reason: None,
            created_at: now,
            last_used_at: None,
            notes: String::new(),
            cli_alias: String::new(),
            starred: false,
        };
        store.upsert_account(&rec)?;
        id
    };

    // 顺手拉一次额度与档位，失败也不阻断导入成功
    let tier_note = match refresh_single_quota_inner(store, bridge, &acc_id).await {
        Ok(_) => store
            .get_account(&acc_id)
            .ok()
            .flatten()
            .map(|a| format!(" [{}]", a.tier_label()))
            .unwrap_or_default(),
        Err(_) => String::new(),
    };

    Ok(format!("{}{tier_note} ({})", userinfo.email, proxy.name))
}

async fn run_oauth_task(
    store: &Store,
    bridge: &BridgeManager,
    proxy_id: &str,
    client_key: Option<&str>,
    evt_tx: &Sender<BackendEvent>,
    cancel_slot: &Arc<tokio::sync::Mutex<Option<watch::Sender<bool>>>>,
    profile_slot: &Arc<tokio::sync::Mutex<Option<PathBuf>>>,
) -> Result<String> {
    // 1. 校验所选出口未禁用、未送中，并拉起本地桥接端口（允许多号共用同一出口）
    let proxy = store
        .get_proxy(proxy_id)?
        .ok_or_else(|| anyhow::anyhow!("所选出口代理不存在"))?;
    if !proxy.enabled {
        anyhow::bail!("所选出口 {} 已被禁用", proxy.name);
    }
    if proxy.hk_redirected == Some(true) {
        anyhow::bail!("所选出口 {} 已送中，禁止用于 OAuth 授权", proxy.name);
    }

    let local_port = bridge.ensure_node_running(&proxy).await?;

    // 2. 启动双栈回调服务
    let flow = prepare_oauth_flow(client_key).await?;
    let auth_url = flow.auth_url.clone();
    let redirect_uri = flow.redirect_uri.clone();
    let resolved_client_key = flow.client_key;

    {
        let mut guard = cancel_slot.lock().await;
        if let Some(prev) = guard.take() {
            let _ = prev.send(true);
        }
        *guard = Some(flow.cancel_tx.clone());
    }

    let _ = evt_tx
        .send(BackendEvent::OAuthReady {
            proxy_id: proxy.id.clone(),
            local_port,
            auth_url,
        })
        .await;

    let code = flow.wait_for_code().await?;
    let _ = evt_tx
        .send(BackendEvent::OAuthProgress(format!(
            "已收到授权码，正在经专属端口 127.0.0.1:{local_port} 换取令牌..."
        )))
        .await;

    let token = exchange_code_via_bridge(&code, &redirect_uri, Some(resolved_client_key), local_port).await?;
    let _ = evt_tx
        .send(BackendEvent::OAuthProgress(format!(
            "令牌换取成功，正在经 127.0.0.1:{local_port} 拉取账号信息..."
        )))
        .await;

    let userinfo = fetch_userinfo_via_bridge(&token.access_token, local_port).await?;
    let now = chrono::Utc::now().timestamp();
    let oauth_profile = profile_slot
        .lock()
        .await
        .take()
        .map(|p| p.display().to_string());

    if let Some(mut existing) = store.find_account_by_email(&userinfo.email)? {
        existing.token = token;
        existing.name = userinfo.display_name().or(existing.name);
        if existing.bound_proxy_id.is_none() {
            existing.bound_proxy_id = Some(proxy.id.clone());
        }
        if existing.browser_profile_dir.is_none() {
            existing.browser_profile_dir = oauth_profile;
        }
        existing.disabled = false;
        existing.disabled_reason = None;
        store.upsert_account(&existing)?;
        Ok(existing.email)
    } else {
        let rec = AccountRecord {
            id: uuid::Uuid::new_v4().to_string(),
            email: userinfo.email.clone(),
            name: userinfo.display_name(),
            token,
            bound_proxy_id: Some(proxy.id.clone()),
            browser_profile_dir: oauth_profile,
            device_profile: DeviceProfile::generate(),
            quota: None,
            disabled: false,
            disabled_reason: None,
            created_at: now,
            last_used_at: None,
            notes: String::new(),
            cli_alias: String::new(),
            starred: false,
        };
        store.upsert_account(&rec)?;
        Ok(rec.email)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_req(first_line: &str, headers: &[(&str, &str)], body: &str) -> ParsedHttpRequest {
        ParsedHttpRequest {
            first_line: first_line.to_string(),
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), (*v).to_string()))
                .collect(),
            body: body.to_string(),
        }
    }

    #[test]
    fn control_api_rejects_csrf_rebinding_missing_token_and_non_json() {
        let tok = "abcdef0123456789abcdef0123456789";

        // 1. 缺失或错误 Token -> 401
        let r_no_tok = mk_req("POST /api/ide/launch HTTP/1.1", &[("Host", "127.0.0.1:18920")], "");
        assert_eq!(
            validate_control_request(&r_no_tok, 18920, tok, true).unwrap_err().0,
            "401 Unauthorized"
        );

        // 2. 跨站 Origin -> 403
        let r_origin = mk_req(
            "POST /api/ide/launch HTTP/1.1",
            &[
                ("Host", "127.0.0.1:18920"),
                ("Origin", "https://evil.example"),
                ("X-Agy-Token", tok),
            ],
            "",
        );
        assert_eq!(
            validate_control_request(&r_origin, 18920, tok, true).unwrap_err().0,
            "403 Forbidden"
        );

        // 3. DNS Rebinding 非 loopback Host -> 403
        let r_host = mk_req(
            "GET /api/ide/status HTTP/1.1",
            &[("Host", "rebind.evil.example:18920"), ("X-Agy-Token", tok)],
            "",
        );
        assert_eq!(
            validate_control_request(&r_host, 18920, tok, true).unwrap_err().0,
            "403 Forbidden"
        );

        // 4. text/plain POST 简单请求 -> 415
        let r_plain = mk_req(
            "POST /api/ide/launch HTTP/1.1",
            &[
                ("Host", "127.0.0.1:18920"),
                ("X-Agy-Token", tok),
                ("Content-Type", "text/plain"),
            ],
            r#"{"args":["C:\\work"]}"#,
        );
        assert_eq!(
            validate_control_request(&r_plain, 18920, tok, true).unwrap_err().0,
            "415 Unsupported Media Type"
        );

        // 5. 合法请求放行
        let r_ok = mk_req(
            "POST /api/ide/launch HTTP/1.1",
            &[
                ("Host", "127.0.0.1:18920"),
                ("X-Agy-Token", tok),
                ("Content-Type", "application/json"),
            ],
            r#"{"args":["C:\\work"]}"#,
        );
        assert!(validate_control_request(&r_ok, 18920, tok, true).is_ok());
    }

    #[tokio::test]
    async fn browser_preflight_blocks_unreachable_port_fast_and_preserves_metadata() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "agy-route-browser-preflight-{}",
            uuid::Uuid::new_v4()
        ));
        let store = Store::open_in(&tmp_dir).unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_port = listener.local_addr().unwrap().port();
        drop(listener);

        let now = chrono::Utc::now().timestamp();
        let proxy = ProxyNode {
            id: "p-browser-dead".into(),
            name: "OAuth测试坏节点".into(),
            local_port: closed_port,
            upstream_url: "socks5://127.0.0.1:1".into(),
            local_hop: None,
            prefer_ipv6_local_dns: false,
            nature: "US".into(),
            enabled: true,
            bridge_mode: BridgeMode::Managed,
            external_port: None,
            country_code: Some("US".into()),
            isp: None,
            external_relay: None,
            source: "manual".into(),
            last_egress_ip: Some("198.51.100.88".into()),
            last_latency_ms: Some(150),
            hk_redirected: Some(false),
            last_checked_at: Some(now - 300),
            last_error: None,
            notes: String::new(),
        };
        store.upsert_proxy(&proxy).unwrap();

        let start = std::time::Instant::now();
        let err = preflight_proxy_port_for_browser(&store, &proxy, closed_port, "拉起 OAuth 隔离浏览器")
            .await
            .expect_err("unreachable proxy must be blocked before launching browser");
        assert!(
            start.elapsed() < std::time::Duration::from_secs(6),
            "browser preflight must fail within 6s"
        );
        assert!(
            err.to_string().contains("拉起 OAuth 隔离浏览器"),
            "unexpected error: {err}"
        );

        let saved = store.get_proxy(&proxy.id).unwrap().unwrap();
        assert!(
            saved
                .last_error
                .as_deref()
                .is_some_and(|e| e.contains("Google API 预检失败"))
        );
        assert_eq!(saved.last_egress_ip.as_deref(), Some("198.51.100.88"));
        assert_eq!(saved.hk_redirected, Some(false));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
