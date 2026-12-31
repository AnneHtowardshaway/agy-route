use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::bridge::LocalProxyCandidate;
use crate::bridge::listener::{BridgeStatusSnapshot, IdeRouterSnapshot};
use crate::bridge::split::{
    RouteRuleTarget, add_domain_rule, is_core_protected_domain, normalize_custom_domain,
    remove_domain_rule,
};
use crate::core::autoswitch::{AutoSwitchCandidate, AutoSwitchStatus};
use crate::core::browser::{CamoufoxInstallProgress, normalize_profile_dir_key};
use crate::core::discovery::DetectedInstall;
use crate::core::acp_config::AcpConfigStatus;
use crate::core::gemini_bridge::{
    GeminiBridgeProbeReport, GeminiBridgeSnapshot, normalize_public_origin, validate_ssh_target,
};
use crate::core::mcp_config::McpConfigStatus;
use crate::core::models::{
    AccountRecord, AcpLiveSessionSnapshot, AcpSelfTestReport, AppSettings, BRIDGE_PORT_MAX,
    BRIDGE_PORT_MIN, BridgeMode, BrowserRegistrySummary, CamoufoxStatus, CliShimStatus,
    DEFAULT_GEMINI_BRIDGE_SSH_PORT, DEFAULT_GEMINI_BRIDGE_SSH_REMOTE_PORT, GeminiBridgeTunnelMode,
    HopStatus, ProxyNode, SwitchEvent, SwitchTarget, clamp_ui_zoom_pct, step_ui_zoom_pct,
};
use crate::core::privacy;
use crate::core::process::{IdeRuntimeStatus, open_url_in_browser};
use crate::core::switcher::SwitchOptions;
use crate::daemon::{BackendCmd, BackendEvent, BackendHandle, FullStateSnapshot};
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::layout::{BASE_REM_PX, ResponsiveLayout, zpx};
use crate::ui::palette::Palette;
use crate::ui::tray::{self, TrayAction};
use crate::ui::widgets::{
    brand_logo, pill_btn_base, pill_track, raised_nav_btn_responsive, round_icon_btn_base,
    status_dot,
};
use crate::ui::{
    accounts_view, acp_view, dashboard_view, events_settings_view, gemini_bridge_view,
    ide_enhance_view, mcp_view, modals, proxies_view, routing_view, theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Accounts,
    Proxies,
    Routing,
    Mcp,
    Acp,
    GeminiBridge,
    IdeEnhance,
    Cli,
    Settings,
    Events,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Appearance,
    Proxy,
    Browser,
    Sync,
    Security,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventsViewTab {
    Account,
    Proxy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyLogFilter {
    All,
    Account,
    Hop,
    Direct,
    Blocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountStatusFilter {
    All,
    Healthy,
    Unbound,
    Issue,
    Validation,
    Location,
    Banned,
    Disabled,
}

impl AccountStatusFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部状态",
            Self::Healthy => "可用健康",
            Self::Unbound => "待绑桥接",
            Self::Issue => "全部异常 / 受限",
            Self::Validation => "需验证",
            Self::Location => "地区受限（待改区）",
            Self::Banned => "TOS 封禁",
            Self::Disabled => "已停用",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Healthy => "可用健康",
            Self::Unbound => "待绑桥接",
            Self::Issue => "全部异常",
            Self::Validation => "需验证",
            Self::Location => "地区受限",
            Self::Banned => "TOS 封禁",
            Self::Disabled => "已停用",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountModelFilter {
    All,
    /// 任意高级模型（Gemini 4 旗舰或 Claude）—— 一键排除 Free 与残血 Pro
    Advanced,
    /// Gemini 4 旗舰（Argon / Carbon / Neon，排除仅 Hydrogen）
    G4Flagship,
    G4Carbon,
    G4Neon,
    G4Argon,
    Claude,
    /// 无高级模型（仅 G4 Hydrogen / Flash / Free / 未开放）
    NoAdvanced,
}

impl AccountModelFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部模型",
            Self::Advanced => "含高级模型（G4 旗舰 / Claude）",
            Self::G4Flagship => "G4 旗舰（Carbon / Neon / Argon）",
            Self::G4Carbon => "G4 Carbon",
            Self::G4Neon => "G4 Neon",
            Self::G4Argon => "G4 Argon",
            Self::Claude => "Claude（Opus / Sonnet）",
            Self::NoAdvanced => "无高级模型（仅基础 / Free）",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Advanced => "高级模型",
            Self::G4Flagship => "G4 旗舰",
            Self::G4Carbon => "G4 Carbon",
            Self::G4Neon => "G4 Neon",
            Self::G4Argon => "G4 Argon",
            Self::Claude => "Claude",
            Self::NoAdvanced => "无高级模型",
        }
    }

    pub fn matches(self, caps: crate::ui::widgets::AccountModelCaps) -> bool {
        match self {
            Self::All => true,
            Self::Advanced => caps.has_advanced(),
            Self::G4Flagship => caps.has_g4_flagship(),
            Self::G4Carbon => caps.g4_carbon,
            Self::G4Neon => caps.g4_neon,
            Self::G4Argon => caps.g4_argon,
            Self::Claude => caps.claude,
            Self::NoAdvanced => !caps.has_advanced(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountTierFilter {
    All,
    Ultra,
    Pro,
    Free,
}

impl AccountTierFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部等级",
            Self::Ultra => "Ultra",
            Self::Pro => "Pro",
            Self::Free => "Free",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Ultra => "Ultra",
            Self::Pro => "Pro",
            Self::Free => "Free",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountSortMode {
    Smart,
    Custom,
    Reset5h,
    ResetWeekly,
}

impl AccountSortMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Smart => "smart",
            Self::Custom => "custom",
            Self::Reset5h => "reset_5h",
            Self::ResetWeekly => "reset_weekly",
        }
    }

    pub fn from_str(raw: &str) -> Self {
        match crate::core::models::normalize_account_sort_mode(raw) {
            "custom" => Self::Custom,
            "reset_5h" => Self::Reset5h,
            "reset_weekly" => Self::ResetWeekly,
            _ => Self::Smart,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Smart => "智能排序",
            Self::Custom => "自定义排序",
            Self::Reset5h => "5H 刷新时间",
            Self::ResetWeekly => "周额刷新时间",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Smart => "智能",
            Self::Custom => "自定义",
            Self::Reset5h => "5H 刷新",
            Self::ResetWeekly => "周额刷新",
        }
    }

    pub fn supports_direction(self) -> bool {
        matches!(self, Self::Reset5h | Self::ResetWeekly)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountSortDir {
    Asc,
    Desc,
}

impl AccountSortDir {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
        }
    }

    pub fn from_str(raw: &str) -> Self {
        match crate::core::models::normalize_account_sort_dir(raw) {
            "desc" => Self::Desc,
            _ => Self::Asc,
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }

    pub fn reset_label(self) -> &'static str {
        match self {
            Self::Asc => "最快优先",
            Self::Desc => "最晚优先",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountFilterMenu {
    Model,
    Status,
    Tier,
    Sort,
}

/// 卡片「··· 更多」浮动操作菜单归属目标。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardMenuTarget {
    Account(String),
    Proxy(String),
}

/// 卡片内快捷备注编辑目标（复用 SQLite `accounts.notes` / `proxies.notes`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineNoteTarget {
    Account(String),
    Proxy(String),
}

pub struct InlineNoteEditorState {
    pub target: InlineNoteTarget,
    pub input: Entity<InputState>,
    pub _sub: Subscription,
    pub needs_focus: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountViewMode {
    Grid,
    Table,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountsSubTab {
    List,
    AutoRelay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyFilter {
    All,
    Healthy,
    Bound,
    Crowded,
    Free,
    Risky,
}

/// 代理节点的真实负载拆分：区分「真正在用（健康可用）」与「历史总绑定（含已封禁/停用/异常）」。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProxyBindStats {
    /// 真正有效使用中的账号数（未停用，且无封禁 / 需验证 / 地区受限等异常）
    pub active: usize,
    /// 绑定到该节点的全部账号数
    pub total: usize,
    /// 其中已停用或 TOS 永久封禁、可一键解绑清理的失效账号数
    pub cleanable_dead: usize,
}

impl ProxyBindStats {
    pub fn inactive(self) -> usize {
        self.total.saturating_sub(self.active)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Ok,
    Err,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub created_at: Instant,
    pub expires_at: Instant,
    pub hovered: bool,
    pub copied_at: Option<Instant>,
    pub scroll_handle: ScrollHandle,
}

impl Toast {
    /// 按提示类型与文本长度决定自动消失时间（报错长文本给予更充裕阅读窗口）。
    pub fn ttl_for(kind: ToastKind, text: &str) -> Duration {
        match kind {
            ToastKind::Ok => Duration::from_secs(6),
            ToastKind::Err => {
                if text.chars().count() > 48 || text.contains('\n') {
                    Duration::from_secs(18)
                } else {
                    Duration::from_secs(10)
                }
            }
        }
    }

    pub fn new(kind: ToastKind, text: String) -> Self {
        let now = Instant::now();
        let ttl = Self::ttl_for(kind, &text);
        Self {
            text,
            kind,
            created_at: now,
            expires_at: now + ttl,
            hovered: false,
            copied_at: None,
            scroll_handle: ScrollHandle::new(),
        }
    }

    /// 按当前可用最大宽度估算文案是否接近单行上限，接近/超过即启用确定展开宽度以可靠触发多行折行。
    pub fn should_use_wide_box(display_text: &str, toast_max_w: f32, is_err: bool) -> bool {
        if display_text.contains('\n') {
            return true;
        }
        // 按 12px Medium 字体保守上界估算（ASCII ~7.8px，CJK/宽字符 ~13.5px），预留图标/边距/按钮占用宽度，
        // 避免不同系统字体度量差异在 max_w 临界区造成单行溢出
        let estimated_text_px: f32 = display_text
            .chars()
            .map(|c| if c.is_ascii() { 7.8 } else { 13.5 })
            .sum();
        let chrome_px = if is_err { 160.0 } else { 88.0 };
        estimated_text_px + chrome_px >= toast_max_w
    }

    /// 鼠标悬停期间暂停自动过期，移开后按 `expires_at` 判断。
    pub fn is_expired(&self, now: Instant) -> bool {
        !self.hovered && now >= self.expires_at
    }
}

/// 轻量账号凭据导出弹窗状态（单号导出 & 批量筛选导出共用）。
pub struct ExportModalState {
    pub account_ids: Vec<String>,
    pub title: String,
    pub format: crate::core::importer::ExportCredentialFormat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddAccountMode {
    OAuth,
    RefreshToken,
}

pub struct OAuthModalState {
    pub mode: AddAccountMode,
    pub selected_proxy_id: Option<String>,
    pub proxy_search_input: Entity<InputState>,
    pub proxy_search_query: String,
    pub _proxy_search_sub: Subscription,
    pub rt_input: Entity<InputState>,
    pub auth_url: Option<String>,
    pub local_port: Option<u16>,
    pub status_text: String,
    pub in_progress: bool,
    pub error: Option<String>,
}

pub struct ImportModalState {
    pub path_input: Entity<InputState>,
    pub paste_input: Entity<InputState>,
    pub error: Option<String>,
}

pub struct AccountManageModalState {
    pub account_id: String,
    pub notes_input: Entity<InputState>,
    pub cli_alias_input: Entity<InputState>,
    pub profile_dir_input: Entity<InputState>,
    pub proxy_search_input: Entity<InputState>,
    pub proxy_search_query: String,
    pub _proxy_search_sub: Subscription,
}

/// 账号顺位双层点选编排弹窗状态（草稿态，点击「保存编排」后一次性生效）。
pub struct RelayOrderModalState {
    pub draft_order: Vec<String>,
    pub fallback_pool: bool,
    pub search_input: Entity<InputState>,
    pub search_query: String,
    pub tier_filter: String,
    pub model_filter: AccountModelFilter,
    pub model_menu_open: bool,
    pub _search_sub: Subscription,
}

pub struct ProxyModalState {
    pub editing_id: Option<String>,
    pub smart_input: Entity<InputState>,
    pub smart_hint: Option<(bool, String)>,
    pub auto_filled_name: Option<String>,
    pub scheme: crate::bridge::upstream::UpstreamScheme,
    pub host: Entity<InputState>,
    pub port: Entity<InputState>,
    pub username: Entity<InputState>,
    pub password: Entity<InputState>,
    pub name: Entity<InputState>,
    pub local_port: Entity<InputState>,
    pub external_port: Entity<InputState>,
    pub local_hop: Entity<InputState>,
    pub nature: Entity<InputState>,
    pub batch_text: Entity<InputState>,
    pub batch_mode: bool,
    pub bridge_mode: BridgeMode,
    pub prefer_ipv6_local_dns: bool,
    pub error: Option<String>,
    pub _smart_sub: Subscription,
}

pub struct SettingsFormState {
    pub default_local_hop: Entity<InputState>,
    pub browser_registry_path: Entity<InputState>,
    pub hub_version: Entity<InputState>,
    pub hub_cl: Entity<InputState>,
    pub agy_executable: Entity<InputState>,
    pub antigravity_classic_executable: Entity<InputState>,
    pub antigravity_ide_executable: Entity<InputState>,
    pub camoufox_executable: Entity<InputState>,
    pub browser_profiles_dir: Entity<InputState>,
    pub default_workspace_dir: Entity<InputState>,
    pub switch_cooldown_minutes: Entity<InputState>,
    pub ide_router_port: Entity<InputState>,
    pub auto_switch_cooldown_secs: Entity<InputState>,
}

pub struct OnboardingModalState {
    pub default_local_hop: String,
    pub hop_input_synced: bool,
    pub create_local_proxy: bool,
    pub install_shortcut: bool,
    pub enable_autostart: bool,
    pub install_cli_shims: bool,
    pub enable_cli_statusline: bool,
    pub capture_keyring: bool,
}

pub struct Workspace {
    pub backend: Option<BackendHandle>,
    pub tab: NavTab,
    pub last_main_tab: NavTab,
    pub last_network_tab: NavTab,
    pub last_client_tab: NavTab,
    pub last_protocol_tab: NavTab,
    pub settings_section: SettingsSection,
    pub events_tab: EventsViewTab,
    pub proxy_log_filter: ProxyLogFilter,
    pub account_status_filter: AccountStatusFilter,
    pub account_model_filter: AccountModelFilter,
    pub account_tier_filter: AccountTierFilter,
    pub account_starred_only: bool,
    pub account_filter_menu: Option<AccountFilterMenu>,
    pub account_view_mode: AccountViewMode,
    pub accounts_sub_tab: AccountsSubTab,
    pub proxy_filter: ProxyFilter,
    pub proxy_filter_menu_open: bool,
    pub proxy_view_mode: AccountViewMode,
    pub routing_show_builtin: bool,
    pub expanded_proxy_bindings: HashSet<String>,
    pub open_card_menu: Option<CardMenuTarget>,
    pub inline_note_editor: Option<InlineNoteEditorState>,
    pub search_input: Entity<InputState>,
    pub search_query: String,
    pub rule_domain_input: Entity<InputState>,
    pub rule_domain_draft: String,
    pub onboarding_hop_input: Entity<InputState>,
    pub gb_pairing_code_input: Entity<InputState>,
    pub gb_workspace_path_input: Entity<InputState>,
    pub gb_named_origin_input: Entity<InputState>,
    pub gb_tunnel_token_input: Entity<InputState>,
    pub gb_custom_origin_input: Entity<InputState>,
    pub gb_ssh_target_input: Entity<InputState>,
    pub gb_ssh_port_input: Entity<InputState>,
    pub gb_ssh_remote_port_input: Entity<InputState>,
    pub gb_ssh_key_input: Entity<InputState>,
    pub gb_form_initialized: bool,
    pub gb_probe_report: Option<GeminiBridgeProbeReport>,
    pub gb_probing: bool,
    pub gb_templates_expanded: bool,
    pub gb_template_tab: usize,
    pub bundle_export_pass_input: Entity<InputState>,
    pub bundle_import_pass_input: Entity<InputState>,
    pub bundle_export_with_profiles: bool,
    pub bundle_import_replace: bool,
    pub bundle_import_sync_hop: bool,
    pub bundle_busy: bool,

    pub accounts: Vec<AccountRecord>,
    pub proxies: Vec<ProxyNode>,
    pub bridges: Vec<BridgeStatusSnapshot>,
    pub ide_router: IdeRouterSnapshot,
    pub auto_switch: AutoSwitchStatus,
    pub recommended_next: Option<AutoSwitchCandidate>,
    pub ide_shortcut_installed: bool,
    pub autostart_enabled: bool,
    pub cli_shims: CliShimStatus,
    pub cli_statusline: crate::core::cli_statusline::StatuslineConfigStatus,
    pub mcp_config: McpConfigStatus,
    pub mcp_snippet_tab: usize,
    pub mcp_order_expanded: bool,
    pub acp_config: AcpConfigStatus,
    pub acp_live_sessions: Vec<AcpLiveSessionSnapshot>,
    pub acp_self_test: Option<AcpSelfTestReport>,
    pub acp_self_testing: bool,
    pub gb_refreshing: bool,
    pub acp_snippet_tab: usize,
    pub acp_order_expanded: bool,
    pub hop_status: HopStatus,
    pub browser_registry: BrowserRegistrySummary,
    pub camoufox: CamoufoxStatus,
    pub gemini_bridge: GeminiBridgeSnapshot,
    pub running_browser_profiles: HashSet<String>,
    pub existing_browser_profiles: HashSet<String>,
    pub camoufox_install: Option<CamoufoxInstallProgress>,
    pub detected_antigravity: DetectedInstall,
    pub detected_agy_cli: Option<String>,
    pub ide_runtime: IdeRuntimeStatus,
    pub detected_local_hops: Vec<LocalProxyCandidate>,
    pub events: Vec<SwitchEvent>,
    pub settings: AppSettings,
    pub weekly_anchor_state: crate::core::weekly_anchor::WeeklyAnchorState,
    pub weekly_anchor_confirm_run: bool,
    pub active_keyring_email: Option<String>,
    pub active_agy_installation_id: Option<String>,

    pub refreshing_accounts: HashSet<String>,
    pub probing_proxies: HashSet<String>,
    pub switching_account: Option<String>,

    pub account_manage_modal: Option<AccountManageModalState>,
    pub relay_order_modal: Option<RelayOrderModalState>,
    pub onboarding_modal: Option<OnboardingModalState>,
    pub onboarding_auto_prompted: bool,
    pub relay_chain_expanded: bool,
    pub oauth_modal: Option<OAuthModalState>,
    pub import_modal: Option<ImportModalState>,
    pub export_modal: Option<ExportModalState>,
    pub proxy_modal: Option<ProxyModalState>,
    pub settings_form: SettingsFormState,
    pub toast: Option<Toast>,
    pub ban_probe_confirm_account_id: Option<String>,
    pub weekly_anchor_confirm_account_id: Option<String>,
    pub ide_switch_confirm: Option<(String, Instant)>,
    pub delete_proxy_confirm: Option<(String, Instant)>,
    pub delete_account_confirm: Option<(String, Instant)>,
    pub confirm_action: Option<(String, Instant)>,
    pub settings_form_initialized: bool,
    pub layout: ResponsiveLayout,
    pub system_dark: bool,
    pub floating_hud: crate::core::floating_hud::FloatingHudStatus,
    last_observed_bounds: Option<crate::core::models::SavedWindowBounds>,
    bounds_dirty_at: Option<Instant>,
    focus_handle: FocusHandle,

    _subs: Vec<Subscription>,
}

impl Workspace {
    pub fn new(
        backend: Option<BackendHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索账号 / 节点"));
        let sub_search = cx.subscribe(&search_input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.search_query = state.read(cx).value().trim().to_lowercase();
                cx.notify();
            }
        });
        let rule_domain_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入域名检测或加入规则，如 aliyun.com、github.com、claude.ai")
        });
        let sub_rule = cx.subscribe(&rule_domain_input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.rule_domain_draft = state.read(cx).value().trim().to_string();
                cx.notify();
            }
        });
        let onboarding_hop_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("填端口号或地址，如 7890 / 127.0.0.1:10808（留空为直连）")
        });
        let gb_pairing_code_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("粘贴隔离浏览器弹出的配对码或确认页链接（点批准后需回网页点 Continue 完成绑定）")
        });
        let gb_workspace_path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入允许 Gemini 受控读写的本地目录（如 ~/Code/my-demo），或点击右上角选择文件夹")
        });
        let gb_named_origin_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("固定 HTTPS 域名，例如 https://bridge.example.com")
        });
        let gb_tunnel_token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("粘贴 Cloudflare Zero Trust Tunnel Token（仅存本机，不回显明文）")
                .masked(true)
        });
        let gb_custom_origin_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("自建公网 HTTPS 域名，例如 https://mcp.example.com")
        });
        let gb_ssh_target_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("SSH 目标，如 my-vps 或 root@1.2.3.4")
        });
        let gb_ssh_port_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("22")
                .default_value(DEFAULT_GEMINI_BRIDGE_SSH_PORT.to_string())
        });
        let gb_ssh_remote_port_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("14764")
                .default_value(DEFAULT_GEMINI_BRIDGE_SSH_REMOTE_PORT.to_string())
        });
        let gb_ssh_key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("可选私钥路径，如 ~/.ssh/id_ed25519（留空用系统默认）")
        });
        let bundle_export_pass_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("设置加密口令（至少 4 位，跨设备导入时需输入同一口令）")
                .masked(true)
        });
        let bundle_import_pass_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入同步包解密口令")
                .masked(true)
        });
        let sub_onboarding_hop =
            cx.subscribe(&onboarding_hop_input, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(ref mut om) = this.onboarding_modal {
                        om.default_local_hop = state.read(cx).value().trim().to_string();
                        cx.notify();
                    }
                }
            });
        let sub_appearance = cx.observe_window_appearance(window, |this, window, cx| {
            let next_sys_dark = theme::appearance_is_dark(window.appearance());
            if this.system_dark != next_sys_dark {
                this.system_dark = next_sys_dark;
                if theme::ThemeModePref::from_str(&this.settings.theme)
                    == theme::ThemeModePref::System
                {
                    this.apply_theme(cx);
                }
                cx.notify();
            }
        });
        let vp = window.viewport_size();
        let initial_layout = ResponsiveLayout::from_viewport_zoom(
            f32::from(vp.width),
            f32::from(vp.height),
            theme::UiDensity::Comfortable,
            100,
        );
        let initial_sys_dark = theme::appearance_is_dark(window.appearance());
        let initial_hud = if backend.is_some() {
            crate::core::floating_hud::inspect_readonly()
        } else {
            crate::core::floating_hud::FloatingHudStatus::default()
        };

        let settings = AppSettings::default();
        let settings_form = Self::build_settings_form(&settings, window, cx);

        let mut ws = Self {
            backend: backend.clone(),
            tab: NavTab::Dashboard,
            last_main_tab: NavTab::Dashboard,
            last_network_tab: NavTab::Proxies,
            last_client_tab: NavTab::IdeEnhance,
            last_protocol_tab: NavTab::Acp,
            settings_section: SettingsSection::General,
            events_tab: EventsViewTab::Account,
            proxy_log_filter: ProxyLogFilter::All,
            account_status_filter: AccountStatusFilter::All,
            account_model_filter: AccountModelFilter::All,
            account_tier_filter: AccountTierFilter::All,
            account_starred_only: false,
            account_filter_menu: None,
            account_view_mode: AccountViewMode::Grid,
            accounts_sub_tab: AccountsSubTab::List,
            proxy_filter: ProxyFilter::All,
            proxy_filter_menu_open: false,
            proxy_view_mode: AccountViewMode::Grid,
            routing_show_builtin: false,
            expanded_proxy_bindings: HashSet::new(),
            open_card_menu: None,
            inline_note_editor: None,
            search_input,
            search_query: String::new(),
            rule_domain_input,
            rule_domain_draft: String::new(),
            onboarding_hop_input,
            gb_pairing_code_input,
            gb_workspace_path_input,
            gb_named_origin_input,
            gb_tunnel_token_input,
            gb_custom_origin_input,
            gb_ssh_target_input,
            gb_ssh_port_input,
            gb_ssh_remote_port_input,
            gb_ssh_key_input,
            gb_form_initialized: false,
            gb_probe_report: None,
            gb_probing: false,
            gb_templates_expanded: false,
            gb_template_tab: 0,
            bundle_export_pass_input,
            bundle_import_pass_input,
            bundle_export_with_profiles: false,
            bundle_import_replace: false,
            bundle_import_sync_hop: false,
            bundle_busy: false,
            accounts: Vec::new(),
            proxies: Vec::new(),
            bridges: Vec::new(),
            ide_router: IdeRouterSnapshot {
                port: settings.ide_router_port,
                ..Default::default()
            },
            auto_switch: AutoSwitchStatus::default(),
            recommended_next: None,
            ide_shortcut_installed: false,
            autostart_enabled: false,
            cli_shims: CliShimStatus::default(),
            cli_statusline: crate::core::cli_statusline::StatuslineConfigStatus::default(),
            mcp_config: McpConfigStatus::default(),
            mcp_snippet_tab: 0,
            mcp_order_expanded: false,
            acp_config: AcpConfigStatus::default(),
            acp_live_sessions: Vec::new(),
            acp_self_test: None,
            acp_self_testing: false,
            gb_refreshing: false,
            acp_snippet_tab: 0,
            acp_order_expanded: false,
            hop_status: HopStatus {
                addr: settings.default_local_hop.clone(),
                online: false,
                latency_ms: None,
                checked_at: 0,
            },
            browser_registry: BrowserRegistrySummary::default(),
            camoufox: CamoufoxStatus::default(),
            gemini_bridge: GeminiBridgeSnapshot::default(),
            running_browser_profiles: HashSet::new(),
            existing_browser_profiles: HashSet::new(),
            camoufox_install: None,
            detected_antigravity: DetectedInstall::default(),
            detected_agy_cli: None,
            ide_runtime: IdeRuntimeStatus::default(),
            detected_local_hops: Vec::new(),
            events: Vec::new(),
            settings,
            weekly_anchor_state: crate::core::weekly_anchor::WeeklyAnchorState::default(),
            weekly_anchor_confirm_run: false,
            active_keyring_email: None,
            active_agy_installation_id: None,
            refreshing_accounts: HashSet::new(),
            probing_proxies: HashSet::new(),
            switching_account: None,
            account_manage_modal: None,
            relay_order_modal: None,
            onboarding_modal: None,
            onboarding_auto_prompted: false,
            relay_chain_expanded: false,
            oauth_modal: None,
            import_modal: None,
            export_modal: None,
            proxy_modal: None,
            settings_form,
            toast: None,
            ban_probe_confirm_account_id: None,
            weekly_anchor_confirm_account_id: None,
            ide_switch_confirm: None,
            delete_proxy_confirm: None,
            delete_account_confirm: None,
            confirm_action: None,
            settings_form_initialized: false,
            layout: initial_layout,
            system_dark: initial_sys_dark,
            floating_hud: initial_hud,
            last_observed_bounds: None,
            bounds_dirty_at: None,
            focus_handle: cx.focus_handle(),
            _subs: vec![sub_search, sub_rule, sub_onboarding_hop, sub_appearance],
        };

        if let Some(handle) = backend {
            handle.send(BackendCmd::LoadAll);
            ws.spawn_event_pump(handle, window, cx);
        }
        ws.spawn_tray_pump(window, cx);
        ws
    }

    fn build_settings_form(
        s: &AppSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SettingsFormState {
        SettingsFormState {
            default_local_hop: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("127.0.0.1:10808（留空直连）")
                    .default_value(s.default_local_hop.clone())
            }),
            browser_registry_path: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("registry.json 路径（可选）")
                    .default_value(s.browser_registry_path.clone())
            }),
            hub_version: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("2.33.0")
                    .default_value(s.hub_version.clone())
            }),
            hub_cl: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("1023160026")
                    .default_value(s.hub_cl.clone())
            }),
            agy_executable: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(if cfg!(target_os = "macos") {
                        "自动探测 ~/.local/bin/agy 或 /opt/homebrew/bin/agy"
                    } else {
                        "自动探测 %LOCALAPPDATA%\\agy\\bin\\agy.exe"
                    })
                    .default_value(s.agy_executable.clone())
            }),
            antigravity_classic_executable: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(if cfg!(target_os = "macos") {
                        "自动探测 /Applications/Antigravity.app"
                    } else {
                        "自动探测 %LOCALAPPDATA%\\Programs\\antigravity\\Antigravity.exe"
                    })
                    .default_value(s.antigravity_classic_executable.clone())
            }),
            antigravity_ide_executable: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(if cfg!(target_os = "macos") {
                        "可选 /Applications/Antigravity IDE.app"
                    } else {
                        "可选 Antigravity IDE 路径"
                    })
                    .default_value(s.antigravity_ide_executable.clone())
            }),
            camoufox_executable: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(if cfg!(target_os = "macos") {
                        "留空自动探测 ~/.agy-route/camoufox/Camoufox.app"
                    } else {
                        "留空自动探测 %LOCALAPPDATA%\\camoufox\\...\\camoufox.exe"
                    })
                    .default_value(s.camoufox_executable.clone())
            }),
            browser_profiles_dir: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("留空默认落盘在数据目录 browser-profiles")
                    .default_value(s.browser_profiles_dir.clone())
            }),
            default_workspace_dir: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(if cfg!(target_os = "macos") {
                        "如 ~/Code（启动 agy 终端的默认目录）"
                    } else {
                        "如 E:\\projects（启动 agy 终端的默认目录）"
                    })
                    .default_value(s.default_workspace_dir.clone())
            }),
            switch_cooldown_minutes: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("30")
                    .default_value(s.switch_cooldown_minutes.to_string())
            }),
            ide_router_port: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("18921")
                    .default_value(s.ide_router_port.to_string())
            }),
            auto_switch_cooldown_secs: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("120")
                    .default_value(s.auto_switch_cooldown_secs.to_string())
            }),
        }
    }

    fn spawn_event_pump(
        &mut self,
        handle: BackendHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = handle.evt_rx.clone();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(evt) = rx.recv().await {
                let updated = this.update_in(cx, |ws, window, cx| {
                    ws.handle_backend_event(evt, window, cx);
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn spawn_tray_pump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut ticks: u32 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(160))
                    .await;
                ticks = ticks.wrapping_add(1);
                let actions = tray::try_recv();
                let res = this.update_in(cx, |ws, window, cx| {
                    let now = Instant::now();
                    if let Some(ref mut t) = ws.toast {
                        if let Some(copied_at) = t.copied_at
                            && now.saturating_duration_since(copied_at) >= Duration::from_secs(2)
                        {
                            t.copied_at = None;
                            cx.notify();
                        }
                        if t.is_expired(now) {
                            ws.toast = None;
                            cx.notify();
                        }
                    }
                    if let Some((_, at)) = ws.ide_switch_confirm {
                        if at.elapsed() > Duration::from_secs(5) {
                            ws.ide_switch_confirm = None;
                            cx.notify();
                        }
                    }
                    if let Some((_, at)) = ws.delete_proxy_confirm {
                        if at.elapsed() > Duration::from_secs(5) {
                            ws.delete_proxy_confirm = None;
                            cx.notify();
                        }
                    }
                    if let Some((_, at)) = ws.delete_account_confirm {
                        if at.elapsed() > Duration::from_secs(5) {
                            ws.delete_account_confirm = None;
                            cx.notify();
                        }
                    }
                    // 防抖持久化主窗口尺寸/位置（拖拽结束约 800ms 后单次落盘）
                    if let Some(dirty_at) = ws.bounds_dirty_at {
                        if dirty_at.elapsed() >= Duration::from_millis(800) {
                            ws.bounds_dirty_at = None;
                            if let Some(bounds) = ws.last_observed_bounds.clone() {
                                if ws.settings.window_bounds.as_ref() != Some(&bounds) {
                                    ws.settings.window_bounds = Some(bounds.clone());
                                    ws.send_cmd(BackendCmd::SaveWindowBounds(bounds));
                                }
                            }
                        }
                    }
                    // 每 ~4s 轻量只读刷新一次 Floating HUD 状态（仅在启用联动或停留外观页时触发）
                    if ticks % 25 == 0
                        && ws.backend.is_some()
                        && (ws.settings.sync_floating_hud_theme
                            || (ws.tab == NavTab::Settings
                                && ws.settings_section == SettingsSection::Appearance))
                    {
                        ws.refresh_floating_hud(ws.settings.sync_floating_hud_theme, cx);
                    }
                    // 每 ~2.5s 做一次纯本机桥接遥测刷新（0 外网请求，实时显示连接数/字节/最近命中域名与 hop/ACP 状态）
                    if ticks % 16 == 0
                        && matches!(
                            ws.tab,
                            NavTab::Dashboard
                                | NavTab::Proxies
                                | NavTab::Acp
                                | NavTab::GeminiBridge
                                | NavTab::Events
                        )
                        && ws.backend.is_some()
                    {
                        ws.send_cmd(BackendCmd::RefreshLiveTelemetry);
                    }
                    for action in actions {
                        match action {
                            TrayAction::ShowMainWindow => tray::show_window(window, cx),
                            TrayAction::LaunchIde => {
                                ws.send_cmd(BackendCmd::LaunchIdeWithActiveRoute);
                            }
                            TrayAction::SwitchNextAccount => {
                                ws.send_cmd(BackendCmd::SwitchToBestNextIde);
                            }
                            TrayAction::SwitchAccount(account_id) => {
                                ws.trigger_switch(
                                    account_id,
                                    SwitchTarget::Classic,
                                    true,
                                    false,
                                    cx,
                                );
                            }
                            TrayAction::RefreshAllQuotas => {
                                ws.set_toast(
                                    ToastKind::Ok,
                                    "正在经各专属出口刷新全部配额…",
                                );
                                ws.send_cmd(BackendCmd::RefreshAllDueQuotas { force_all: true });
                                cx.notify();
                            }
                            TrayAction::TogglePrivacyMask => {
                                ws.toggle_privacy_mask(cx);
                            }
                            TrayAction::OpenAppearanceSettings => {
                                ws.settings_section = SettingsSection::Appearance;
                                ws.switch_tab(NavTab::Settings, window, cx);
                                tray::show_window(window, cx);
                            }
                            TrayAction::Quit => {
                                if let Some(ref b) = ws.backend {
                                    b.send(BackendCmd::Shutdown);
                                }
                                cx.quit();
                            }
                        }
                    }
                });
                if res.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_backend_event(
        &mut self,
        evt: BackendEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evt {
            BackendEvent::StateLoaded(snap) => {
                self.apply_snapshot(*snap, window, cx);
            }
            BackendEvent::TelemetryUpdated {
                bridges,
                ide_router,
                auto_switch,
                hop_status,
                browser_registry,
                ide_runtime,
                running_browser_profiles,
                acp_live_sessions,
                gemini_bridge,
            } => {
                self.bridges = bridges;
                self.ide_router = ide_router;
                self.auto_switch = auto_switch;
                self.hop_status = hop_status;
                self.browser_registry = browser_registry;
                self.ide_runtime = ide_runtime;
                self.running_browser_profiles = running_browser_profiles;
                self.acp_live_sessions = acp_live_sessions;
                self.gemini_bridge = gemini_bridge;
                self.sync_tray();
            }
            BackendEvent::AcpSelfTestDone(report) => {
                self.acp_self_testing = false;
                self.acp_self_test = Some(report);
            }
            BackendEvent::GeminiBridgeProbeDone(report) => {
                self.gb_probing = false;
                self.gb_probe_report = Some(report);
            }
            BackendEvent::CamoufoxInstallProgress(prog) => {
                if prog.active {
                    self.camoufox_install = Some(prog);
                } else {
                    self.camoufox_install = None;
                }
            }
            BackendEvent::ProxyProbed(res) => {
                self.probing_proxies.remove(&res.proxy_id);
                if res.ok {
                    self.set_toast(ToastKind::Ok, res.detail);
                } else {
                    self.set_toast(ToastKind::Err, res.detail);
                }
            }
            BackendEvent::OAuthReady {
                proxy_id,
                local_port,
                auth_url,
            } => {
                if let Some(m) = self.oauth_modal.as_mut() {
                    m.selected_proxy_id = Some(proxy_id);
                    m.local_port = Some(local_port);
                    m.auth_url = Some(auth_url);
                    m.status_text = format!(
                        "本地回环回调已就绪，换码将强制走专属端口 127.0.0.1:{local_port}。请在对应出口浏览器打开链接完成授权。"
                    );
                    m.in_progress = true;
                    m.error = None;
                }
            }
            BackendEvent::OAuthProgress(msg) => {
                if let Some(m) = self.oauth_modal.as_mut() {
                    m.status_text = msg;
                }
            }
            BackendEvent::OAuthFinished(res) => match res {
                Ok(email) => {
                    self.oauth_modal = None;
                    self.set_toast(
                        ToastKind::Ok,
                        format!("账号添加成功并已绑定出口：{email}"),
                    );
                }
                Err(err) => {
                    if let Some(m) = self.oauth_modal.as_mut() {
                        m.in_progress = false;
                        m.error = Some(err.clone());
                    }
                    self.set_toast(ToastKind::Err, err);
                }
            },
            BackendEvent::SwitchCompleted(res) => {
                self.switching_account = None;
                match res {
                    Ok(out) => {
                        let port_label = if let Some(rp) = out.ide_router_port {
                            format!("动态路由 127.0.0.1:{rp} -> {} :{}", out.proxy_name, out.local_port)
                        } else {
                            format!("127.0.0.1:{}", out.local_port)
                        };
                        let mut text = format!(
                            "已切换 {} -> {} ({port_label})",
                            out.target.as_str(),
                            out.email
                        );
                        if out.launched {
                            text.push_str("，已通过独立路由启动");
                        }
                        if let Some(w) = out.warning {
                            text.push_str(&format!(" · 注意: {w}"));
                        }
                        self.set_toast(ToastKind::Ok, text);
                    }
                    Err(e) => self.set_toast(ToastKind::Err, e),
                }
            }
            BackendEvent::ToastOk(msg) => {
                self.refreshing_accounts.clear();
                self.gb_refreshing = false;
                self.set_toast(ToastKind::Ok, msg);
            }
            BackendEvent::ToastErr(msg) => {
                self.refreshing_accounts.clear();
                self.gb_refreshing = false;
                self.set_toast(ToastKind::Err, msg);
            }
            BackendEvent::SyncBundleFinished => {
                self.bundle_busy = false;
            }
            BackendEvent::ShowMainWindow => {
                tray::show_window(window, cx);
            }
        }
        cx.notify();
    }

    pub fn apply_snapshot(
        &mut self,
        snap: FullStateSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let theme_changed = self.settings.theme != snap.settings.theme
            || self.settings.theme_preset != snap.settings.theme_preset
            || self.settings.theme_accent != snap.settings.theme_accent;
        let zoom_changed = clamp_ui_zoom_pct(self.settings.ui_zoom_pct)
            != clamp_ui_zoom_pct(snap.settings.ui_zoom_pct);
        let path_or_hop_changed = self.settings.antigravity_classic_executable
            != snap.settings.antigravity_classic_executable
            || self.settings.camoufox_executable != snap.settings.camoufox_executable
            || self.settings.default_local_hop != snap.settings.default_local_hop;
        self.accounts = snap.accounts;
        self.proxies = snap.proxies;
        // 若“添加账号”弹窗正处于无代理空态，在用户点击「一键使用本机代理」后自动帮选首个可用节点
        if let Some(ref mut om) = self.oauth_modal {
            if om.selected_proxy_id.is_none() {
                if let Some(first_ok) = self
                    .proxies
                    .iter()
                    .find(|p| p.enabled && p.hk_redirected != Some(true))
                {
                    om.selected_proxy_id = Some(first_ok.id.clone());
                }
            }
        }
        self.bridges = snap.bridges;
        self.ide_router = snap.ide_router;
        self.auto_switch = snap.auto_switch;
        self.recommended_next = snap.recommended_next;
        self.ide_shortcut_installed = snap.ide_shortcut_installed;
        self.autostart_enabled = snap.autostart_enabled;
        self.cli_shims = snap.cli_shims;
        self.cli_statusline = snap.cli_statusline;
        self.mcp_config = snap.mcp_config;
        self.acp_config = snap.acp_config;
        self.acp_live_sessions = snap.acp_live_sessions;
        self.hop_status = snap.hop_status;
        self.browser_registry = snap.browser_registry;
        self.camoufox = snap.camoufox;
        self.gemini_bridge = snap.gemini_bridge;
        self.gb_refreshing = false;
        self.running_browser_profiles = snap.running_browser_profiles;
        self.existing_browser_profiles = self
            .accounts
            .iter()
            .filter_map(|a| a.browser_profile_dir.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty() && std::path::Path::new(s).is_dir())
            .map(normalize_profile_dir_key)
            .collect();
        // 自动清理指向已删除账号/节点的悬空弹窗，避免打开空壳或静默新建节点
        if let Some(ref m) = self.account_manage_modal {
            if !self.accounts.iter().any(|a| a.id == m.account_id) {
                self.account_manage_modal = None;
            }
        }
        if let Some(ref m) = self.proxy_modal {
            if let Some(ref eid) = m.editing_id {
                if !self.proxies.iter().any(|p| p.id == *eid) {
                    self.proxy_modal = None;
                }
            }
        }
        if let Some(ref mut m) = self.relay_order_modal {
            m.draft_order
                .retain(|id| self.accounts.iter().any(|a| a.id == *id));
        }
        if let Some(ref mut m) = self.export_modal {
            m.account_ids
                .retain(|id| self.accounts.iter().any(|a| a.id == *id));
            if m.account_ids.is_empty() {
                self.export_modal = None;
            }
        }
        if let Some(ref mut m) = self.oauth_modal {
            if let Some(ref pid) = m.selected_proxy_id {
                if !self.proxies.iter().any(|p| p.id == *pid) {
                    m.selected_proxy_id = None;
                }
            }
        }
        self.detected_antigravity = snap.detected_antigravity;
        self.detected_agy_cli = snap.detected_agy_cli;
        self.ide_runtime = snap.ide_runtime;
        self.detected_local_hops = snap.detected_local_hops;
        self.events = snap.events;
        self.weekly_anchor_state = snap.weekly_anchor_state;
        self.active_keyring_email = snap.active_keyring_email;
        self.active_agy_installation_id = snap.active_agy_installation_id;
        self.settings = snap.settings;
        if !self.settings_form_initialized
            || !matches!(self.tab, NavTab::Settings | NavTab::IdeEnhance | NavTab::Cli)
            || path_or_hop_changed
        {
            self.settings_form = Self::build_settings_form(&self.settings, window, cx);
            self.settings_form_initialized = true;
        }
        if !self.gb_form_initialized || self.tab != NavTab::GeminiBridge {
            self.sync_gb_inputs_from_settings(window, cx);
            self.gb_form_initialized = true;
        }
        if !self.onboarding_auto_prompted
            && !self.settings.onboarding_completed
            && self.accounts.is_empty()
            && self.proxies.is_empty()
            && self.onboarding_modal.is_none()
        {
            self.onboarding_auto_prompted = true;
            self.open_onboarding_modal(cx);
        }
        if theme_changed {
            self.apply_theme(cx);
        }
        if self.settings.privacy_mask_accounts
            && matches!(
                self.inline_note_editor.as_ref().map(|e| &e.target),
                Some(InlineNoteTarget::Account(_))
            )
        {
            self.inline_note_editor = None;
        }
        if let Some(ref target) = self.open_card_menu {
            let exists = match target {
                CardMenuTarget::Account(id) => self.accounts.iter().any(|a| &a.id == id),
                CardMenuTarget::Proxy(id) => self.proxies.iter().any(|p| &p.id == id),
            };
            if !exists {
                self.open_card_menu = None;
            }
        }
        if let Some(ref editor) = self.inline_note_editor {
            let exists = match &editor.target {
                InlineNoteTarget::Account(id) => self.accounts.iter().any(|a| &a.id == id),
                InlineNoteTarget::Proxy(id) => self.proxies.iter().any(|p| &p.id == id),
            };
            if !exists {
                self.inline_note_editor = None;
            }
        }
        if zoom_changed {
            self.apply_ui_zoom(window, cx);
        }
        self.sync_tray();
        cx.notify();
    }

    /// 将持久化 `settings` 同步回填到 Web 桥接配置表单（Token 永不明文回显）。
    pub fn sync_gb_inputs_from_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let named_origin = self.settings.gemini_bridge_named_origin.clone();
        let custom_origin = self.settings.gemini_bridge_custom_origin.clone();
        let ssh_target = self.settings.gemini_bridge_ssh_target.clone();
        let ssh_port = if self.settings.gemini_bridge_ssh_port == 0 {
            DEFAULT_GEMINI_BRIDGE_SSH_PORT
        } else {
            self.settings.gemini_bridge_ssh_port
        }
        .to_string();
        let ssh_remote_port =
            if (1024..=65535).contains(&self.settings.gemini_bridge_ssh_remote_port) {
                self.settings.gemini_bridge_ssh_remote_port
            } else {
                DEFAULT_GEMINI_BRIDGE_SSH_REMOTE_PORT
            }
            .to_string();
        let ssh_key = self.settings.gemini_bridge_ssh_identity_file.clone();

        self.gb_named_origin_input
            .update(cx, |st, cx| st.set_value(named_origin, window, cx));
        self.gb_custom_origin_input
            .update(cx, |st, cx| st.set_value(custom_origin, window, cx));
        self.gb_ssh_target_input
            .update(cx, |st, cx| st.set_value(ssh_target, window, cx));
        self.gb_ssh_port_input
            .update(cx, |st, cx| st.set_value(ssh_port, window, cx));
        self.gb_ssh_remote_port_input
            .update(cx, |st, cx| st.set_value(ssh_remote_port, window, cx));
        self.gb_ssh_key_input
            .update(cx, |st, cx| st.set_value(ssh_key, window, cx));
    }

    pub fn set_gemini_bridge_mode(
        &mut self,
        mode: GeminiBridgeTunnelMode,
        cx: &mut Context<Self>,
    ) {
        if self.settings.gemini_bridge_tunnel_mode != mode {
            self.settings.gemini_bridge_tunnel_mode = mode;
            self.gb_probe_report = None;
            self.send_cmd(BackendCmd::SaveSettings(self.settings.clone()));
            cx.notify();
        }
    }

    /// 校验并持久化当前 Web 桥接隧道/反代表单配置；失败时弹错误 Toast 并返回 false。
    pub fn save_gemini_bridge_config(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        quiet_toast: bool,
    ) -> bool {
        match self.settings.gemini_bridge_tunnel_mode {
            GeminiBridgeTunnelMode::CloudflareQuick => {}
            GeminiBridgeTunnelMode::CloudflareNamed => {
                let raw_origin = self
                    .gb_named_origin_input
                    .read(cx)
                    .value()
                    .trim()
                    .to_string();
                let origin = match normalize_public_origin(&raw_origin) {
                    Ok(o) => o,
                    Err(e) => {
                        self.set_toast(ToastKind::Err, e.to_string());
                        cx.notify();
                        return false;
                    }
                };
                let typed_tok = self
                    .gb_tunnel_token_input
                    .read(cx)
                    .value()
                    .trim()
                    .to_string();
                if typed_tok.is_empty()
                    && self.settings.gemini_bridge_tunnel_token.trim().is_empty()
                {
                    self.set_toast(ToastKind::Err, "请填写 Cloudflare Tunnel Token");
                    cx.notify();
                    return false;
                }
                self.settings.gemini_bridge_named_origin = origin.clone();
                if !typed_tok.is_empty() {
                    self.settings.gemini_bridge_tunnel_token = typed_tok;
                    // 保存后立即清空输入框，不在界面保留明文 Token
                    self.gb_tunnel_token_input
                        .update(cx, |st, cx| st.set_value(String::new(), window, cx));
                }
                self.gb_named_origin_input
                    .update(cx, |st, cx| st.set_value(origin, window, cx));
            }
            GeminiBridgeTunnelMode::CustomReverseProxy => {
                let raw_origin = self
                    .gb_custom_origin_input
                    .read(cx)
                    .value()
                    .trim()
                    .to_string();
                let origin = match normalize_public_origin(&raw_origin) {
                    Ok(o) => o,
                    Err(e) => {
                        self.set_toast(ToastKind::Err, e.to_string());
                        cx.notify();
                        return false;
                    }
                };
                self.settings.gemini_bridge_custom_origin = origin.clone();
                self.gb_custom_origin_input
                    .update(cx, |st, cx| st.set_value(origin, window, cx));

                let raw_target = self.gb_ssh_target_input.read(cx).value().trim().to_string();
                let raw_ssh_port = self.gb_ssh_port_input.read(cx).value().trim().to_string();
                let raw_remote_port = self
                    .gb_ssh_remote_port_input
                    .read(cx)
                    .value()
                    .trim()
                    .to_string();
                let raw_key = self.gb_ssh_key_input.read(cx).value().trim().to_string();

                let parsed_ssh_port = if raw_ssh_port.is_empty() {
                    DEFAULT_GEMINI_BRIDGE_SSH_PORT
                } else {
                    match raw_ssh_port.parse::<u16>().ok().filter(|&p| p >= 1) {
                        Some(p) => p,
                        None => {
                            self.set_toast(ToastKind::Err, "SSH 端口需为 1~65535 之间的整数");
                            cx.notify();
                            return false;
                        }
                    }
                };
                let parsed_remote_port = if raw_remote_port.is_empty() {
                    DEFAULT_GEMINI_BRIDGE_SSH_REMOTE_PORT
                } else {
                    match raw_remote_port
                        .parse::<u16>()
                        .ok()
                        .filter(|p| (1024..=65535).contains(p))
                    {
                        Some(p) => p,
                        None => {
                            self.set_toast(
                                ToastKind::Err,
                                "VPS 远端回环端口需为 1024~65535 之间的整数",
                            );
                            cx.notify();
                            return false;
                        }
                    }
                };

                if self.settings.gemini_bridge_ssh_tunnel_enabled {
                    if let Err(e) = validate_ssh_target(&raw_target) {
                        self.set_toast(ToastKind::Err, e.to_string());
                        cx.notify();
                        return false;
                    }
                }
                self.settings.gemini_bridge_ssh_target = raw_target;
                self.settings.gemini_bridge_ssh_port = parsed_ssh_port;
                self.settings.gemini_bridge_ssh_remote_port = parsed_remote_port;
                self.settings.gemini_bridge_ssh_identity_file = raw_key;
            }
        }
        self.send_cmd(BackendCmd::SaveSettings(self.settings.clone()));
        if !quiet_toast {
            self.set_toast(ToastKind::Ok, "已保存 Web 桥接接入配置");
        }
        cx.notify();
        true
    }

    /// 先自动校验并保存表单配置，再启动/重启受管 Web 桥接服务。
    pub fn start_gemini_bridge_with_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.save_gemini_bridge_config(window, cx, true) {
            return;
        }
        self.gb_probe_report = None;
        self.send_cmd(BackendCmd::StartGeminiBridgeTunnel);
        cx.notify();
    }

    pub fn trigger_gemini_bridge_probe(&mut self, cx: &mut Context<Self>) {
        if self.gb_probing {
            return;
        }
        self.gb_probing = true;
        self.send_cmd(BackendCmd::ProbeGeminiBridgeEndpoint);
        cx.notify();
    }

    pub fn theme_mode_pref(&self) -> theme::ThemeModePref {
        theme::ThemeModePref::from_str(&self.settings.theme)
    }

    pub fn theme_preset(&self) -> theme::ThemePreset {
        theme::ThemePreset::from_str(&self.settings.theme_preset)
    }

    pub fn theme_accent(&self) -> theme::ThemeAccent {
        theme::ThemeAccent::from_str(&self.settings.theme_accent)
    }

    pub fn ui_density(&self) -> theme::UiDensity {
        theme::UiDensity::from_str(&self.settings.ui_density)
    }

    pub fn quota_bar_style(&self) -> theme::QuotaBarStyle {
        theme::QuotaBarStyle::from_str(&self.settings.quota_bar_style)
    }

    pub fn quota_color_mode(&self) -> theme::QuotaColorMode {
        theme::QuotaColorMode::from_str(&self.settings.quota_color_mode)
    }

    pub fn quota_reset_format(&self) -> theme::QuotaResetFormat {
        theme::QuotaResetFormat::from_str(&self.settings.quota_reset_format)
    }

    pub fn tray_title_mode(&self) -> theme::TrayTitleMode {
        theme::TrayTitleMode::from_str(&self.settings.tray_title_mode)
    }

    pub fn ui_zoom_pct(&self) -> u16 {
        clamp_ui_zoom_pct(self.settings.ui_zoom_pct)
    }

    /// 同步 GPUI 根 `rem_size` 与 `Theme` 基准字号，实现文字、图标与卡片布局等比缩放。
    pub fn apply_ui_zoom(&mut self, window: &mut Window, cx: &mut App) {
        let pct = self.ui_zoom_pct();
        let factor = pct as f32 / 100.0;
        window.set_rem_size(px(BASE_REM_PX * factor));
        if cx.has_global::<Theme>() {
            let t = cx.global_mut::<Theme>();
            t.font_size = px(BASE_REM_PX * factor);
            t.mono_font_size = px(13.0 * factor);
        }
        let vp = window.viewport_size();
        self.layout = ResponsiveLayout::from_viewport_zoom(
            f32::from(vp.width),
            f32::from(vp.height),
            self.ui_density(),
            pct,
        );
    }

    pub fn set_ui_zoom(&mut self, pct: u16, window: &mut Window, cx: &mut Context<Self>) {
        let clamped = clamp_ui_zoom_pct(pct);
        if self.ui_zoom_pct() == clamped {
            return;
        }
        self.settings.ui_zoom_pct = clamped;
        self.apply_ui_zoom(window, cx);
        self.emit_appearance_cmd();
        self.set_toast(ToastKind::Ok, format!("界面缩放已调至 {clamped}%"));
        cx.notify();
    }

    pub fn step_ui_zoom(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        let next = step_ui_zoom_pct(self.ui_zoom_pct(), delta);
        self.set_ui_zoom(next, window, cx);
    }

    /// 生成已完成隐私脱敏的托盘/菜单栏快照（供原生托盘与测试共用）。
    pub fn build_tray_snapshot(&self) -> tray::TraySnapshot {
        use crate::ui::widgets::{extract_w_5h_summary, format_reset_by_mode};

        let active_email = self.active_keyring_email.as_deref();
        let active_acc = active_email.and_then(|em| {
            self.accounts
                .iter()
                .find(|a| a.email.eq_ignore_ascii_case(em))
        });

        let (active_weekly_pct, active_five_h_pct, active_reset_hint) = match active_acc {
            Some(acc) => {
                let (w, h) = extract_w_5h_summary(acc);
                let reset_raw = acc
                    .quota
                    .as_ref()
                    .and_then(|q| {
                        q.quota_groups
                            .iter()
                            .find(|g| crate::core::quota::is_gemini_primary_group(g))
                            .and_then(|g| {
                                g.buckets
                                    .iter()
                                    .find(|b| {
                                        let bw = b.window.to_ascii_lowercase();
                                        let bid = b.bucket_id.to_ascii_lowercase();
                                        bw.contains("5h") || bw.contains("hour") || bid.contains("5h")
                                    })
                                    .map(|b| b.reset_time.as_str())
                            })
                    })
                    .unwrap_or("");
                let hint = format_reset_by_mode(reset_raw, self.quota_reset_format());
                (w, h, hint)
            }
            None => (None, None, String::new()),
        };

        let active_label = active_acc
            .map(|a| self.display_email(&a.email))
            .or_else(|| active_email.map(|em| self.display_email(em)));
        let active_tier = active_acc.map(|a| a.tier_label().to_string());

        let recommended_next_label = self
            .recommended_next
            .as_ref()
            .map(|c| self.display_short_label(&c.cli_alias, &c.email));

        let mut healthy: Vec<&AccountRecord> = self
            .accounts
            .iter()
            .filter(|a| self.is_account_healthy(a))
            .collect();
        healthy.sort_by(|a, b| {
            let key = |acc: &AccountRecord| {
                let is_cur = active_email
                    .map(|e| e.eq_ignore_ascii_case(&acc.email))
                    .unwrap_or(false);
                let qpos = self
                    .settings
                    .auto_switch_order
                    .iter()
                    .position(|id| id == &acc.id)
                    .unwrap_or(usize::MAX);
                let star_r = if acc.starred { 0u8 } else { 1u8 };
                let tier_r: u8 = match acc.tier_label() {
                    "ULTRA" => 0,
                    "PRO" => 1,
                    "FREE" => 2,
                    _ => 3,
                };
                (!is_cur, qpos, star_r, tier_r, acc.email.to_ascii_lowercase())
            };
            key(a).cmp(&key(b))
        });

        let quick_switch_accounts = healthy
            .into_iter()
            .take(tray::MAX_QUICK_SWITCH_ITEMS)
            .map(|acc| {
                let (w, h) = extract_w_5h_summary(acc);
                let is_active = active_email
                    .map(|e| e.eq_ignore_ascii_case(&acc.email))
                    .unwrap_or(false);
                let label = if !acc.cli_alias.trim().is_empty() {
                    format!(
                        "{} · {}",
                        self.display_short_label(&acc.cli_alias, &acc.email),
                        self.display_email(&acc.email)
                    )
                } else {
                    self.display_email(&acc.email)
                };
                tray::TrayAccountEntry {
                    account_id: acc.id.clone(),
                    display_label: label,
                    tier: acc.tier_label().to_string(),
                    five_h_pct: h,
                    weekly_pct: w,
                    is_active,
                    starred: acc.starred,
                }
            })
            .collect();

        tray::TraySnapshot {
            title_mode: self.tray_title_mode(),
            privacy_masked: self.is_privacy_masked(),
            active_label,
            active_tier,
            active_five_h_pct,
            active_weekly_pct,
            active_reset_hint,
            route_port: self.ide_router.port,
            route_proxy_name: self.ide_router.proxy_name.clone(),
            route_listening: self.ide_router.listening,
            recommended_next_label,
            quick_switch_accounts,
        }
    }

    pub fn sync_tray(&self) {
        if self.backend.is_none() || !tray::is_available() {
            return;
        }
        tray::update_state(&self.build_tray_snapshot());
    }

    pub fn is_dark(&self) -> bool {
        self.theme_mode_pref().resolve_is_dark(self.system_dark)
    }

    pub fn apply_theme(&self, cx: &mut App) {
        theme::install_styled(
            self.is_dark(),
            self.theme_preset(),
            self.theme_accent(),
            cx,
        );
    }

    fn emit_appearance_cmd(&self) {
        self.send_cmd(BackendCmd::SetAppearance {
            theme: self.settings.theme.clone(),
            theme_preset: self.settings.theme_preset.clone(),
            theme_accent: self.settings.theme_accent.clone(),
            ui_density: self.settings.ui_density.clone(),
            quota_bar_style: self.settings.quota_bar_style.clone(),
            quota_color_mode: self.settings.quota_color_mode.clone(),
            quota_reset_format: self.settings.quota_reset_format.clone(),
            tray_title_mode: self.settings.tray_title_mode.clone(),
            ui_zoom_pct: self.ui_zoom_pct(),
            sync_floating_hud_theme: self.settings.sync_floating_hud_theme,
        });
    }

    pub fn set_appearance(
        &mut self,
        theme_mode: Option<theme::ThemeModePref>,
        preset: Option<theme::ThemePreset>,
        accent: Option<theme::ThemeAccent>,
        density: Option<theme::UiDensity>,
        cx: &mut Context<Self>,
    ) {
        if let Some(m) = theme_mode {
            self.settings.theme = m.as_str().to_string();
        }
        if let Some(p) = preset {
            self.settings.theme_preset = p.as_str().to_string();
        }
        if let Some(a) = accent {
            self.settings.theme_accent = a.as_str().to_string();
        }
        if let Some(d) = density {
            self.settings.ui_density = d.as_str().to_string();
        }
        self.apply_theme(cx);
        self.emit_appearance_cmd();
        self.sync_tray();
        cx.notify();
    }

    pub fn set_quota_display(
        &mut self,
        bar_style: Option<theme::QuotaBarStyle>,
        color_mode: Option<theme::QuotaColorMode>,
        reset_format: Option<theme::QuotaResetFormat>,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = bar_style {
            self.settings.quota_bar_style = s.as_str().to_string();
        }
        if let Some(c) = color_mode {
            self.settings.quota_color_mode = c.as_str().to_string();
        }
        if let Some(r) = reset_format {
            self.settings.quota_reset_format = r.as_str().to_string();
        }
        self.emit_appearance_cmd();
        self.sync_tray();
        cx.notify();
    }

    pub fn set_tray_title_mode(&mut self, mode: theme::TrayTitleMode, cx: &mut Context<Self>) {
        self.settings.tray_title_mode = mode.as_str().to_string();
        self.emit_appearance_cmd();
        self.sync_tray();
        cx.notify();
    }

    pub fn set_sync_floating_hud_theme(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.sync_floating_hud_theme = enabled;
        if enabled {
            self.refresh_floating_hud(true, cx);
        } else {
            self.emit_appearance_cmd();
            cx.notify();
        }
    }

    pub fn refresh_floating_hud(&mut self, apply_if_synced: bool, cx: &mut Context<Self>) {
        let next = crate::core::floating_hud::inspect_readonly();
        let changed = next != self.floating_hud;
        self.floating_hud = next;
        if apply_if_synced {
            self.apply_floating_hud_mapping_internal(false, cx);
        } else if changed {
            cx.notify();
        }
    }

    pub fn apply_floating_hud_theme_once(&mut self, cx: &mut Context<Self>) {
        if !self.floating_hud.detected {
            self.floating_hud = crate::core::floating_hud::inspect_readonly();
        }
        if !self.apply_floating_hud_mapping_internal(true, cx) {
            self.set_toast(ToastKind::Err, "未检测到可用的 Floating HUD 主题配置");
            cx.notify();
        }
    }

    fn apply_floating_hud_mapping_internal(
        &mut self,
        force_notify_toast: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((tone, preset, accent)) = self.floating_hud.mapped_appearance() else {
            return false;
        };
        let changed = self.settings.theme != tone
            || self.settings.theme_preset != preset
            || self.settings.theme_accent != accent;
        if changed || force_notify_toast {
            self.settings.theme = tone.to_string();
            self.settings.theme_preset = preset.to_string();
            self.settings.theme_accent = accent.to_string();
            self.apply_theme(cx);
            self.emit_appearance_cmd();
            if force_notify_toast {
                let hud_name = self
                    .floating_hud
                    .active_theme_key()
                    .map(crate::core::floating_hud::display_hud_theme_name)
                    .unwrap_or("默认");
                self.set_toast(
                    ToastKind::Ok,
                    format!("已同步 Floating HUD 主题：{hud_name}"),
                );
            }
            cx.notify();
        }
        true
    }

    /// 采集当前窗口可安全序列化的几何信息（过滤最小化/异常尺寸）。
    pub fn snapshot_window_bounds(
        &self,
        window: &Window,
    ) -> Option<crate::core::models::SavedWindowBounds> {
        let maximized = window.is_maximized();
        let wb = match window.window_bounds() {
            WindowBounds::Windowed(b) | WindowBounds::Maximized(b) => b,
            WindowBounds::Fullscreen(_) => return None,
        };
        let x = f32::from(wb.origin.x);
        let y = f32::from(wb.origin.y);
        let width = f32::from(wb.size.width);
        let height = f32::from(wb.size.height);
        if !x.is_finite()
            || !y.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width < 600.0
            || height < 420.0
        {
            return None;
        }
        Some(crate::core::models::SavedWindowBounds {
            x,
            y,
            width,
            height,
            maximized,
        })
    }

    fn track_window_bounds(&mut self, window: &Window) {
        if self.backend.is_none() {
            return;
        }
        let Some(cur) = self.snapshot_window_bounds(window) else {
            return;
        };
        let changed = self.last_observed_bounds.as_ref().is_some_and(|prev| {
            (prev.x - cur.x).abs() >= 2.0
                || (prev.y - cur.y).abs() >= 2.0
                || (prev.width - cur.width).abs() >= 2.0
                || (prev.height - cur.height).abs() >= 2.0
                || prev.maximized != cur.maximized
        });
        if self.last_observed_bounds.is_none() {
            self.last_observed_bounds = Some(cur);
        } else if changed {
            self.last_observed_bounds = Some(cur);
            self.bounds_dirty_at = Some(Instant::now());
        }
    }

    /// 是否已开启账号一键遮蔽（隐私模式）。
    pub fn is_privacy_masked(&self) -> bool {
        self.settings.privacy_mask_accounts
    }

    /// 一键切换账号隐私遮蔽状态并轻量持久化至本地 SQLite。
    pub fn toggle_privacy_mask(&mut self, cx: &mut Context<Self>) {
        let next = !self.settings.privacy_mask_accounts;
        self.settings.privacy_mask_accounts = next;
        if next
            && matches!(
                self.inline_note_editor.as_ref().map(|e| &e.target),
                Some(InlineNoteTarget::Account(_))
            )
        {
            // 开启隐私遮蔽时立即关闭账号备注行内编辑，防止原文暴露或脱敏字符回写数据库
            self.inline_note_editor = None;
        }
        let shortcut_hint = if cfg!(target_os = "macos") {
            "⌘⇧M"
        } else {
            "Ctrl+Shift+M"
        };
        self.set_toast(
            ToastKind::Ok,
            if next {
                format!("已开启账号一键遮蔽（快捷键 {shortcut_hint}）")
            } else {
                "已关闭账号遮蔽，恢复明文显示".to_string()
            },
        );
        self.send_cmd(BackendCmd::SetPrivacyMask(next));
        self.sync_tray();
        cx.notify();
    }

    /// 按当前隐私遮蔽状态格式化账号邮箱。
    pub fn display_email(&self, email: &str) -> String {
        if self.is_privacy_masked() {
            privacy::mask_email(email)
        } else {
            email.to_string()
        }
    }

    /// 按当前隐私遮蔽状态格式化紧凑短标签（优先短别名，未设别名回退邮箱前缀时自动脱敏）。
    pub fn display_short_label(&self, cli_alias: &str, email: &str) -> String {
        if self.is_privacy_masked() {
            privacy::mask_short_label(cli_alias, email)
        } else {
            let alias = cli_alias.trim();
            if !alias.is_empty() {
                alias.to_string()
            } else {
                email
                    .split('@')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(email)
                    .to_string()
            }
        }
    }

    /// 按当前隐私遮蔽状态对日志/Toast 等可读正文中的内嵌邮箱自动脱敏。
    pub fn display_text_redacted(&self, text: &str) -> String {
        if self.is_privacy_masked() {
            privacy::mask_emails_in_text(text)
        } else {
            text.to_string()
        }
    }

    /// 按当前隐私遮蔽状态脱敏 Project ID / 设备指纹 UUID。
    pub fn display_sensitive_id(&self, raw: &str) -> String {
        if self.is_privacy_masked() {
            privacy::mask_sensitive_id(raw)
        } else {
            raw.to_string()
        }
    }

    /// 展开或收起某张卡片的「··· 更多」浮动操作菜单。
    pub fn toggle_card_menu(&mut self, target: CardMenuTarget, cx: &mut Context<Self>) {
        if self.open_card_menu.as_ref() == Some(&target) {
            self.open_card_menu = None;
        } else {
            self.open_card_menu = Some(target);
        }
        cx.notify();
    }

    /// 打开卡片内快捷备注编辑器（隐私遮蔽开启时严格禁止编辑账号备注，杜绝脱敏符落库污染）。
    pub fn open_inline_note_editor(
        &mut self,
        target: InlineNoteTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial_value = match &target {
            InlineNoteTarget::Account(id) => {
                if self.is_privacy_masked() {
                    self.set_toast(
                        ToastKind::Err,
                        "隐私遮蔽已开启，请先关闭遮蔽后再编辑账号备注",
                    );
                    cx.notify();
                    return;
                }
                match self.accounts.iter().find(|a| &a.id == id) {
                    Some(a) => a.notes.clone(),
                    None => return,
                }
            }
            InlineNoteTarget::Proxy(id) => match self.proxies.iter().find(|p| &p.id == id) {
                Some(p) => p.notes.clone(),
                None => return,
            },
        };
        self.open_card_menu = None;
        let placeholder = match target {
            InlineNoteTarget::Account(_) => "输入账号备注（如 主力 / 到期日 / 用途），回车保存",
            InlineNoteTarget::Proxy(_) => "输入节点备注（如 住宅IP / 机房到期 / 用途），回车保存",
        };
        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(placeholder);
            s.set_value(initial_value, window, cx);
            s
        });
        let sub = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.save_inline_note(cx);
            }
        });
        self.inline_note_editor = Some(InlineNoteEditorState {
            target,
            input,
            _sub: sub,
            needs_focus: true,
        });
        cx.notify();
    }

    pub fn cancel_inline_note_editor(&mut self, cx: &mut Context<Self>) {
        if self.inline_note_editor.take().is_some() {
            cx.notify();
        }
    }

    pub fn save_inline_note(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.inline_note_editor.take() else {
            return;
        };
        let notes = editor.input.read(cx).value().trim().to_string();
        match editor.target {
            InlineNoteTarget::Account(account_id) => {
                if self.is_privacy_masked() {
                    self.set_toast(ToastKind::Err, "隐私遮蔽已开启，已取消写入账号备注");
                    cx.notify();
                    return;
                }
                if let Some(a) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                    a.notes = notes.clone();
                }
                self.send_cmd(BackendCmd::UpdateAccountNotes { account_id, notes });
            }
            InlineNoteTarget::Proxy(proxy_id) => {
                if let Some(p) = self.proxies.iter_mut().find(|p| p.id == proxy_id) {
                    p.notes = notes.clone();
                }
                self.send_cmd(BackendCmd::UpdateProxyNotes { proxy_id, notes });
            }
        }
        cx.notify();
    }

    /// 按当前隐私遮蔽状态格式化账号备注胶囊。
    pub fn display_account_notes(&self, notes: &str) -> String {
        let trimmed = notes.trim();
        if trimmed.is_empty() {
            String::new()
        } else if self.is_privacy_masked() {
            "••••••".to_string()
        } else {
            trimmed.to_string()
        }
    }

    pub fn is_account_browser_running(&self, acc: &AccountRecord) -> bool {
        let Some(dir) = acc.browser_profile_dir.as_deref() else {
            return false;
        };
        let key = normalize_profile_dir_key(dir);
        !key.is_empty() && self.running_browser_profiles.contains(&key)
    }

    pub fn has_bound_browser_dir(&self, acc: &AccountRecord) -> bool {
        let Some(dir) = acc.browser_profile_dir.as_deref() else {
            return false;
        };
        let key = normalize_profile_dir_key(dir);
        !key.is_empty() && self.existing_browser_profiles.contains(&key)
    }

    /// 通用 5 秒二段确认检查（不触发状态变更，用于渲染高亮提示）。
    pub fn is_confirm_armed(&self, key: &str) -> bool {
        self.confirm_action
            .as_ref()
            .is_some_and(|(k, at)| k == key && at.elapsed() < Duration::from_secs(5))
    }

    /// 通用 5 秒二段高危确认：首次点击进入武装态并弹提示，5 秒内二次点击返回 `true` 并清空武装态。
    pub fn arm_or_confirm(&mut self, key: &str, hint: &str, cx: &mut Context<Self>) -> bool {
        if self.is_confirm_armed(key) {
            self.confirm_action = None;
            cx.notify();
            true
        } else {
            self.confirm_action = Some((key.to_string(), Instant::now()));
            self.set_toast(ToastKind::Err, hint);
            cx.notify();
            false
        }
    }

    pub fn set_toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toast = Some(Toast::new(kind, text.into()));
    }

    pub fn send_cmd(&self, cmd: BackendCmd) {
        if let Some(ref b) = self.backend {
            b.send(cmd);
        }
    }

    pub fn proxy_for(&self, proxy_id: Option<&str>) -> Option<&ProxyNode> {
        let pid = proxy_id?;
        self.proxies.iter().find(|p| p.id == pid)
    }

    pub fn bridge_snapshot(&self, proxy_id: &str) -> Option<&BridgeStatusSnapshot> {
        self.bridges.iter().find(|b| b.proxy_id == proxy_id)
    }

    pub fn is_bridge_listening(&self, proxy_id: &str) -> bool {
        self.bridge_snapshot(proxy_id)
            .map(|b| b.listening)
            .unwrap_or(false)
    }

    pub fn occupant_for_proxy(&self, proxy_id: &str) -> Option<&AccountRecord> {
        self.accounts
            .iter()
            .find(|a| a.bound_proxy_id.as_deref() == Some(proxy_id))
    }

    pub fn occupants_for_proxy(&self, proxy_id: &str) -> Vec<&AccountRecord> {
        let mut list: Vec<&AccountRecord> = self
            .accounts
            .iter()
            .filter(|a| a.bound_proxy_id.as_deref() == Some(proxy_id))
            .collect();
        // 排序：真正在用排前 -> 需验证/地区受限次之 -> TOS 封禁 -> 已停用
        list.sort_by(|a, b| {
            let rank = |acc: &AccountRecord| -> (u8, String) {
                let bucket = if acc.disabled {
                    3
                } else if acc.quota.as_ref().is_some_and(|q| q.is_banned()) {
                    2
                } else if acc.quota.as_ref().is_some_and(|q| q.has_ide_issue()) {
                    1
                } else {
                    0
                };
                (bucket, acc.email.to_ascii_lowercase())
            };
            rank(a).cmp(&rank(b))
        });
        list
    }

    pub fn proxy_bind_stats(&self, proxy_id: &str) -> ProxyBindStats {
        let mut stats = ProxyBindStats::default();
        for acc in self
            .accounts
            .iter()
            .filter(|a| a.bound_proxy_id.as_deref() == Some(proxy_id))
        {
            stats.total += 1;
            let is_banned = acc.quota.as_ref().is_some_and(|q| q.is_banned());
            let has_issue = acc.quota.as_ref().is_some_and(|q| q.has_ide_issue());
            if !acc.disabled && !has_issue {
                stats.active += 1;
            }
            if acc.disabled || is_banned {
                stats.cleanable_dead += 1;
            }
        }
        stats
    }

    pub fn proxy_bind_count(&self, proxy_id: &str) -> usize {
        self.proxy_bind_stats(proxy_id).total
    }

    /// 获取所有已启用且未送中的可用出口列表（支持多号共用，优先按真正在用数、其次总绑定数从少到多排序）。
    pub fn available_free_proxies(&self, include_proxy_id: Option<&str>) -> Vec<&ProxyNode> {
        let mut list: Vec<&ProxyNode> = self
            .proxies
            .iter()
            .filter(|p| {
                if include_proxy_id == Some(p.id.as_str()) {
                    return true;
                }
                p.enabled && p.hk_redirected != Some(true)
            })
            .collect();
        list.sort_by_key(|p| {
            let st = self.proxy_bind_stats(&p.id);
            (st.active, st.total, p.effective_port())
        });
        list
    }

    /// 判断账号是否处于“真正可用健康”状态（未禁用、无封禁/需验证/地区受限异常，且绑定了已启用且未送中的出口）。
    pub fn is_account_healthy(&self, a: &AccountRecord) -> bool {
        if a.disabled {
            return false;
        }
        if a.quota.as_ref().is_some_and(|q| q.has_ide_issue()) {
            return false;
        }
        self.proxy_for(a.bound_proxy_id.as_deref())
            .is_some_and(|p| p.enabled && p.hk_redirected != Some(true))
    }

    pub fn healthy_account_count(&self) -> usize {
        self.accounts
            .iter()
            .filter(|a| self.is_account_healthy(a))
            .count()
    }

    pub fn has_active_account_filters(&self) -> bool {
        self.account_starred_only
            || self.account_status_filter != AccountStatusFilter::All
            || self.account_model_filter != AccountModelFilter::All
            || self.account_tier_filter != AccountTierFilter::All
            || !self.search_query.is_empty()
    }

    pub fn is_flagship_preset_active(&self) -> bool {
        !self.account_starred_only
            && self.account_status_filter == AccountStatusFilter::Healthy
            && self.account_model_filter == AccountModelFilter::Advanced
            && self.account_tier_filter == AccountTierFilter::All
    }

    pub fn account_matches_filters(
        &self,
        a: &AccountRecord,
        starred_only: bool,
        status: AccountStatusFilter,
        model: AccountModelFilter,
        tier: AccountTierFilter,
    ) -> bool {
        if starred_only && !a.starred {
            return false;
        }
        let status_ok = match status {
            AccountStatusFilter::All => true,
            AccountStatusFilter::Healthy => self.is_account_healthy(a),
            AccountStatusFilter::Unbound => a.bound_proxy_id.is_none(),
            AccountStatusFilter::Issue => {
                !a.disabled && a.quota.as_ref().is_some_and(|q| q.has_ide_issue())
            }
            AccountStatusFilter::Validation => {
                !a.disabled && a.quota.as_ref().is_some_and(|q| q.is_validation_required())
            }
            AccountStatusFilter::Location => {
                !a.disabled && a.quota.as_ref().is_some_and(|q| q.is_location_restricted())
            }
            AccountStatusFilter::Banned => {
                !a.disabled && a.quota.as_ref().is_some_and(|q| q.is_banned())
            }
            AccountStatusFilter::Disabled => a.disabled,
        };
        if !status_ok {
            return false;
        }
        let tier_ok = match tier {
            AccountTierFilter::All => true,
            AccountTierFilter::Ultra => a.tier_label() == "ULTRA",
            AccountTierFilter::Pro => a.tier_label() == "PRO",
            AccountTierFilter::Free => a.tier_label() == "FREE",
        };
        if !tier_ok {
            return false;
        }
        if model != AccountModelFilter::All {
            let caps = crate::ui::widgets::account_model_caps(a);
            if !model.matches(caps) {
                return false;
            }
        }
        if self.search_query.is_empty() {
            return true;
        }
        let q = &self.search_query;
        if a.email.to_lowercase().contains(q)
            || a.notes.to_lowercase().contains(q)
            || a.cli_alias.to_lowercase().contains(q)
        {
            return true;
        }
        if let Some(p) = self.proxy_for(a.bound_proxy_id.as_deref()) {
            if p.name.to_lowercase().contains(q)
                || p.effective_port().to_string().contains(q)
                || p.last_egress_ip
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(q)
            {
                return true;
            }
        }
        false
    }

    pub fn count_accounts_for(
        &self,
        starred_only: bool,
        status: AccountStatusFilter,
        model: AccountModelFilter,
        tier: AccountTierFilter,
    ) -> usize {
        self.accounts
            .iter()
            .filter(|a| self.account_matches_filters(a, starred_only, status, model, tier))
            .count()
    }

    pub fn account_sort_mode(&self) -> AccountSortMode {
        AccountSortMode::from_str(&self.settings.account_sort_mode)
    }

    pub fn account_sort_dir(&self) -> AccountSortDir {
        AccountSortDir::from_str(&self.settings.account_sort_dir)
    }

    fn persist_account_sort(&self) {
        self.send_cmd(BackendCmd::SetAccountSort {
            mode: self.account_sort_mode().as_str().to_string(),
            dir: self.account_sort_dir().as_str().to_string(),
            custom_order: crate::core::models::normalize_account_custom_order(
                &self.settings.account_custom_order,
            ),
        });
    }

    fn smart_sort_key(&self, acc: &AccountRecord) -> (u8, u8, u8, u8, String, String) {
        let active_email = self.active_keyring_email.as_deref();
        let is_active = active_email
            .map(|e| e.eq_ignore_ascii_case(&acc.email))
            .unwrap_or(false);
        let health_bucket = if is_active {
            0
        } else if self.is_account_healthy(acc) {
            1
        } else if acc.disabled {
            5
        } else if acc.quota.as_ref().is_some_and(|q| q.is_banned()) {
            4
        } else if acc.quota.as_ref().is_some_and(|q| q.has_ide_issue()) {
            3
        } else {
            2 // 无异常但未绑/出口离线
        };
        let starred_rank = if acc.starred { 0 } else { 1 };
        let caps = crate::ui::widgets::account_model_caps(acc);
        let model_rank = if caps.is_full_flagship() {
            0
        } else if caps.has_advanced() {
            1
        } else {
            2
        };
        let tier_rank = match acc.tier_label() {
            "ULTRA" => 0,
            "PRO" => 1,
            "FREE" => 2,
            _ => 3,
        };
        (
            health_bucket,
            starred_rank,
            model_rank,
            tier_rank,
            acc.email.to_ascii_lowercase(),
            acc.id.clone(),
        )
    }

    fn custom_order_positions(&self) -> std::collections::HashMap<&str, usize> {
        let mut map = std::collections::HashMap::with_capacity(self.settings.account_custom_order.len());
        for (idx, raw) in self.settings.account_custom_order.iter().enumerate() {
            let id = raw.trim();
            if !id.is_empty() {
                map.entry(id).or_insert(idx);
            }
        }
        map
    }

    fn materialized_custom_order(&self) -> Vec<String> {
        let positions = self.custom_order_positions();
        let mut all: Vec<&AccountRecord> = self.accounts.iter().collect();
        all.sort_by(|a, b| {
            let key_a = (
                positions.get(a.id.as_str()).copied().unwrap_or(usize::MAX),
                self.smart_sort_key(a),
            );
            let key_b = (
                positions.get(b.id.as_str()).copied().unwrap_or(usize::MAX),
                self.smart_sort_key(b),
            );
            key_a.cmp(&key_b)
        });
        all.into_iter().map(|a| a.id.clone()).collect()
    }

    pub fn set_account_sort_mode(&mut self, mode: AccountSortMode, cx: &mut Context<Self>) {
        self.settings.account_sort_mode = mode.as_str().to_string();
        self.persist_account_sort();
        cx.notify();
    }

    pub fn toggle_account_sort_dir(&mut self, cx: &mut Context<Self>) {
        self.settings.account_sort_dir = self.account_sort_dir().toggle().as_str().to_string();
        self.persist_account_sort();
        cx.notify();
    }

    pub fn reset_account_custom_order(&mut self, cx: &mut Context<Self>) {
        self.settings.account_custom_order.clear();
        self.settings.account_sort_mode = AccountSortMode::Smart.as_str().to_string();
        self.persist_account_sort();
        self.set_toast(ToastKind::Ok, "已清空自定义顺位，恢复智能排序");
        cx.notify();
    }

    /// 在自定义排序下按当前可见列表邻居交换位置（兼容筛选/搜索/收藏态），并持久化完整顺位。
    pub fn move_account_custom_order(
        &mut self,
        account_id: &str,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        if delta == 0 {
            return;
        }
        let visible_ids: Vec<String> = self
            .filtered_accounts()
            .into_iter()
            .map(|a| a.id.clone())
            .collect();
        let Some(vis_idx) = visible_ids.iter().position(|id| id == account_id) else {
            return;
        };
        let target_vis = vis_idx as isize + delta;
        if target_vis < 0 || (target_vis as usize) >= visible_ids.len() {
            return;
        }
        let neighbor_id = &visible_ids[target_vis as usize];
        let mut order = self.materialized_custom_order();
        let (Some(pos_a), Some(pos_b)) = (
            order.iter().position(|id| id == account_id),
            order.iter().position(|id| id == neighbor_id),
        ) else {
            return;
        };
        order.swap(pos_a, pos_b);
        self.settings.account_sort_mode = AccountSortMode::Custom.as_str().to_string();
        self.settings.account_custom_order = order;
        self.persist_account_sort();
        cx.notify();
    }

    /// 在自定义排序下将指定账号置顶至当前可见列表首位并持久化（兼容筛选/搜索/收藏态，与上下移保持一致口径）。
    /// 未筛选时等同于移至全局首位；筛选子集下仅移至首位可见账号之前，不跨越上方隐藏账号。
    pub fn move_account_custom_order_to_top(&mut self, account_id: &str, cx: &mut Context<Self>) {
        let visible_ids: Vec<String> = self
            .filtered_accounts()
            .into_iter()
            .map(|a| a.id.clone())
            .collect();
        let Some(vis_idx) = visible_ids.iter().position(|id| id == account_id) else {
            return;
        };
        if vis_idx == 0 {
            return;
        }
        let first_visible_id = &visible_ids[0];
        let mut order = self.materialized_custom_order();
        let (Some(pos), Some(target_pos)) = (
            order.iter().position(|id| id == account_id),
            order.iter().position(|id| id == first_visible_id),
        ) else {
            return;
        };
        if pos > target_pos {
            let id = order.remove(pos);
            order.insert(target_pos, id);
        }
        self.settings.account_sort_mode = AccountSortMode::Custom.as_str().to_string();
        self.settings.account_custom_order = order;
        self.persist_account_sort();
        cx.notify();
    }

    pub fn filtered_accounts(&self) -> Vec<&AccountRecord> {
        let mut list: Vec<&AccountRecord> = self
            .accounts
            .iter()
            .filter(|a| {
                self.account_matches_filters(
                    a,
                    self.account_starred_only,
                    self.account_status_filter,
                    self.account_model_filter,
                    self.account_tier_filter,
                )
            })
            .collect();

        let sort_mode = self.account_sort_mode();
        let sort_dir = self.account_sort_dir();
        match sort_mode {
            AccountSortMode::Smart => {
                // 智能排序：生效中置顶 -> 同状态分组内收藏优先 -> 满血模型/高等级优先 -> 邮箱字母序 -> ID 兜底
                list.sort_by(|a, b| self.smart_sort_key(a).cmp(&self.smart_sort_key(b)));
            }
            AccountSortMode::Custom => {
                // 自定义排序：严格遵守用户手动顺位，未在列表中（如新导入）的账号按智能排序稳定排在末尾
                let positions = self.custom_order_positions();
                list.sort_by(|a, b| {
                    let key_a = (
                        positions.get(a.id.as_str()).copied().unwrap_or(usize::MAX),
                        self.smart_sort_key(a),
                    );
                    let key_b = (
                        positions.get(b.id.as_str()).copied().unwrap_or(usize::MAX),
                        self.smart_sort_key(b),
                    );
                    key_a.cmp(&key_b)
                });
            }
            AccountSortMode::Reset5h | AccountSortMode::ResetWeekly => {
                // 按 5H / 周额刷新时间排序：缺失/空值/无法解析的账号永远排在末尾，不受升降序翻转影响
                let mut keyed: Vec<(&AccountRecord, Option<i64>, (u8, u8, u8, u8, String, String))> = list
                    .into_iter()
                    .map(|acc| {
                        let (weekly, five_h) = crate::ui::widgets::extract_w_5h_reset_info(acc);
                        let ts = match sort_mode {
                            AccountSortMode::Reset5h => five_h.map(|r| r.ts_ms),
                            AccountSortMode::ResetWeekly => weekly.map(|r| r.ts_ms),
                            _ => None,
                        };
                        (acc, ts, self.smart_sort_key(acc))
                    })
                    .collect();
                keyed.sort_by(|a, b| {
                    let cmp_ts = match (a.1, b.1) {
                        (Some(ta), Some(tb)) => match sort_dir {
                            AccountSortDir::Asc => ta.cmp(&tb),
                            AccountSortDir::Desc => tb.cmp(&ta),
                        },
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => std::cmp::Ordering::Equal,
                    };
                    cmp_ts.then_with(|| a.2.cmp(&b.2))
                });
                return keyed.into_iter().map(|(acc, _, _)| acc).collect();
            }
        }
        list
    }

    pub fn open_oauth_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first_free = self.available_free_proxies(None).first().map(|p| p.id.clone());
        let proxy_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("搜索代理：名称 / 地区 / IP / 端口")
        });
        let proxy_search_sub =
            cx.subscribe(&proxy_search_input, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let q = state.read(cx).value().trim().to_ascii_lowercase();
                    if let Some(ref mut m) = this.oauth_modal {
                        m.proxy_search_query = q;
                        cx.notify();
                    }
                }
            });
        let rt_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("粘贴 refresh_token (1//...) 或 JSON，无需填邮箱")
        });
        self.oauth_modal = Some(OAuthModalState {
            mode: AddAccountMode::OAuth,
            selected_proxy_id: first_free,
            proxy_search_input,
            proxy_search_query: String::new(),
            _proxy_search_sub: proxy_search_sub,
            rt_input,
            auth_url: None,
            local_port: None,
            status_text: "选择代理出口后，可选择浏览器 OAuth 登录或直接粘贴 Refresh Token 导入。".into(),
            in_progress: false,
            error: None,
        });
        cx.notify();
    }

    pub fn close_oauth_modal(&mut self, cx: &mut Context<Self>) {
        self.send_cmd(BackendCmd::CancelOAuth);
        self.oauth_modal = None;
        cx.notify();
    }

    pub fn start_oauth(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut m) = self.oauth_modal else {
            return;
        };
        let Some(pid) = m.selected_proxy_id.clone() else {
            m.error = Some("请先添加并选择一条可用代理出口".into());
            cx.notify();
            return;
        };
        m.in_progress = true;
        m.error = None;
        m.status_text = "正在启动本地桥接与 OAuth 回调监听...".into();
        self.send_cmd(BackendCmd::StartOAuth {
            proxy_id: pid,
            client_key: None,
        });
        cx.notify();
    }

    pub fn submit_rt_via_proxy(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut m) = self.oauth_modal else {
            return;
        };
        let Some(pid) = m.selected_proxy_id.clone() else {
            m.error = Some("请先选择此账号绑定的代理出口".into());
            cx.notify();
            return;
        };
        let raw_input = m.rt_input.read(cx).value().trim().to_string();
        if raw_input.is_empty() {
            m.error = Some("请粘贴 refresh_token (1//...) 或含 refresh_token 的 JSON".into());
            cx.notify();
            return;
        }
        m.in_progress = true;
        m.error = None;
        m.status_text = "正在经所选出口验证 refresh_token 并自动识别邮箱...".into();
        self.send_cmd(BackendCmd::ImportRefreshTokenViaProxy {
            proxy_id: pid,
            raw_input,
        });
        cx.notify();
    }

    pub fn is_ide_switch_armed(&self, account_id: &str) -> bool {
        self.ide_switch_confirm
            .as_ref()
            .is_some_and(|(id, at)| id == account_id && at.elapsed() < Duration::from_secs(5))
    }

    pub fn request_ide_switch_with_confirm(
        &mut self,
        account_id: String,
        cx: &mut Context<Self>,
    ) {
        if self.is_ide_switch_armed(&account_id) {
            self.ide_switch_confirm = None;
            self.trigger_switch(account_id, SwitchTarget::Classic, true, false, cx);
        } else {
            self.ide_switch_confirm = Some((account_id, Instant::now()));
            self.set_toast(
                ToastKind::Ok,
                "再次点击确认切换并重启 Antigravity（5 秒内有效）",
            );
            cx.notify();
        }
    }

    pub fn is_delete_proxy_armed(&self, proxy_id: &str) -> bool {
        self.delete_proxy_confirm
            .as_ref()
            .is_some_and(|(id, at)| id == proxy_id && at.elapsed() < Duration::from_secs(5))
    }

    pub fn request_delete_proxy_with_confirm(
        &mut self,
        proxy_id: String,
        cx: &mut Context<Self>,
    ) {
        if self.is_delete_proxy_armed(&proxy_id) {
            self.delete_proxy_confirm = None;
            self.send_cmd(BackendCmd::DeleteProxy(proxy_id));
            cx.notify();
        } else {
            self.delete_proxy_confirm = Some((proxy_id, Instant::now()));
            self.set_toast(ToastKind::Err, "再次点击确认删除该代理节点（5 秒内有效）");
            cx.notify();
        }
    }

    pub fn is_delete_account_armed(&self, account_id: &str) -> bool {
        self.delete_account_confirm
            .as_ref()
            .is_some_and(|(id, at)| id == account_id && at.elapsed() < Duration::from_secs(5))
    }

    pub fn open_account_manage_modal(
        &mut self,
        account_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(acc) = self.accounts.iter().find(|a| a.id == account_id) else {
            return;
        };
        let notes_val = acc.notes.clone();
        let cli_alias_val = acc.cli_alias.clone();
        let profile_val = acc.browser_profile_dir.clone().unwrap_or_default();
        let notes_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("如：主力自续 / 2027-06到期")
                .default_value(notes_val)
        });
        let cli_alias_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("如：a、b、1（生成 agyr-a）")
                .default_value(cli_alias_val)
        });
        let profile_dir_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("留空则首次打开自动创建独立 Profile")
                .default_value(profile_val)
        });
        let proxy_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("搜索代理：名称 / 地区 / IP / 端口")
        });
        let proxy_search_sub =
            cx.subscribe(&proxy_search_input, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let q = state.read(cx).value().trim().to_ascii_lowercase();
                    if let Some(ref mut m) = this.account_manage_modal {
                        m.proxy_search_query = q;
                        cx.notify();
                    }
                }
            });
        self.ban_probe_confirm_account_id = None;
        self.weekly_anchor_confirm_account_id = None;
        self.delete_account_confirm = None;
        self.account_manage_modal = Some(AccountManageModalState {
            account_id,
            notes_input,
            cli_alias_input,
            profile_dir_input,
            proxy_search_input,
            proxy_search_query: String::new(),
            _proxy_search_sub: proxy_search_sub,
        });
        cx.notify();
    }

    pub fn close_account_manage_modal(&mut self, cx: &mut Context<Self>) {
        self.account_manage_modal = None;
        self.ban_probe_confirm_account_id = None;
        self.weekly_anchor_confirm_account_id = None;
        self.delete_account_confirm = None;
        cx.notify();
    }

    pub fn open_relay_order_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // 仅保留库内现存账号的草稿顺位
        let draft_order: Vec<String> = self
            .settings
            .auto_switch_order
            .iter()
            .filter(|id| self.accounts.iter().any(|a| &a.id == *id))
            .cloned()
            .collect();
        let fallback_pool = self.settings.auto_switch_fallback_pool;
        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("按邮箱 / 别名 / 节点 / IP 筛选")
        });
        let sub = cx.subscribe(&search_input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let q = state.read(cx).value().trim().to_ascii_lowercase();
                if let Some(ref mut m) = this.relay_order_modal {
                    m.search_query = q;
                    cx.notify();
                }
            }
        });
        self.relay_order_modal = Some(RelayOrderModalState {
            draft_order,
            fallback_pool,
            search_input,
            search_query: String::new(),
            tier_filter: "all".into(),
            model_filter: AccountModelFilter::Advanced,
            model_menu_open: false,
            _search_sub: sub,
        });
        cx.notify();
    }

    pub fn open_onboarding_modal(&mut self, cx: &mut Context<Self>) {
        let has_agy_cli = self.detected_agy_cli.is_some();
        let default_local_hop = if !self.settings.default_local_hop.trim().is_empty() {
            self.settings.default_local_hop.trim().to_string()
        } else {
            self.detected_local_hops
                .first()
                .map(|c| c.addr.clone())
                .unwrap_or_default()
        };
        let has_unimported_keyring = self.active_keyring_email.as_deref().is_some_and(|em| {
            !self
                .accounts
                .iter()
                .any(|a| a.email.eq_ignore_ascii_case(em))
        });
        let should_create_local_proxy =
            self.proxies.is_empty() && !default_local_hop.trim().is_empty();
        self.onboarding_modal = Some(OnboardingModalState {
            default_local_hop,
            hop_input_synced: false,
            create_local_proxy: should_create_local_proxy,
            install_shortcut: true,
            enable_autostart: true,
            install_cli_shims: has_agy_cli,
            enable_cli_statusline: has_agy_cli,
            capture_keyring: has_unimported_keyring,
        });
        cx.notify();
    }

    pub fn close_onboarding_modal(&mut self, mark_skipped: bool, cx: &mut Context<Self>) {
        self.onboarding_modal = None;
        self.onboarding_auto_prompted = true;
        if mark_skipped && !self.settings.onboarding_completed {
            self.settings.onboarding_completed = true;
            self.send_cmd(BackendCmd::SkipOnboarding);
        }
        cx.notify();
    }

    pub fn submit_onboarding_modal(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.onboarding_modal.take() else {
            return;
        };
        let normalized_hop = crate::bridge::normalize_local_hop_input(&m.default_local_hop);
        self.onboarding_auto_prompted = true;
        self.settings.onboarding_completed = true;
        self.settings.default_local_hop = normalized_hop.clone();
        self.send_cmd(BackendCmd::CompleteOnboarding(
            crate::daemon::OnboardingOptions {
                default_local_hop: normalized_hop,
                create_local_proxy: m.create_local_proxy,
                install_shortcut: m.install_shortcut,
                enable_autostart: m.enable_autostart,
                install_cli_shims: m.install_cli_shims,
                enable_cli_statusline: m.enable_cli_statusline,
                capture_keyring: m.capture_keyring,
            },
        ));
        cx.notify();
    }

    pub fn close_relay_order_modal(&mut self, cx: &mut Context<Self>) {
        self.relay_order_modal = None;
        cx.notify();
    }

    /// 点击账号即编号：未选则追加至队尾（1 -> 2 -> 3），已选则移出并自动重排后续序号。
    pub fn toggle_relay_order_account(&mut self, account_id: String, cx: &mut Context<Self>) {
        if let Some(ref mut m) = self.relay_order_modal {
            if let Some(pos) = m.draft_order.iter().position(|id| id == &account_id) {
                m.draft_order.remove(pos);
            } else {
                m.draft_order.push(account_id);
            }
            cx.notify();
        }
    }

    /// 在上层顺位轨道中左移/右移指定账号。
    pub fn move_relay_order_account(
        &mut self,
        account_id: String,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref mut m) = self.relay_order_modal {
            if let Some(idx) = m.draft_order.iter().position(|id| id == &account_id) {
                let next = idx as isize + delta;
                if next >= 0 && (next as usize) < m.draft_order.len() {
                    m.draft_order.swap(idx, next as usize);
                    cx.notify();
                }
            }
        }
    }

    /// 一键智能编排：自动精选当前筛选范围内健康、拥有高级模型（G4 旗舰 / Claude）的 Pro / Ultra 账号，
    /// 并按出口 IP 最大冷却间距交错排布，避免相邻（含首尾回环）同 IP 快速切号。
    pub fn smart_arrange_relay_draft(&mut self, cx: &mut Context<Self>) {
        let Some((tier_f, model_f)) = self
            .relay_order_modal
            .as_ref()
            .map(|m| (m.tier_filter.clone(), m.model_filter))
        else {
            return;
        };
        let effective_model = if model_f == AccountModelFilter::All {
            AccountModelFilter::Advanced
        } else {
            model_f
        };
        let eligible: Vec<&AccountRecord> = self
            .accounts
            .iter()
            .filter(|acc| {
                if !self.is_account_healthy(acc) {
                    return false;
                }
                if tier_f == "all" {
                    if !matches!(acc.tier_label(), "ULTRA" | "PRO") {
                        return false;
                    }
                } else if !acc.tier_label().eq_ignore_ascii_case(&tier_f) {
                    return false;
                }
                let caps = crate::ui::widgets::account_model_caps(acc);
                effective_model.matches(caps)
            })
            .collect();

        if eligible.is_empty() {
            self.set_toast(
                ToastKind::Err,
                "当前筛选下没有健康且含高级模型的 Pro / Ultra 账号可智能编排",
            );
            cx.notify();
            return;
        }

        let arranged =
            crate::ui::widgets::smart_arrange_relay_order(&eligible, &self.proxies);
        let report =
            crate::ui::widgets::analyze_relay_ip_collisions(&arranged, &self.accounts, &self.proxies);
        let total = arranged.len();
        if let Some(ref mut m) = self.relay_order_modal {
            m.draft_order = arranged;
            m.model_menu_open = false;
        }
        let collisions = report.total_collisions();
        self.set_toast(
            ToastKind::Ok,
            if collisions == 0 {
                format!("已智能编排 {total} 个高配账号，相邻同 IP 冲突 0 处")
            } else {
                format!(
                    "已智能编排 {total} 个高配账号（受限于单 IP 绑定集中度，剩余 {collisions} 处相邻同 IP）"
                )
            },
        );
        cx.notify();
    }

    /// 仅对当前已选顺位执行防同 IP 交错重排（不增删已选账号）。
    pub fn deconflict_relay_draft_ips(&mut self, cx: &mut Context<Self>) {
        let Some(current_ids) = self
            .relay_order_modal
            .as_ref()
            .map(|m| m.draft_order.clone())
        else {
            return;
        };
        if current_ids.len() < 2 {
            return;
        }
        let selected: Vec<&AccountRecord> = current_ids
            .iter()
            .filter_map(|id| self.accounts.iter().find(|a| &a.id == id))
            .collect();
        let arranged =
            crate::ui::widgets::smart_arrange_relay_order(&selected, &self.proxies);
        let report =
            crate::ui::widgets::analyze_relay_ip_collisions(&arranged, &self.accounts, &self.proxies);
        if let Some(ref mut m) = self.relay_order_modal {
            m.draft_order = arranged;
            m.model_menu_open = false;
        }
        let collisions = report.total_collisions();
        self.set_toast(
            ToastKind::Ok,
            if collisions == 0 {
                "已按出口 IP 交错重排当前队列，相邻同 IP 冲突已清零".into()
            } else {
                format!("已尽量错开出口 IP（当前单 IP 占比过高，剩余 {collisions} 处相邻同 IP）")
            },
        );
        cx.notify();
    }

    pub fn save_relay_order_modal(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.relay_order_modal.take() else {
            return;
        };
        let count = m.draft_order.len();
        self.settings.auto_switch_order = m.draft_order;
        self.settings.auto_switch_fallback_pool = m.fallback_pool;
        self.send_cmd(BackendCmd::SaveSettings(self.settings.clone()));
        self.set_toast(
            ToastKind::Ok,
            if count > 0 {
                format!("已保存顺位编排（共 {count} 个常用号，总览与 agyr next 已同步）")
            } else {
                "已清空自定义编排，恢复智能评分接力".into()
            },
        );
        cx.notify();
    }

    pub fn request_delete_account_with_confirm(
        &mut self,
        account_id: String,
        cx: &mut Context<Self>,
    ) {
        if self.is_delete_account_armed(&account_id) {
            self.delete_account_confirm = None;
            self.account_manage_modal = None;
            self.send_cmd(BackendCmd::DeleteAccount(account_id));
            cx.notify();
        } else {
            self.delete_account_confirm = Some((account_id, Instant::now()));
            self.set_toast(ToastKind::Err, "再次点击确认移除该账号记录（5 秒内有效）");
            cx.notify();
        }
    }

    pub fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_query.clear();
        self.search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    pub fn switch_tab(&mut self, tab: NavTab, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(tab, NavTab::Events | NavTab::Settings) {
            self.last_main_tab = tab;
        }
        if matches!(tab, NavTab::Proxies | NavTab::Routing) {
            self.last_network_tab = tab;
        }
        if matches!(tab, NavTab::IdeEnhance | NavTab::Cli) {
            self.last_client_tab = tab;
        }
        if matches!(tab, NavTab::Acp | NavTab::Mcp | NavTab::GeminiBridge) {
            self.last_protocol_tab = tab;
        }
        if self.tab != tab {
            self.tab = tab;
            self.account_filter_menu = None;
            self.proxy_filter_menu_open = false;
            self.open_card_menu = None;
            self.inline_note_editor = None;
            if !self.search_query.is_empty() {
                self.search_query.clear();
                self.search_input
                    .update(cx, |state, cx| state.set_value("", window, cx));
            }
            if matches!(tab, NavTab::Settings | NavTab::IdeEnhance | NavTab::Cli) {
                self.settings_form = Self::build_settings_form(&self.settings, window, cx);
                self.settings_form_initialized = true;
            }
            if tab == NavTab::Events {
                self.send_cmd(BackendCmd::RefreshLiveTelemetry);
            }
            cx.notify();
        }
    }

    pub fn dismiss_top_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        if self.onboarding_modal.is_some() {
            self.close_onboarding_modal(true, cx);
            return true;
        }
        if let Some(ref mut m) = self.relay_order_modal {
            if m.model_menu_open {
                m.model_menu_open = false;
                cx.notify();
                return true;
            }
            self.close_relay_order_modal(cx);
            return true;
        }
        if self.oauth_modal.is_some() {
            self.close_oauth_modal(cx);
            return true;
        }
        if self.import_modal.is_some() {
            self.import_modal = None;
            cx.notify();
            return true;
        }
        if self.export_modal.is_some() {
            self.close_export_modal(cx);
            return true;
        }
        if self.proxy_modal.is_some() {
            self.proxy_modal = None;
            cx.notify();
            return true;
        }
        if self.account_manage_modal.is_some() {
            self.close_account_manage_modal(cx);
            return true;
        }
        if self.inline_note_editor.is_some() {
            self.inline_note_editor = None;
            cx.notify();
            return true;
        }
        if self.open_card_menu.is_some() {
            self.open_card_menu = None;
            cx.notify();
            return true;
        }
        if self.account_filter_menu.is_some() || self.proxy_filter_menu_open {
            self.account_filter_menu = None;
            self.proxy_filter_menu_open = false;
            cx.notify();
            return true;
        }
        if self.ide_switch_confirm.is_some()
            || self.delete_proxy_confirm.is_some()
            || self.delete_account_confirm.is_some()
            || self.weekly_anchor_confirm_run
            || self.weekly_anchor_confirm_account_id.is_some()
            || self.ban_probe_confirm_account_id.is_some()
        {
            self.weekly_anchor_confirm_run = false;
            self.weekly_anchor_confirm_account_id = None;
            self.ban_probe_confirm_account_id = None;
            self.ide_switch_confirm = None;
            self.delete_proxy_confirm = None;
            self.delete_account_confirm = None;
            cx.notify();
            return true;
        }
        if self.toast.is_some() {
            self.toast = None;
            cx.notify();
            return true;
        }
        false
    }

    pub fn open_import_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("如 ~/.cockpit_tools/accounts、导出的备份 JSON 或文本文件路径")
        });
        let paste_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("粘贴 Cockpit Tools 导出的 JSON（单平台/备份包）或 email----...----1//rt 文本")
        });
        self.import_modal = Some(ImportModalState {
            path_input,
            paste_input,
            error: None,
        });
        cx.notify();
    }

    pub fn set_import_quick_path(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ref mut im) = self.import_modal {
            im.path_input = cx.new(|cx| InputState::new(window, cx).default_value(path.to_string()));
            im.error = None;
            cx.notify();
        }
    }

    pub fn set_proxy_batch_quick_path(
        &mut self,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref mut pm) = self.proxy_modal {
            pm.batch_text = cx.new(|cx| InputState::new(window, cx).default_value(path.to_string()));
            pm.error = None;
            cx.notify();
        }
    }

    pub fn open_proxy_modal(
        &mut self,
        editing: Option<&ProxyNode>,
        batch_mode: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::bridge::upstream::{UpstreamScheme, parse_upstream_url};

        let next_port = if let Some(n) = editing {
            n.local_port
        } else {
            let used: HashSet<u16> = self.proxies.iter().map(|p| p.local_port).collect();
            (BRIDGE_PORT_MIN..=BRIDGE_PORT_MAX)
                .find(|p| !used.contains(p))
                .unwrap_or(BRIDGE_PORT_MIN)
        };
        let default_hop = editing
            .and_then(|n| n.local_hop.clone())
            .unwrap_or_else(|| self.settings.default_local_hop.clone());
        let parsed_existing = editing.and_then(|n| parse_upstream_url(&n.upstream_url).ok());

        let smart_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("粘贴 socks://base64@...#名称、socks5://... 或 host:port:user:pass 自动拆填")
        });
        let _smart_sub = cx.subscribe_in(
            &smart_input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let raw = state.read(cx).value().to_string();
                    this.apply_smart_proxy_text(&raw, false, window, cx);
                }
            },
        );
        let host = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("IPv4 / IPv6 / 域名")
                .default_value(
                    parsed_existing
                        .as_ref()
                        .map(|p| p.host.clone())
                        .unwrap_or_default(),
                )
        });
        let port = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("12324")
                .default_value(
                    parsed_existing
                        .as_ref()
                        .map(|p| p.port.to_string())
                        .unwrap_or_default(),
                )
        });
        let username = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("可选用户名")
                .default_value(
                    parsed_existing
                        .as_ref()
                        .and_then(|p| p.username.clone())
                        .unwrap_or_default(),
                )
        });
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("可选密码")
                .default_value(
                    parsed_existing
                        .as_ref()
                        .and_then(|p| p.password.clone())
                        .unwrap_or_default(),
                )
        });
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("如 us-home-v4（留空自动取主机）")
                .default_value(editing.map(|n| n.name.clone()).unwrap_or_default())
        });
        let local_port = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("10900")
                .default_value(next_port.to_string())
        });
        let external_port = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("可选：关联本机 108XX 端口")
                .default_value(
                    editing
                        .and_then(|n| n.external_port)
                        .map(|p| p.to_string())
                        .unwrap_or_default(),
                )
        });
        let local_hop = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("127.0.0.1:10808（留空直连）")
                .default_value(default_hop)
        });
        let nature = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("如 US 家宽 v6 / DE 机房 v4")
                .default_value(editing.map(|n| n.nature.clone()).unwrap_or_default())
        });
        let batch_text = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(r"粘贴 socks://base64@...#名称、socks5://...、host:port:user:pass 或 JSON 路径")
        });
        self.proxy_modal = Some(ProxyModalState {
            editing_id: editing.map(|n| n.id.clone()),
            smart_input,
            smart_hint: None,
            auto_filled_name: None,
            scheme: parsed_existing
                .as_ref()
                .map(|p| p.scheme)
                .unwrap_or(UpstreamScheme::Socks5),
            host,
            port,
            username,
            password,
            name,
            local_port,
            external_port,
            local_hop,
            nature,
            batch_text,
            batch_mode,
            bridge_mode: editing.map(|n| n.bridge_mode).unwrap_or(BridgeMode::Managed),
            prefer_ipv6_local_dns: editing.is_some_and(|n| n.prefer_ipv6_local_dns),
            error: None,
            _smart_sub,
        });
        cx.notify();
    }

    /// 识别粘贴的任意代理字符串（含 v2ray Base64 `socks://b64@host:port#remark`），实时自动拆填到表单各栏。
    pub fn apply_smart_proxy_text(
        &mut self,
        raw: &str,
        sync_smart_input: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trimmed = raw.trim();
        let Some(ref mut modal) = self.proxy_modal else {
            return;
        };
        if sync_smart_input {
            let v = trimmed.to_string();
            modal
                .smart_input
                .update(cx, |s, cx| s.set_value(v, window, cx));
        }
        if trimmed.is_empty() {
            modal.smart_hint = None;
            cx.notify();
            return;
        }
        match crate::bridge::upstream::parse_upstream_url(trimmed) {
            Ok(parsed) => {
                modal.scheme = parsed.scheme;
                let h = parsed.host.clone();
                let p = parsed.port.to_string();
                let u = parsed.username.clone().unwrap_or_default();
                let pw = parsed.password.clone().unwrap_or_default();
                modal.host.update(cx, |s, cx| s.set_value(h, window, cx));
                modal.port.update(cx, |s, cx| s.set_value(p, window, cx));
                modal
                    .username
                    .update(cx, |s, cx| s.set_value(u, window, cx));
                modal
                    .password
                    .update(cx, |s, cx| s.set_value(pw, window, cx));

                if let Some(ref rem) = parsed.remark {
                    let cur_name = modal.name.read(cx).value().trim().to_string();
                    let can_replace = cur_name.is_empty()
                        || modal
                            .auto_filled_name
                            .as_deref()
                            .is_some_and(|prev| prev == cur_name);
                    if can_replace {
                        let r = rem.clone();
                        modal
                            .name
                            .update(cx, |s, cx| s.set_value(r.clone(), window, cx));
                        modal.auto_filled_name = Some(r);
                    }
                }

                let mut summary = format!(
                    "已识别 {} · {}:{}",
                    parsed.scheme.label(),
                    parsed.host,
                    parsed.port
                );
                if parsed.is_ipv6() {
                    summary.push_str(" (IPv6)");
                }
                if let Some(ref u) = parsed.username {
                    summary.push_str(&format!(" · 鉴权 {u}"));
                }
                if let Some(ref r) = parsed.remark {
                    summary.push_str(&format!(" · 名称 {r}"));
                }
                modal.smart_hint = Some((true, summary));
                modal.error = None;
            }
            Err(_) => {
                modal.smart_hint = Some((
                    false,
                    "暂未匹配完整代理格式（支持 socks://base64@...#名、socks5://...、host:port:user:pass）"
                        .into(),
                ));
            }
        }
        cx.notify();
    }

    pub fn paste_smart_proxy_from_clipboard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            self.set_toast(ToastKind::Err, "剪贴板为空或不包含文本");
            cx.notify();
            return;
        };
        if self.proxy_modal.as_ref().is_some_and(|m| m.batch_mode) {
            if let Some(ref mut pm) = self.proxy_modal {
                pm.batch_text
                    .update(cx, |s, cx| s.set_value(text, window, cx));
                pm.error = None;
            }
            cx.notify();
            return;
        }
        self.apply_smart_proxy_text(&text, true, window, cx);
    }

    pub fn submit_proxy_modal(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut modal) = self.proxy_modal else {
            return;
        };
        if modal.batch_mode {
            let raw = modal.batch_text.read(cx).value().trim().to_string();
            if raw.is_empty() {
                modal.error = Some("请填写 registry.json / relays.json 路径或代理文本".into());
                cx.notify();
                return;
            }
            let content = if PathBuf::from(&raw).is_file() {
                match std::fs::read_to_string(&raw) {
                    Ok(s) => s,
                    Err(e) => {
                        modal.error = Some(format!("读取文件失败: {e}"));
                        cx.notify();
                        return;
                    }
                }
            } else {
                raw
            };
            self.proxy_modal = None;
            self.send_cmd(BackendCmd::ImportProxiesText(content));
            cx.notify();
            return;
        }

        let mut name = modal.name.read(cx).value().trim().to_string();
        let port_str = modal.local_port.read(cx).value().trim().to_string();
        let ext_str = modal.external_port.read(cx).value().trim().to_string();
        let host_raw = modal.host.read(cx).value().trim().to_string();
        let upstream_port_str = modal.port.read(cx).value().trim().to_string();
        let user_raw = modal.username.read(cx).value().trim().to_string();
        let pass_raw = modal.password.read(cx).value().trim().to_string();
        let hop = modal.local_hop.read(cx).value().trim().to_string();
        let nature = modal.nature.read(cx).value().trim().to_string();

        let Ok(local_port) = port_str.parse::<u16>() else {
            modal.error = Some("内置监听端口必须是有效数字 (10900-10999)".into());
            cx.notify();
            return;
        };
        let external_port = if ext_str.is_empty() {
            None
        } else {
            match ext_str.parse::<u16>() {
                Ok(p) => Some(p),
                Err(_) => {
                    modal.error = Some("关联的外部 108XX 端口必须是有效数字".into());
                    cx.notify();
                    return;
                }
            }
        };

        let upstream = if modal.bridge_mode == BridgeMode::External {
            if external_port.is_none() {
                modal.error = Some("选择「复用已有端口」模式时请填写对应的本机代理端口号".into());
                cx.notify();
                return;
            }
            if name.is_empty() {
                name = format!("local-{}", external_port.unwrap());
            }
            format!("socks5://127.0.0.1:{}", external_port.unwrap())
        } else {
            // 托管模式：若用户把完整代理串直接贴进了「主机」框，也自动兜底解析
            let built = if host_raw.contains("://")
                || host_raw.contains('@')
                || (upstream_port_str.is_empty() && host_raw.contains(':'))
            {
                match crate::bridge::upstream::parse_upstream_url(&host_raw) {
                    Ok(p) => p,
                    Err(e) => {
                        modal.error = Some(format!("代理地址解析失败: {e}"));
                        cx.notify();
                        return;
                    }
                }
            } else {
                let clean_host = host_raw
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .trim()
                    .to_string();
                if clean_host.is_empty() {
                    modal.error = Some("请填写上游代理主机，或在顶部「智能识别」粘贴代理链接".into());
                    cx.notify();
                    return;
                }
                let Ok(up_port) = upstream_port_str.parse::<u16>() else {
                    modal.error = Some("上游代理端口必须是有效数字 (1-65535)".into());
                    cx.notify();
                    return;
                };
                crate::bridge::upstream::ParsedUpstream {
                    scheme: modal.scheme,
                    host: clean_host,
                    port: up_port,
                    username: (!user_raw.is_empty()).then_some(user_raw),
                    password: (!pass_raw.is_empty()).then_some(pass_raw),
                    remark: None,
                }
            };
            if name.is_empty() {
                name = built
                    .remark
                    .clone()
                    .unwrap_or_else(|| format!("{}:{}", built.host, built.port));
            }
            built.to_canonical_url()
        };

        let existing = modal
            .editing_id
            .as_deref()
            .and_then(|id| self.proxies.iter().find(|p| p.id == id))
            .cloned();

        let node = ProxyNode {
            id: existing
                .as_ref()
                .map(|p| p.id.clone())
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            name,
            local_port,
            upstream_url: upstream,
            local_hop: if hop.is_empty() { None } else { Some(hop) },
            prefer_ipv6_local_dns: modal.prefer_ipv6_local_dns,
            nature,
            enabled: existing.as_ref().map(|p| p.enabled).unwrap_or(true),
            bridge_mode: modal.bridge_mode,
            external_port,
            country_code: existing.as_ref().and_then(|p| p.country_code.clone()),
            isp: existing.as_ref().and_then(|p| p.isp.clone()),
            external_relay: existing.as_ref().and_then(|p| p.external_relay.clone()),
            source: existing
                .as_ref()
                .map(|p| p.source.clone())
                .unwrap_or_else(|| "manual".into()),
            last_egress_ip: existing.as_ref().and_then(|p| p.last_egress_ip.clone()),
            last_latency_ms: existing.as_ref().and_then(|p| p.last_latency_ms),
            hk_redirected: existing.as_ref().and_then(|p| p.hk_redirected),
            last_checked_at: existing.as_ref().and_then(|p| p.last_checked_at),
            last_error: existing.as_ref().and_then(|p| p.last_error.clone()),
            notes: existing.map(|p| p.notes).unwrap_or_default(),
        };
        self.proxy_modal = None;
        self.send_cmd(BackendCmd::UpsertProxy(node));
        cx.notify();
    }

    pub fn submit_settings(&mut self, cx: &mut Context<Self>) {
        let mut next = self.settings.clone();
        next.default_local_hop = self
            .settings_form
            .default_local_hop
            .read(cx)
            .value()
            .trim()
            .to_string();
        next.browser_registry_path = self
            .settings_form
            .browser_registry_path
            .read(cx)
            .value()
            .trim()
            .to_string();
        next.hub_version = self
            .settings_form
            .hub_version
            .read(cx)
            .value()
            .trim()
            .to_string();
        next.hub_cl = self
            .settings_form
            .hub_cl
            .read(cx)
            .value()
            .trim()
            .to_string();
        next.agy_executable = self
            .settings_form
            .agy_executable
            .read(cx)
            .value()
            .trim()
            .to_string();
        next.antigravity_classic_executable = self
            .settings_form
            .antigravity_classic_executable
            .read(cx)
            .value()
            .trim()
            .to_string();
        next.antigravity_ide_executable = self
            .settings_form
            .antigravity_ide_executable
            .read(cx)
            .value()
            .trim()
            .to_string();
        next.camoufox_executable = self
            .settings_form
            .camoufox_executable
            .read(cx)
            .value()
            .trim()
            .to_string();
        next.browser_profiles_dir = self
            .settings_form
            .browser_profiles_dir
            .read(cx)
            .value()
            .trim()
            .to_string();
        next.default_workspace_dir = self
            .settings_form
            .default_workspace_dir
            .read(cx)
            .value()
            .trim()
            .to_string();
        if let Ok(cd) = self
            .settings_form
            .switch_cooldown_minutes
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
        {
            next.switch_cooldown_minutes = cd;
        }
        if let Ok(rp) = self
            .settings_form
            .ide_router_port
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
        {
            if rp > 0 {
                next.ide_router_port = rp;
            }
        }
        if let Ok(acs) = self
            .settings_form
            .auto_switch_cooldown_secs
            .read(cx)
            .value()
            .trim()
            .parse::<u64>()
        {
            next.auto_switch_cooldown_secs = acs.max(30);
        }
        self.settings = next.clone();
        self.send_cmd(BackendCmd::SaveSettings(next));
        cx.notify();
    }

    pub fn add_custom_route_rule(
        &mut self,
        target: RouteRuleTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let domain = normalize_custom_domain(&self.rule_domain_draft);
        if domain.is_empty() {
            self.set_toast(ToastKind::Err, "请先输入有效域名（如 aliyun.com / github.com）");
            cx.notify();
            return;
        }
        if target != RouteRuleTarget::Account && is_core_protected_domain(&domain) {
            self.set_toast(
                ToastKind::Err,
                format!("{domain} 属于 Google 核心受保护域，仅允许走账号出口"),
            );
            cx.notify();
            return;
        }
        // 先从全部规则桶去重移除，避免同一域名同时存在于多栏造成冲突
        self.settings.ide_split_extra_account_domains =
            remove_domain_rule(&self.settings.ide_split_extra_account_domains, &domain);
        self.settings.ide_split_hop_domains =
            remove_domain_rule(&self.settings.ide_split_hop_domains, &domain);
        self.settings.ide_split_direct_domains =
            remove_domain_rule(&self.settings.ide_split_direct_domains, &domain);
        self.settings.ide_split_bypass_domains =
            remove_domain_rule(&self.settings.ide_split_bypass_domains, &domain);

        let target_label = match target {
            RouteRuleTarget::Account => {
                self.settings.ide_split_extra_account_domains =
                    add_domain_rule(&self.settings.ide_split_extra_account_domains, &domain);
                "账号出口"
            }
            RouteRuleTarget::Hop => {
                self.settings.ide_split_hop_domains =
                    add_domain_rule(&self.settings.ide_split_hop_domains, &domain);
                "前置代理"
            }
            RouteRuleTarget::Direct => {
                self.settings.ide_split_direct_domains =
                    add_domain_rule(&self.settings.ide_split_direct_domains, &domain);
                "本机直连"
            }
        };
        let suffix = if self.settings.ide_route_mode.eq_ignore_ascii_case("global") {
            "（已保存，切回智能分流后生效）"
        } else {
            ""
        };
        self.set_toast(
            ToastKind::Ok,
            format!("已将 {domain} 加入「{target_label}」规则{suffix}"),
        );
        self.rule_domain_draft.clear();
        self.rule_domain_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.send_cmd(BackendCmd::SaveSettings(self.settings.clone()));
        cx.notify();
    }

    pub fn remove_custom_route_rule(
        &mut self,
        target: RouteRuleTarget,
        domain: &str,
        cx: &mut Context<Self>,
    ) {
        match target {
            RouteRuleTarget::Account => {
                self.settings.ide_split_extra_account_domains =
                    remove_domain_rule(&self.settings.ide_split_extra_account_domains, domain);
            }
            RouteRuleTarget::Hop => {
                self.settings.ide_split_hop_domains =
                    remove_domain_rule(&self.settings.ide_split_hop_domains, domain);
                self.settings.ide_split_bypass_domains =
                    remove_domain_rule(&self.settings.ide_split_bypass_domains, domain);
            }
            RouteRuleTarget::Direct => {
                self.settings.ide_split_direct_domains =
                    remove_domain_rule(&self.settings.ide_split_direct_domains, domain);
                self.settings.ide_split_bypass_domains =
                    remove_domain_rule(&self.settings.ide_split_bypass_domains, domain);
            }
        }
        self.set_toast(ToastKind::Ok, format!("已移除自定义规则 {domain}"));
        self.send_cmd(BackendCmd::SaveSettings(self.settings.clone()));
        cx.notify();
    }

    pub fn trigger_switch(
        &mut self,
        account_id: String,
        target: SwitchTarget,
        launch: bool,
        agy_continue: bool,
        cx: &mut Context<Self>,
    ) {
        self.switching_account = Some(account_id.clone());
        self.send_cmd(BackendCmd::SwitchAccount {
            account_id,
            opts: SwitchOptions {
                target,
                launch_after_switch: launch,
                agy_continue,
                force_if_agy_running: true,
            },
        });
        cx.notify();
    }

    pub fn trigger_refresh_quota(&mut self, account_id: String, cx: &mut Context<Self>) {
        self.refreshing_accounts.insert(account_id.clone());
        self.send_cmd(BackendCmd::RefreshSingleQuota(account_id));
        cx.notify();
    }

    pub fn trigger_probe_proxy(&mut self, proxy_id: String, cx: &mut Context<Self>) {
        self.probing_proxies.insert(proxy_id.clone());
        self.send_cmd(BackendCmd::ProbeProxy(proxy_id));
        cx.notify();
    }

    pub fn open_oauth_url_in_browser(&mut self, cx: &mut Context<Self>) {
        if let Some(ref m) = self.oauth_modal {
            if let Some(ref u) = m.auth_url {
                if let Err(e) = open_url_in_browser(u) {
                    self.set_toast(ToastKind::Err, e.to_string());
                    cx.notify();
                }
            }
        }
    }

    pub fn open_oauth_url_in_camoufox(&mut self, cx: &mut Context<Self>) {
        let Some(ref m) = self.oauth_modal else {
            return;
        };
        let (Some(proxy_id), Some(auth_url)) = (m.selected_proxy_id.clone(), m.auth_url.clone())
        else {
            return;
        };
        let local_port = m.local_port.unwrap_or(0);
        self.send_cmd(BackendCmd::OpenOAuthInBrowser {
            proxy_id,
            local_port,
            auth_url,
        });
        cx.notify();
    }

    pub fn trigger_open_account_browser(
        &mut self,
        account_id: String,
        url: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.send_cmd(BackendCmd::OpenAccountBrowser { account_id, url });
        cx.notify();
    }

    pub fn trigger_verify_account_in_browser(
        &mut self,
        account_id: String,
        cx: &mut Context<Self>,
    ) {
        self.refreshing_accounts.insert(account_id.clone());
        self.send_cmd(BackendCmd::VerifyAccountInBrowser(account_id));
        cx.notify();
    }

    pub fn trigger_change_region_in_browser(
        &mut self,
        account_id: String,
        cx: &mut Context<Self>,
    ) {
        self.trigger_open_account_browser(
            account_id,
            Some(crate::core::browser::COUNTRY_ASSOCIATION_URL.into()),
            cx,
        );
    }

    /// 乐观切换账号收藏（星标）状态并持久化至 SQLite。
    pub fn toggle_account_starred(&mut self, account_id: String, cx: &mut Context<Self>) {
        let mut next = None;
        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            acc.starred = !acc.starred;
            next = Some(acc.starred);
        }
        if let Some(starred) = next {
            self.send_cmd(BackendCmd::ToggleAccountStarred {
                account_id,
                starred,
            });
            cx.notify();
        }
    }

    /// 轻量同步「固定刷新周额」设置至后台 SQLite（不触发路由重载或 CLI shim 重写）。
    pub fn push_weekly_anchor_settings(&mut self, cx: &mut Context<Self>) {
        self.weekly_anchor_confirm_run = false;
        self.send_cmd(BackendCmd::UpdateWeeklyAnchorSettings {
            enabled: self.settings.weekly_anchor_enabled,
            mode: self.settings.weekly_anchor_mode.clone(),
            weekday: self.settings.weekly_anchor_weekday,
            time: self.settings.weekly_anchor_time.clone(),
            scope: self.settings.weekly_anchor_scope.clone(),
            include_3p: self.settings.weekly_anchor_include_3p,
        });
        cx.notify();
    }

    pub fn open_export_single_modal(&mut self, account_id: String, cx: &mut Context<Self>) {
        let Some(acc) = self.accounts.iter().find(|a| a.id == account_id) else {
            return;
        };
        if acc.token.refresh_token.trim().is_empty() {
            self.set_toast(ToastKind::Err, "该账号缺少 refresh_token，无法导出凭据");
            cx.notify();
            return;
        }
        self.export_modal = Some(ExportModalState {
            account_ids: vec![acc.id.clone()],
            title: acc.email.clone(),
            format: crate::core::importer::ExportCredentialFormat::Json,
        });
        cx.notify();
    }

    pub fn open_export_filtered_modal(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .filtered_accounts()
            .into_iter()
            .filter(|a| !a.token.refresh_token.trim().is_empty())
            .map(|a| a.id.clone())
            .collect();
        if ids.is_empty() {
            self.set_toast(ToastKind::Err, "当前列表没有可导出的有效账号凭据");
            cx.notify();
            return;
        }
        let title = if ids.len() == 1 {
            self.accounts
                .iter()
                .find(|a| a.id == ids[0])
                .map(|a| a.email.clone())
                .unwrap_or_else(|| "1 个账号".into())
        } else if self.has_active_account_filters() {
            format!("当前筛选 {} 个账号", ids.len())
        } else {
            format!("全部 {} 个账号", ids.len())
        };
        self.export_modal = Some(ExportModalState {
            account_ids: ids,
            title,
            format: crate::core::importer::ExportCredentialFormat::Json,
        });
        cx.notify();
    }

    pub fn close_export_modal(&mut self, cx: &mut Context<Self>) {
        self.export_modal = None;
        cx.notify();
    }

    pub fn set_export_format(
        &mut self,
        format: crate::core::importer::ExportCredentialFormat,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref mut em) = self.export_modal {
            em.format = format;
            cx.notify();
        }
    }

    pub fn export_modal_accounts(&self) -> Vec<&AccountRecord> {
        let Some(ref em) = self.export_modal else {
            return Vec::new();
        };
        em.account_ids
            .iter()
            .filter_map(|id| self.accounts.iter().find(|a| &a.id == id))
            .collect()
    }

    pub fn copy_export_credentials(&mut self, cx: &mut Context<Self>) {
        let Some(format) = self.export_modal.as_ref().map(|m| m.format) else {
            return;
        };
        let refs = self.export_modal_accounts();
        let count = refs.len();
        match crate::core::importer::format_accounts_credentials(&refs, format) {
            Ok(content) => {
                cx.write_to_clipboard(ClipboardItem::new_string(content));
                self.set_toast(
                    ToastKind::Ok,
                    format!("已复制 {} 个账号凭据（{}）", count, format.label()),
                );
            }
            Err(e) => {
                self.set_toast(ToastKind::Err, e.to_string());
            }
        }
        cx.notify();
    }

    pub fn save_export_credentials_to_file(&mut self, cx: &mut Context<Self>) {
        let Some(ref em) = self.export_modal else {
            return;
        };
        if em.account_ids.is_empty() {
            self.set_toast(ToastKind::Err, "没有可导出的账号");
            cx.notify();
            return;
        }
        self.send_cmd(BackendCmd::ExportAccountsToFile {
            account_ids: em.account_ids.clone(),
            format: em.format,
        });
        cx.notify();
    }

    /// 供「账号 / 代理桥 / 日志」页内筛选栏右侧复用的紧凑搜索框（从全局顶栏迁出，彻底消除顶栏窄屏重叠）。
    pub fn render_search_box(&self, this: &Entity<Self>, palette: &Palette) -> impl IntoElement {
        let this_clear = this.clone();
        let has_query = !self.search_query.is_empty();
        h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(zpx(4.))
            .child(
                div()
                    .w(zpx(self.layout.search_box_w()))
                    .child(Input::new(&self.search_input)),
            )
            .when(has_query, |el| {
                el.child(
                    div()
                        .id("btn-clear-search")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(zpx(24.))
                        .rounded_full()
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.border)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.card_solid_bg))
                        .on_click(move |_, window, cx| {
                            let _ = this_clear.update(cx, |w, cx| {
                                w.clear_search(window, cx);
                            });
                        })
                        .child(lucide_icon(CatalogIcon::X, 11.5, palette.text_muted)),
                )
            })
    }

    fn render_topbar(&self, this: &Entity<Self>, palette: &Palette) -> impl IntoElement {
        let router_ok = self.ide_router.listening && self.ide_router.proxy_name.is_some();
        let hop_ok = self.settings.default_local_hop.trim().is_empty() || self.hop_status.online;
        let show_brand_text = self.layout.topbar_show_brand_text();
        let show_nav_labels = self.layout.topbar_show_nav_labels();
        let compact_nav = self.layout.topbar_compact_nav();
        let show_port_label = self.layout.topbar_show_port_label();

        let nav_group_item = |id: &'static str,
                              label: &'static str,
                              icon: CatalogIcon,
                              active: bool,
                              target_tab: NavTab| {
            let this_nav = this.clone();
            raised_nav_btn_responsive(active, compact_nav, show_nav_labels, palette)
                .id(id)
                .test_support()
                .on_click(move |_, window, cx| {
                    let _ = this_nav.update(cx, |w, cx| {
                        w.switch_tab(target_tab, window, cx);
                    });
                })
                .child(lucide_icon(
                    icon,
                    14.,
                    if active {
                        if palette.accent == theme::ThemeAccent::Neutral {
                            palette.text_primary
                        } else {
                            palette.accent_primary
                        }
                    } else {
                        palette.text_muted
                    },
                ))
                .when(show_nav_labels, |el| el.child(label))
        };

        let this_brand = this.clone();
        let this_route_pill = this.clone();
        let this_privacy = this.clone();
        let this_events_btn = this.clone();
        let this_settings_btn = this.clone();
        let this_theme = this.clone();
        let privacy_masked = self.is_privacy_masked();

        let in_network = matches!(self.tab, NavTab::Proxies | NavTab::Routing);
        let in_client = matches!(self.tab, NavTab::IdeEnhance | NavTab::Cli);
        let in_protocols = matches!(self.tab, NavTab::Acp | NavTab::Mcp | NavTab::GeminiBridge);
        let in_settings = self.tab == NavTab::Settings;
        let in_events = self.tab == NavTab::Events;

        // 居中 5 主导航轨道
        let nav_track = h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(zpx(4.))
            .p(zpx(4.))
            .rounded_xl()
            .bg(palette.nav_track_bg)
            .border_1()
            .border_color(palette.border)
            .child(nav_group_item(
                "nav-dashboard",
                "总览",
                CatalogIcon::LayoutDashboard,
                self.tab == NavTab::Dashboard,
                NavTab::Dashboard,
            ))
            .child(nav_group_item(
                "nav-accounts",
                "账号",
                CatalogIcon::Users,
                self.tab == NavTab::Accounts,
                NavTab::Accounts,
            ))
            .child(nav_group_item(
                "nav-network",
                "网络",
                CatalogIcon::Waypoints,
                in_network,
                self.last_network_tab,
            ))
            .child(nav_group_item(
                "nav-client",
                "客户端",
                CatalogIcon::Monitor,
                in_client,
                self.last_client_tab,
            ))
            .child(nav_group_item(
                "nav-protocols",
                "协议接入",
                CatalogIcon::Plug,
                in_protocols,
                self.last_protocol_tab,
            ));

        // 三段式左区（窄屏自动隐藏文字仅留图标，消除重叠）
        let left = h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .child(
                h_flex()
                    .id("nav-brand")
                    .flex_shrink_0()
                    .items_center()
                    .gap(zpx(if show_brand_text { 8. } else { 0. }))
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        let _ = this_brand.update(cx, |w, cx| {
                            w.switch_tab(NavTab::Dashboard, window, cx);
                        });
                    })
                    .child(brand_logo(if compact_nav { 24. } else { 28. }, palette))
                    .when(show_brand_text, |el| {
                        el.child(
                            div()
                                .text_size(zpx(14.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.text_primary)
                                .child("agy-route"),
                        )
                    }),
            );

        // 三段式右区（自适应间距，保底可点击且不裁切）
        let mut right = h_flex()
            .flex_1()
            .min_w_0()
            .justify_end()
            .items_center()
            .gap(zpx(if compact_nav { 5. } else { 7. }));

        // 实时路由端口状态灯（点击跳转「网络 → 出站分流」）
        right = right.child(
            pill_btn_base(in_network && self.tab == NavTab::Routing, palette)
                .id("top-route-status")
                .test_support()
                .when(!show_port_label, |el| el.px(zpx(8.)))
                .on_click(move |_, window, cx| {
                    let _ = this_route_pill.update(cx, |w, cx| {
                        w.switch_tab(NavTab::Routing, window, cx);
                    });
                })
                .child(status_dot(
                    if router_ok && hop_ok {
                        palette.status_ok
                    } else {
                        palette.status_warn
                    },
                    true,
                    7.,
                ))
                .when(show_port_label, |el| {
                    el.child(format!(":{}", self.ide_router.port))
                }),
        );

        // 顶栏缩放控件：宽屏显示 `− 100% +`，窄屏/高缩放且非 100% 时仅保留复位徽章避免挤压
        let zoom_pct = self.ui_zoom_pct();
        let this_zoom_out = this.clone();
        let this_zoom_reset = this.clone();
        let this_zoom_in = this.clone();
        if self.layout.topbar_show_zoom_controls() {
            right = right.child(
                h_flex()
                    .flex_shrink_0()
                    .h(zpx(30.))
                    .px(zpx(3.))
                    .gap(zpx(1.))
                    .items_center()
                    .rounded_full()
                    .bg(palette.card_bg)
                    .border_1()
                    .border_color(if zoom_pct != 100 {
                        palette.accent_border
                    } else {
                        palette.border
                    })
                    .child(
                        div()
                            .id("btn-zoom-out")
                            .test_support()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(zpx(22.))
                            .rounded_full()
                            .cursor_pointer()
                            .opacity(if zoom_pct <= 80 { 0.35 } else { 1.0 })
                            .hover(|s| s.bg(palette.subtle_bg))
                            .on_click(move |_, window, cx| {
                                let _ = this_zoom_out.update(cx, |w, cx| {
                                    w.step_ui_zoom(-1, window, cx);
                                });
                            })
                            .child(lucide_icon(CatalogIcon::Minus, 11.5, palette.text_secondary)),
                    )
                    .child(
                        div()
                            .id("btn-zoom-reset")
                            .test_support()
                            .px(zpx(4.))
                            .py(zpx(2.))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.subtle_bg))
                            .text_size(zpx(10.5))
                            .font_weight(if zoom_pct != 100 {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if zoom_pct != 100 {
                                palette.accent_primary
                            } else {
                                palette.text_muted
                            })
                            .on_click(move |_, window, cx| {
                                let _ = this_zoom_reset.update(cx, |w, cx| {
                                    w.set_ui_zoom(100, window, cx);
                                });
                            })
                            .child(format!("{zoom_pct}%")),
                    )
                    .child(
                        div()
                            .id("btn-zoom-in")
                            .test_support()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(zpx(22.))
                            .rounded_full()
                            .cursor_pointer()
                            .opacity(if zoom_pct >= 150 { 0.35 } else { 1.0 })
                            .hover(|s| s.bg(palette.subtle_bg))
                            .on_click(move |_, window, cx| {
                                let _ = this_zoom_in.update(cx, |w, cx| {
                                    w.step_ui_zoom(1, window, cx);
                                });
                            })
                            .child(lucide_icon(CatalogIcon::Plus, 11.5, palette.text_secondary)),
                    ),
            );
        } else if zoom_pct != 100 {
            right = right.child(
                div()
                    .id("btn-zoom-reset")
                    .test_support()
                    .flex_shrink_0()
                    .px(zpx(7.))
                    .py(zpx(4.))
                    .rounded_full()
                    .bg(palette.accent_tint)
                    .border_1()
                    .border_color(palette.accent_border)
                    .cursor_pointer()
                    .text_size(zpx(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.accent_primary)
                    .on_click(move |_, window, cx| {
                        let _ = this_zoom_reset.update(cx, |w, cx| {
                            w.set_ui_zoom(100, window, cx);
                        });
                    })
                    .child(format!("{zoom_pct}%")),
            );
        }

        // 右置图标 1：账号一键遮蔽（隐私模式，Ctrl/Cmd+Shift+M）
        right = right.child(
            round_icon_btn_base(privacy_masked, palette)
                .id("btn-toggle-privacy-mask")
                .test_support()
                .on_click(move |_, _, cx| {
                    let _ = this_privacy.update(cx, |w, cx| {
                        w.toggle_privacy_mask(cx);
                    });
                })
                .child(lucide_icon(
                    if privacy_masked {
                        CatalogIcon::EyeOff
                    } else {
                        CatalogIcon::Eye
                    },
                    15.,
                    if privacy_masked {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    },
                )),
        );

        // 右置图标 2：日志（再次点击关闭并返回原主页）
        right = right.child(
            round_icon_btn_base(in_events, palette)
                .id("nav-events")
                .test_support()
                .on_click(move |_, window, cx| {
                    let _ = this_events_btn.update(cx, |w, cx| {
                        let next = if w.tab == NavTab::Events {
                            w.last_main_tab
                        } else {
                            NavTab::Events
                        };
                        w.switch_tab(next, window, cx);
                    });
                })
                .child(lucide_icon(
                    CatalogIcon::FileText,
                    15.,
                    if in_events {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    },
                )),
        );

        // 右置图标 3：设置（再次点击关闭并返回原主页）
        right = right.child(
            round_icon_btn_base(in_settings, palette)
                .id("nav-settings")
                .test_support()
                .on_click(move |_, window, cx| {
                    let _ = this_settings_btn.update(cx, |w, cx| {
                        let next = if w.tab == NavTab::Settings {
                            w.last_main_tab
                        } else {
                            NavTab::Settings
                        };
                        w.switch_tab(next, window, cx);
                    });
                })
                .child(lucide_icon(
                    CatalogIcon::Settings,
                    15.,
                    if in_settings {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    },
                )),
        );

        // 右置图标 4：昼夜主题切换（点击直接切换相反明暗模式；跟随系统请在设置 → 外观与主题选择）
        right = right.child(
            round_icon_btn_base(false, palette)
                .id("btn-toggle-theme")
                .test_support()
                .on_click(move |_, _, cx| {
                    let _ = this_theme.update(cx, |w, cx| {
                        let next = if w.is_dark() {
                            theme::ThemeModePref::Light
                        } else {
                            theme::ThemeModePref::Dark
                        };
                        w.set_appearance(Some(next), None, None, None, cx);
                    });
                })
                .child(lucide_icon(
                    if self.is_dark() {
                        CatalogIcon::Sun
                    } else {
                        CatalogIcon::Moon
                    },
                    15.,
                    palette.text_muted,
                )),
        );

        h_flex()
            .w_full()
            .h(zpx(self.layout.topbar_height()))
            .flex_shrink_0()
            .px(zpx(self.layout.topbar_pad_x()))
            .py(zpx(if palette.is_compact() { 6. } else { 8. }))
            .items_center()
            .justify_between()
            .gap(zpx(if compact_nav { 8. } else { 12. }))
            .bg(palette.topbar_bg)
            .border_b_1()
            .border_color(palette.topbar_border)
            .child(left)
            .child(nav_track)
            .child(right)
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let zoom_pct = self.ui_zoom_pct();
        let expected_rem = BASE_REM_PX * (zoom_pct as f32 / 100.0);
        if (f32::from(window.rem_size()) - expected_rem).abs() > 0.1 {
            window.set_rem_size(px(expected_rem));
        }
        self.layout = ResponsiveLayout::from_viewport_zoom(
            f32::from(vp.width),
            f32::from(vp.height),
            self.ui_density(),
            zoom_pct,
        );
        if let Some(ref mut editor) = self.inline_note_editor {
            if editor.needs_focus {
                editor.needs_focus = false;
                let fh = editor.input.read(cx).focus_handle(cx);
                window.focus(&fh, cx);
            }
        }
        self.track_window_bounds(window);
        if let Some(ref mut om) = self.onboarding_modal {
            if !om.hop_input_synced {
                let init_val = om.default_local_hop.clone();
                om.hop_input_synced = true;
                self.onboarding_hop_input
                    .update(cx, |state, cx| state.set_value(init_val, window, cx));
            }
        }
        let palette = Palette::for_theme(
            self.is_dark(),
            self.theme_preset(),
            self.theme_accent(),
            self.ui_density(),
        )
        .with_quota_prefs(
            self.quota_bar_style(),
            self.quota_color_mode(),
            self.quota_reset_format(),
        );
        let this = cx.entity();

        let sub_tab_bar = |items: &[(&'static str, &'static str, NavTab)]| {
            let mut bar = pill_track(&palette);
            for (id, label, target) in items {
                let active = self.tab == *target;
                let this_st = this.clone();
                let t = *target;
                bar = bar.child(
                    div()
                        .id(*id)
                        .test_support()
                        .px(zpx(12.))
                        .py(zpx(4.5))
                        .rounded_md()
                        .bg(if active {
                            palette.card_solid_bg
                        } else {
                            Hsla::transparent_black()
                        })
                        .cursor_pointer()
                        .text_size(zpx(12.))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            palette.accent_indigo
                        } else {
                            palette.text_secondary
                        })
                        .on_click(move |_, window, cx| {
                            let _ = this_st.update(cx, |w, cx| {
                                w.switch_tab(t, window, cx);
                            });
                        })
                        .child(*label),
                );
            }
            h_flex().w_full().flex_shrink_0().items_center().child(bar)
        };

        let network_header_bar = || {
            let hop_raw = self.settings.default_local_hop.trim().to_string();
            let hop_direct = hop_raw.is_empty();
            let hop_ok = hop_direct || self.hop_status.online;

            let this_hop_direct = this.clone();
            let this_hop_recheck = this.clone();
            let this_hop_cfg = this.clone();

            let mut hop_quick_pills = h_flex().items_center().gap(zpx(4.));
            hop_quick_pills = hop_quick_pills.child(
                div()
                    .id("net-hop-direct")
                    .px(zpx(7.))
                    .py(zpx(2.5))
                    .rounded_md()
                    .bg(if hop_direct {
                        palette.indigo_tint
                    } else {
                        palette.subtle_bg
                    })
                    .cursor_pointer()
                    .text_size(zpx(10.5))
                    .font_weight(if hop_direct {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if hop_direct {
                        palette.accent_indigo
                    } else {
                        palette.text_muted
                    })
                    .on_click(move |_, _, cx| {
                        let _ = this_hop_direct.update(cx, |w, cx| {
                            if !w.settings.default_local_hop.trim().is_empty() {
                                w.settings.default_local_hop.clear();
                                w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                w.set_toast(ToastKind::Ok, "前置跳板已切为直连");
                                cx.notify();
                            }
                        });
                    })
                    .child("直连"),
            );

            for (idx, cand) in self.detected_local_hops.iter().take(3).enumerate() {
                let target_addr = cand.addr.clone();
                let active = hop_raw.eq_ignore_ascii_case(&target_addr);
                let this_pick = this.clone();
                hop_quick_pills = hop_quick_pills.child(
                    div()
                        .id(("net-hop-cand", idx))
                        .px(zpx(7.))
                        .py(zpx(2.5))
                        .rounded_md()
                        .bg(if active {
                            palette.indigo_tint
                        } else {
                            palette.subtle_bg
                        })
                        .cursor_pointer()
                        .text_size(zpx(10.5))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if active {
                            palette.accent_indigo
                        } else {
                            palette.text_muted
                        })
                        .on_click(move |_, _, cx| {
                            let addr = target_addr.clone();
                            let _ = this_pick.update(cx, |w, cx| {
                                w.settings.default_local_hop = addr.clone();
                                w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                w.set_toast(ToastKind::Ok, format!("前置跳板已切至 {addr}"));
                                cx.notify();
                            });
                        })
                        .child(
                            cand.addr
                                .rsplit_once(':')
                                .map(|(_, p)| format!(":{p}"))
                                .unwrap_or_else(|| cand.addr.clone()),
                        ),
                );
            }

            h_flex()
                .w_full()
                .flex_shrink_0()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(zpx(10.))
                .child(sub_tab_bar(&[
                    ("sub-net-proxies", "代理节点", NavTab::Proxies),
                    ("sub-net-routing", "出站分流", NavTab::Routing),
                ]))
                .child(
                    h_flex()
                        .items_center()
                        .gap(zpx(7.))
                        .px(zpx(10.))
                        .py(zpx(4.))
                        .rounded_xl()
                        .bg(palette.card_bg)
                        .border_1()
                        .border_color(if hop_ok {
                            palette.border
                        } else {
                            palette.status_err.opacity(0.45)
                        })
                        .child(status_dot(
                            if hop_ok {
                                palette.status_ok
                            } else {
                                palette.status_err
                            },
                            true,
                            6.5,
                        ))
                        .child(
                            div()
                                .text_size(zpx(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if hop_ok {
                                    palette.text_secondary
                                } else {
                                    palette.status_err
                                })
                                .child(if hop_direct {
                                    "前置跳板: 直连".to_string()
                                } else if self.hop_status.online {
                                    format!(
                                        "跳板 {} ({}ms)",
                                        self.hop_status.addr,
                                        self.hop_status.latency_ms.unwrap_or(0)
                                    )
                                } else {
                                    format!("跳板 {} (离线)", self.hop_status.addr)
                                }),
                        )
                        .child(hop_quick_pills)
                        .child(
                            div()
                                .id("net-hop-recheck")
                                .px(zpx(6.))
                                .py(zpx(2.))
                                .rounded_md()
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .text_size(zpx(10.5))
                                .text_color(palette.text_muted)
                                .on_click(move |_, _, cx| {
                                    let _ = this_hop_recheck.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::RefreshLiveTelemetry);
                                    });
                                })
                                .child("检测"),
                        )
                        .child(
                            div()
                                .id("net-hop-cfg")
                                .px(zpx(5.))
                                .py(zpx(2.))
                                .rounded_md()
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .on_click(move |_, window, cx| {
                                    let _ = this_hop_cfg.update(cx, |w, cx| {
                                        w.settings_section = SettingsSection::Proxy;
                                        w.switch_tab(NavTab::Settings, window, cx);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Settings,
                                    12.,
                                    palette.text_muted,
                                )),
                        ),
                )
        };

        let main_content: AnyElement = match self.tab {
            NavTab::Dashboard => dashboard_view::render(self, &this, &palette).into_any_element(),
            NavTab::Accounts => accounts_view::render(self, &this, &palette).into_any_element(),
            NavTab::Proxies => v_flex()
                .size_full()
                .min_h_0()
                .gap(zpx(10.))
                .child(network_header_bar())
                .child(div().flex_1().min_h_0().child(proxies_view::render(self, &this, &palette)))
                .into_any_element(),
            NavTab::Routing => v_flex()
                .size_full()
                .min_h_0()
                .gap(zpx(10.))
                .child(network_header_bar())
                .child(div().flex_1().min_h_0().child(routing_view::render(self, &this, &palette)))
                .into_any_element(),
            NavTab::Acp => v_flex()
                .size_full()
                .min_h_0()
                .gap(zpx(12.))
                .child(sub_tab_bar(&[
                    ("sub-proto-acp", "ACP", NavTab::Acp),
                    ("sub-proto-mcp", "MCP", NavTab::Mcp),
                    ("nav-gemini-bridge", "Web 桥接", NavTab::GeminiBridge),
                ]))
                .child(div().flex_1().min_h_0().child(acp_view::render(self, &this, &palette)))
                .into_any_element(),
            NavTab::Mcp => v_flex()
                .size_full()
                .min_h_0()
                .gap(zpx(12.))
                .child(sub_tab_bar(&[
                    ("sub-proto-acp", "ACP", NavTab::Acp),
                    ("sub-proto-mcp", "MCP", NavTab::Mcp),
                    ("nav-gemini-bridge", "Web 桥接", NavTab::GeminiBridge),
                ]))
                .child(div().flex_1().min_h_0().child(mcp_view::render(self, &this, &palette)))
                .into_any_element(),
            NavTab::GeminiBridge => v_flex()
                .size_full()
                .min_h_0()
                .gap(zpx(12.))
                .child(sub_tab_bar(&[
                    ("sub-proto-acp", "ACP", NavTab::Acp),
                    ("sub-proto-mcp", "MCP", NavTab::Mcp),
                    ("nav-gemini-bridge", "Web 桥接", NavTab::GeminiBridge),
                ]))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(gemini_bridge_view::render(self, &this, &palette)),
                )
                .into_any_element(),
            NavTab::IdeEnhance => v_flex()
                .size_full()
                .min_h_0()
                .gap(zpx(12.))
                .child(sub_tab_bar(&[
                    ("sub-client-ide", "IDE", NavTab::IdeEnhance),
                    ("sub-client-cli", "CLI", NavTab::Cli),
                ]))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(ide_enhance_view::render_ide(self, &this, &palette)),
                )
                .into_any_element(),
            NavTab::Cli => v_flex()
                .size_full()
                .min_h_0()
                .gap(zpx(12.))
                .child(sub_tab_bar(&[
                    ("sub-client-ide", "IDE", NavTab::IdeEnhance),
                    ("sub-client-cli", "CLI", NavTab::Cli),
                ]))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(ide_enhance_view::render_cli(self, &this, &palette)),
                )
                .into_any_element(),
            NavTab::Settings => {
                events_settings_view::render_settings(self, &this, &palette).into_any_element()
            }
            NavTab::Events => {
                events_settings_view::render_events(self, &this, &palette).into_any_element()
            }
        };

        let viewport_w = f32::from(window.viewport_size().width);
        let toast_max_w = if viewport_w > 0.0 {
            (viewport_w - 40.0).clamp(260.0, 620.0)
        } else {
            580.0
        };
        let this_toast_hover = this.clone();
        let this_toast_close = this.clone();
        let this_toast_bg_close = this.clone();
        let this_toast_copy = this.clone();
        let toast_el = self.toast.as_ref().map(|t| {
            let is_err = t.kind == ToastKind::Err;
            let display_text = self.display_text_redacted(&t.text);
            let is_wide = Toast::should_use_wide_box(&display_text, toast_max_w, is_err);
            let is_copied = t
                .copied_at
                .is_some_and(|at| at.elapsed() < Duration::from_secs(2));
            let (bg, border, fg, icon) = match t.kind {
                ToastKind::Ok => (
                    palette.primary_bg,
                    palette.primary_bg,
                    palette.primary_fg,
                    CatalogIcon::CircleCheck,
                ),
                ToastKind::Err => (
                    palette.panel_bg,
                    palette.status_err,
                    palette.status_err,
                    CatalogIcon::CircleAlert,
                ),
            };
            let close_hover_bg = if is_err {
                palette.err_tint
            } else {
                palette.primary_fg.opacity(0.14)
            };
            let copy_text = display_text.clone();

            let mut container = h_flex()
                .id("toast-banner")
                .absolute()
                .bottom(zpx(18.))
                .right(zpx(20.))
                .max_w(zpx(toast_max_w))
                .when(is_wide, |el| el.w(zpx(toast_max_w)))
                .overflow_hidden()
                .px(zpx(14.))
                .py(zpx(10.))
                .gap(zpx(10.))
                .items_start()
                .rounded_xl()
                .bg(bg)
                .border_1()
                .border_color(border)
                .shadow(palette.card_shadow(true))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_hover(move |hovered, _, cx| {
                    let hovered = *hovered;
                    let _ = this_toast_hover.update(cx, |w, _| {
                        if let Some(ref mut toast) = w.toast {
                            toast.hovered = hovered;
                            if !hovered {
                                let min_leave = Instant::now() + Duration::from_secs(3);
                                if toast.expires_at < min_leave {
                                    toast.expires_at = min_leave;
                                }
                            }
                        }
                    });
                });

            if !is_err {
                container = container.cursor_pointer().on_click(move |_, _, cx| {
                    let _ = this_toast_bg_close.update(cx, |w, cx| {
                        w.toast = None;
                        cx.notify();
                    });
                });
            }

            let text_body = v_flex()
                .id("toast-text-scroll")
                .track_scroll(&t.scroll_handle)
                .min_w_0()
                .flex_shrink(1.0)
                .when(is_wide, |el| el.flex_1())
                .max_h(zpx(220.))
                .overflow_y_scroll()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(zpx(12.))
                        .line_height(zpx(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(display_text),
                );

            let actions = h_flex()
                .flex_shrink_0()
                .items_center()
                .gap(zpx(4.))
                .when(is_err, |el| {
                    el.child(
                        h_flex()
                            .id("toast-copy-btn")
                            .px(zpx(6.))
                            .py(zpx(2.5))
                            .gap(zpx(3.5))
                            .items_center()
                            .rounded_md()
                            .bg(if is_copied {
                                palette.ok_tint
                            } else {
                                palette.err_tint
                            })
                            .cursor_pointer()
                            .hover(|s| {
                                s.bg(if is_copied {
                                    palette.ok_tint
                                } else {
                                    palette.status_err.opacity(0.16)
                                })
                            })
                            .text_size(zpx(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if is_copied {
                                palette.status_ok
                            } else {
                                palette.status_err
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                                let _ = this_toast_copy.update(cx, |w, cx| {
                                    if let Some(ref mut toast) = w.toast {
                                        let now = Instant::now();
                                        toast.copied_at = Some(now);
                                        let extend_to = now + Duration::from_secs(5);
                                        if toast.expires_at < extend_to {
                                            toast.expires_at = extend_to;
                                        }
                                    }
                                    cx.notify();
                                });
                            })
                            .child(lucide_icon(
                                if is_copied {
                                    CatalogIcon::Check
                                } else {
                                    CatalogIcon::Copy
                                },
                                11.,
                                if is_copied {
                                    palette.status_ok
                                } else {
                                    palette.status_err
                                },
                            ))
                            .child(if is_copied { "已复制" } else { "复制" }),
                    )
                })
                .child(
                    div()
                        .id("toast-close-btn")
                        .p(zpx(3.))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(move |s| s.bg(close_hover_bg))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(move |_, _, cx| {
                            let _ = this_toast_close.update(cx, |w, cx| {
                                w.toast = None;
                                cx.notify();
                            });
                        })
                        .child(lucide_icon(CatalogIcon::X, 12.5, fg.opacity(0.75))),
                );

            container
                .child(
                    div()
                        .flex_shrink_0()
                        .pt(zpx(2.))
                        .child(lucide_icon(icon, 15., fg)),
                )
                .child(text_body)
                .child(actions)
        });

        div()
            .relative()
            .size_full()
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .bg(palette.page_background())
            .text_color(palette.text_primary)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.account_filter_menu.is_some()
                    || this.proxy_filter_menu_open
                    || this.open_card_menu.is_some()
                {
                    this.account_filter_menu = None;
                    this.proxy_filter_menu_open = false;
                    this.open_card_menu = None;
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key.eq_ignore_ascii_case("escape")
                    && this.dismiss_top_overlay(cx)
                {
                    cx.stop_propagation();
                    return;
                }
                let mods = &event.keystroke.modifiers;
                if mods.secondary() && !mods.alt {
                    let k = event.keystroke.key.as_str();
                    if k == "=" || k == "+" {
                        this.step_ui_zoom(1, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if k == "-" || k == "_" {
                        this.step_ui_zoom(-1, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if !mods.shift && k == "0" {
                        this.set_ui_zoom(100, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                }
                if mods.secondary() && !mods.shift && !mods.alt && event.keystroke.key == "," {
                    this.switch_tab(NavTab::Settings, window, cx);
                    cx.stop_propagation();
                    return;
                }
                if mods.secondary()
                    && mods.shift
                    && !mods.alt
                    && event.keystroke.key.eq_ignore_ascii_case("m")
                {
                    this.toggle_privacy_mask(cx);
                    cx.stop_propagation();
                }
            }))
            .child(self.render_topbar(&this, &palette))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .justify_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_w(zpx(self.layout.content_max_w()))
                            .h_full()
                            .px(zpx(self.layout.page_pad_x()))
                            .py(zpx(self.layout.page_pad_y()))
                            .child(main_content),
                    ),
            )
            .when(self.account_manage_modal.is_some(), |el| {
                el.child(modals::render_account_manage_modal(self, &this, &palette))
            })
            .when(self.relay_order_modal.is_some(), |el| {
                el.child(modals::render_relay_order_modal(self, &this, &palette))
            })
            .when(self.oauth_modal.is_some(), |el| {
                el.child(modals::render_oauth_modal(self, &this, &palette))
            })
            .when(self.import_modal.is_some(), |el| {
                el.child(modals::render_import_modal(self, &this, &palette))
            })
            .when(self.export_modal.is_some(), |el| {
                el.child(modals::render_export_modal(self, &this, &palette))
            })
            .when(self.proxy_modal.is_some(), |el| {
                el.child(modals::render_proxy_modal(self, &this, &palette))
            })
            .when(self.onboarding_modal.is_some(), |el| {
                el.child(modals::render_onboarding_modal(self, &this, &palette))
            })
            .when_some(toast_el, |el, t| el.child(t))
    }
}
