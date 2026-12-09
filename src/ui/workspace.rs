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
use crate::core::gemini_bridge::GeminiBridgeSnapshot;
use crate::core::mcp_config::McpConfigStatus;
use crate::core::models::{
    AccountRecord, AppSettings, BRIDGE_PORT_MAX, BRIDGE_PORT_MIN, BridgeMode,
    BrowserRegistrySummary, CamoufoxStatus, CliShimStatus, HopStatus, ProxyNode, SwitchEvent,
    SwitchTarget,
};
use crate::core::privacy;
use crate::core::process::{IdeRuntimeStatus, open_url_in_browser};
use crate::core::switcher::SwitchOptions;
use crate::daemon::{BackendCmd, BackendEvent, BackendHandle, FullStateSnapshot};
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::tray::{self, TrayAction};
use crate::ui::widgets::{
    brand_logo, pill_btn_base, raised_nav_btn, round_icon_btn_base, status_dot,
};
use crate::ui::{
    accounts_view, dashboard_view, events_settings_view, gemini_bridge_view, ide_enhance_view,
    mcp_view, modals, proxies_view, routing_view, theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Accounts,
    Proxies,
    Routing,
    Mcp,
    GeminiBridge,
    IdeEnhance,
    Settings,
    Events,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Proxy,
    Browser,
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
pub enum AccountFilter {
    All,
    Healthy,
    Ultra,
    Pro,
    Free,
    Unbound,
    Issue,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountViewMode {
    Grid,
    Table,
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
    pub _search_sub: Subscription,
}

pub struct ProxyModalState {
    pub editing_id: Option<String>,
    pub name: Entity<InputState>,
    pub local_port: Entity<InputState>,
    pub external_port: Entity<InputState>,
    pub upstream_url: Entity<InputState>,
    pub local_hop: Entity<InputState>,
    pub nature: Entity<InputState>,
    pub batch_text: Entity<InputState>,
    pub batch_mode: bool,
    pub bridge_mode: BridgeMode,
    pub prefer_ipv6_local_dns: bool,
    pub error: Option<String>,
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
    pub install_shortcut: bool,
    pub enable_autostart: bool,
    pub install_cli_shims: bool,
    pub enable_cli_statusline: bool,
    pub capture_keyring: bool,
}

pub struct Workspace {
    pub backend: Option<BackendHandle>,
    pub tab: NavTab,
    pub settings_section: SettingsSection,
    pub events_tab: EventsViewTab,
    pub proxy_log_filter: ProxyLogFilter,
    pub filter: AccountFilter,
    pub account_view_mode: AccountViewMode,
    pub proxy_filter: ProxyFilter,
    pub proxy_view_mode: AccountViewMode,
    pub expanded_proxy_bindings: HashSet<String>,
    pub search_input: Entity<InputState>,
    pub search_query: String,
    pub rule_domain_input: Entity<InputState>,
    pub rule_domain_draft: String,
    pub onboarding_hop_input: Entity<InputState>,
    pub gb_pairing_code_input: Entity<InputState>,
    pub gb_workspace_path_input: Entity<InputState>,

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
    pub proxy_modal: Option<ProxyModalState>,
    pub settings_form: SettingsFormState,
    pub toast: Option<Toast>,
    pub ban_probe_confirm_account_id: Option<String>,
    pub ide_switch_confirm: Option<(String, Instant)>,
    pub delete_proxy_confirm: Option<(String, Instant)>,
    pub delete_account_confirm: Option<(String, Instant)>,
    pub confirm_action: Option<(String, Instant)>,
    pub settings_form_initialized: bool,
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
                this.search_query = state.read(cx).value().trim().to_ascii_lowercase();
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
                .placeholder("粘贴隔离浏览器 Gemini 网页弹出的首次配对码（配对后自动点亮灵动岛）")
        });
        let gb_workspace_path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入允许 Gemini 受控读写的本地目录（如 ~/Code/my-demo），或点击右上角选择文件夹")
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

        let settings = AppSettings::default();
        let settings_form = Self::build_settings_form(&settings, window, cx);

        let mut ws = Self {
            backend: backend.clone(),
            tab: NavTab::Dashboard,
            settings_section: SettingsSection::General,
            events_tab: EventsViewTab::Account,
            proxy_log_filter: ProxyLogFilter::All,
            filter: AccountFilter::All,
            account_view_mode: AccountViewMode::Grid,
            proxy_filter: ProxyFilter::All,
            proxy_view_mode: AccountViewMode::Grid,
            expanded_proxy_bindings: HashSet::new(),
            search_input,
            search_query: String::new(),
            rule_domain_input,
            rule_domain_draft: String::new(),
            onboarding_hop_input,
            gb_pairing_code_input,
            gb_workspace_path_input,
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
            proxy_modal: None,
            settings_form,
            toast: None,
            ban_probe_confirm_account_id: None,
            ide_switch_confirm: None,
            delete_proxy_confirm: None,
            delete_account_confirm: None,
            confirm_action: None,
            settings_form_initialized: false,
            focus_handle: cx.focus_handle(),
            _subs: vec![sub_search, sub_rule, sub_onboarding_hop],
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
                    if let Some(ref t) = ws.toast {
                        if t.created_at.elapsed() > Duration::from_secs(6) {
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
                    // 每 ~2.5s 做一次纯本机桥接遥测刷新（0 外网请求，实时显示连接数/字节/最近命中域名与 hop 状态）
                    if ticks % 16 == 0
                        && matches!(
                            ws.tab,
                            NavTab::Dashboard
                                | NavTab::Proxies
                                | NavTab::Events
                                | NavTab::GeminiBridge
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
                gemini_bridge,
            } => {
                self.bridges = bridges;
                self.ide_router = ide_router;
                self.auto_switch = auto_switch;
                self.hop_status = hop_status;
                self.browser_registry = browser_registry;
                self.ide_runtime = ide_runtime;
                self.running_browser_profiles = running_browser_profiles;
                self.gemini_bridge = gemini_bridge;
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
                self.set_toast(ToastKind::Ok, msg);
            }
            BackendEvent::ToastErr(msg) => {
                self.refreshing_accounts.clear();
                self.set_toast(ToastKind::Err, msg);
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
        let theme_changed = self.settings.theme != snap.settings.theme;
        let path_or_hop_changed = self.settings.antigravity_classic_executable
            != snap.settings.antigravity_classic_executable
            || self.settings.camoufox_executable != snap.settings.camoufox_executable
            || self.settings.default_local_hop != snap.settings.default_local_hop;
        self.accounts = snap.accounts;
        self.proxies = snap.proxies;
        self.bridges = snap.bridges;
        self.ide_router = snap.ide_router;
        self.auto_switch = snap.auto_switch;
        self.recommended_next = snap.recommended_next;
        self.ide_shortcut_installed = snap.ide_shortcut_installed;
        self.autostart_enabled = snap.autostart_enabled;
        self.cli_shims = snap.cli_shims;
        self.cli_statusline = snap.cli_statusline;
        self.mcp_config = snap.mcp_config;
        self.hop_status = snap.hop_status;
        self.browser_registry = snap.browser_registry;
        self.camoufox = snap.camoufox;
        self.gemini_bridge = snap.gemini_bridge;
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
        self.active_keyring_email = snap.active_keyring_email;
        self.active_agy_installation_id = snap.active_agy_installation_id;
        self.settings = snap.settings;
        if !self.settings_form_initialized
            || !matches!(self.tab, NavTab::Settings | NavTab::IdeEnhance)
            || path_or_hop_changed
        {
            self.settings_form = Self::build_settings_form(&self.settings, window, cx);
            self.settings_form_initialized = true;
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
            theme::install(self.is_dark(), cx);
        }
        cx.notify();
    }

    pub fn is_dark(&self) -> bool {
        self.settings.theme.eq_ignore_ascii_case("dark")
    }

    /// 是否已开启账号一键遮蔽（隐私模式）。
    pub fn is_privacy_masked(&self) -> bool {
        self.settings.privacy_mask_accounts
    }

    /// 一键切换账号隐私遮蔽状态并轻量持久化至本地 SQLite。
    pub fn toggle_privacy_mask(&mut self, cx: &mut Context<Self>) {
        let next = !self.settings.privacy_mask_accounts;
        self.settings.privacy_mask_accounts = next;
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
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            created_at: Instant::now(),
        });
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
        self.accounts
            .iter()
            .filter(|a| a.bound_proxy_id.as_deref() == Some(proxy_id))
            .collect()
    }

    pub fn proxy_bind_count(&self, proxy_id: &str) -> usize {
        self.accounts
            .iter()
            .filter(|a| a.bound_proxy_id.as_deref() == Some(proxy_id))
            .count()
    }

    /// 获取所有已启用且未送中的可用出口列表（支持多号共用，按当前绑定数从少到多排序）。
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
        list.sort_by_key(|p| (self.proxy_bind_count(&p.id), p.effective_port()));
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

    pub fn filtered_accounts(&self) -> Vec<&AccountRecord> {
        let mut list: Vec<&AccountRecord> = self
            .accounts
            .iter()
            .filter(|a| {
                let tier_ok = match self.filter {
                    AccountFilter::All => true,
                    AccountFilter::Healthy => self.is_account_healthy(a),
                    AccountFilter::Ultra => a.tier_label() == "ULTRA",
                    AccountFilter::Pro => a.tier_label() == "PRO",
                    AccountFilter::Free => a.tier_label() == "FREE",
                    AccountFilter::Unbound => a.bound_proxy_id.is_none(),
                    AccountFilter::Issue => {
                        !a.disabled && a.quota.as_ref().is_some_and(|q| q.has_ide_issue())
                    }
                    AccountFilter::Disabled => a.disabled,
                };
                if !tier_ok {
                    return false;
                }
                if self.search_query.is_empty() {
                    return true;
                }
                let q = &self.search_query;
                if a.email.to_ascii_lowercase().contains(q)
                    || a.notes.to_ascii_lowercase().contains(q)
                {
                    return true;
                }
                if let Some(p) = self.proxy_for(a.bound_proxy_id.as_deref()) {
                    if p.name.to_ascii_lowercase().contains(q)
                        || p.effective_port().to_string().contains(q)
                        || p.last_egress_ip
                            .as_deref()
                            .unwrap_or("")
                            .to_ascii_lowercase()
                            .contains(q)
                    {
                        return true;
                    }
                }
                false
            })
            .collect();

        // 智能排序：生效中置顶 -> 可用健康(ULTRA > PRO > FREE) -> 待验证/受限 -> TOS封禁 -> 已禁用
        let active_email = self.active_keyring_email.as_deref();
        list.sort_by(|a, b| {
            let rank = |acc: &AccountRecord| -> (u8, u8, String) {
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
                let tier_rank = match acc.tier_label() {
                    "ULTRA" => 0,
                    "PRO" => 1,
                    "FREE" => 2,
                    _ => 3,
                };
                (health_bucket, tier_rank, acc.email.to_ascii_lowercase())
            };
            rank(a).cmp(&rank(b))
        });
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
            InputState::new(window, cx).placeholder("按邮箱 / 别名 / 节点名快速筛选")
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
        self.onboarding_modal = Some(OnboardingModalState {
            default_local_hop,
            hop_input_synced: false,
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
        if self.tab != tab {
            self.tab = tab;
            if !self.search_query.is_empty() {
                self.search_query.clear();
                self.search_input
                    .update(cx, |state, cx| state.set_value("", window, cx));
            }
            if matches!(tab, NavTab::Settings | NavTab::IdeEnhance) {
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
        if self.relay_order_modal.is_some() {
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
        if self.proxy_modal.is_some() {
            self.proxy_modal = None;
            cx.notify();
            return true;
        }
        if self.account_manage_modal.is_some() {
            self.close_account_manage_modal(cx);
            return true;
        }
        if self.ide_switch_confirm.is_some()
            || self.delete_proxy_confirm.is_some()
            || self.delete_account_confirm.is_some()
        {
            self.ide_switch_confirm = None;
            self.delete_proxy_confirm = None;
            self.delete_account_confirm = None;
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
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("如 us-home-1 / jp-isp-2")
                .default_value(editing.map(|n| n.name.clone()).unwrap_or_default())
        });
        let local_port = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("10900")
                .default_value(next_port.to_string())
        });
        let external_port = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("可选：关联本机 108XX 端口（如 10812）")
                .default_value(
                    editing
                        .and_then(|n| n.external_port)
                        .map(|p| p.to_string())
                        .unwrap_or_default(),
                )
        });
        let upstream_url = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("socks5://user:pass@host:port 或 host:port:user:pass")
                .default_value(editing.map(|n| n.upstream_url.clone()).unwrap_or_default())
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
                .placeholder(r"粘贴 registry.json / relays.json 路径或 socks5:// 代理文本")
        });
        self.proxy_modal = Some(ProxyModalState {
            editing_id: editing.map(|n| n.id.clone()),
            name,
            local_port,
            external_port,
            upstream_url,
            local_hop,
            nature,
            batch_text,
            batch_mode,
            bridge_mode: editing.map(|n| n.bridge_mode).unwrap_or(BridgeMode::Managed),
            prefer_ipv6_local_dns: editing.is_some_and(|n| n.prefer_ipv6_local_dns),
            error: None,
        });
        cx.notify();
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

        let name = modal.name.read(cx).value().trim().to_string();
        let port_str = modal.local_port.read(cx).value().trim().to_string();
        let ext_str = modal.external_port.read(cx).value().trim().to_string();
        let upstream = modal.upstream_url.read(cx).value().trim().to_string();
        let hop = modal.local_hop.read(cx).value().trim().to_string();
        let nature = modal.nature.read(cx).value().trim().to_string();

        if name.is_empty() || upstream.is_empty() {
            modal.error = Some("请填写出口名称与上游代理地址".into());
            cx.notify();
            return;
        }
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
        if modal.bridge_mode == BridgeMode::External && external_port.is_none() {
            modal.error = Some("选择「复用已有 108XX」模式时请填写对应的外部端口号".into());
            cx.notify();
            return;
        }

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

    /// 供「账号 / 代理桥 / 日志」页内筛选栏右侧复用的紧凑搜索框（从全局顶栏迁出，彻底消除顶栏窄屏重叠）。
    pub fn render_search_box(&self, this: &Entity<Self>, palette: &Palette) -> impl IntoElement {
        let this_clear = this.clone();
        let has_query = !self.search_query.is_empty();
        h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .child(div().w(px(210.)).child(Input::new(&self.search_input)))
            .when(has_query, |el| {
                el.child(
                    div()
                        .id("btn-clear-search")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(24.))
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

        let nav_item = |id: &'static str,
                        label: &'static str,
                        icon: CatalogIcon,
                        tab: NavTab| {
            let active = self.tab == tab;
            let this_nav = this.clone();
            raised_nav_btn(active, palette)
                .id(id)
                .test_support()
                .on_click(move |_, window, cx| {
                    let _ = this_nav.update(cx, |w, cx| {
                        w.switch_tab(tab, window, cx);
                    });
                })
                .child(lucide_icon(
                    icon,
                    13.5,
                    if active {
                        Hsla::from(rgb(0xffffff))
                    } else {
                        palette.text_muted
                    },
                ))
                .child(label)
        };

        let this_brand = this.clone();
        let this_launch = this.clone();
        let this_privacy = this.clone();
        let this_theme = this.clone();
        let this_add = this.clone();
        let is_proxies_tab = self.tab == NavTab::Proxies;
        let privacy_masked = self.is_privacy_masked();

        let nav_track = h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(2.5))
            .p(px(3.5))
            .rounded_xl()
            .bg(palette.nav_track_bg)
            .border_1()
            .border_color(palette.border)
            .child(nav_item(
                "nav-dashboard",
                "总览",
                CatalogIcon::LayoutDashboard,
                NavTab::Dashboard,
            ))
            .child(nav_item(
                "nav-accounts",
                "账号",
                CatalogIcon::Users,
                NavTab::Accounts,
            ))
            .child(nav_item(
                "nav-proxies",
                "代理桥",
                CatalogIcon::Waypoints,
                NavTab::Proxies,
            ))
            .child(nav_item(
                "nav-routing",
                "出站路由",
                CatalogIcon::GitBranch,
                NavTab::Routing,
            ))
            .child(nav_item(
                "nav-mcp",
                "MCP",
                CatalogIcon::Cpu,
                NavTab::Mcp,
            ))
            .child(nav_item(
                "nav-gemini-bridge",
                "Web 桥接",
                CatalogIcon::Globe,
                NavTab::GeminiBridge,
            ))
            .child(nav_item(
                "nav-ide-enhance",
                "前端注入",
                CatalogIcon::Sparkles,
                NavTab::IdeEnhance,
            ))
            .child(nav_item(
                "nav-settings",
                "设置",
                CatalogIcon::Settings,
                NavTab::Settings,
            ))
            .child(nav_item(
                "nav-events",
                "日志",
                CatalogIcon::FileText,
                NavTab::Events,
            ));

        let mut left = h_flex()
            .min_w_0()
            .flex_1()
            .overflow_hidden()
            .items_center()
            .gap(px(14.))
            .child(
                h_flex()
                    .id("nav-brand")
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        let _ = this_brand.update(cx, |w, cx| {
                            w.switch_tab(NavTab::Dashboard, window, cx);
                        });
                    })
                    .child(brand_logo(28., palette))
                    .child(
                        div()
                            .text_size(px(14.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(palette.text_primary)
                            .child("agy-route"),
                    ),
            )
            .child(nav_track);

        let mut right = h_flex().flex_shrink_0().items_center().gap(px(8.));

        // 免 TUN 启动 Antigravity + 实时路由状态灯（收口为一处轻盈白玻璃胶囊）
        right = right.child(
            pill_btn_base(false, palette)
                .id("top-launch-ide")
                .test_support()
                .on_click(move |_, _, cx| {
                    let _ = this_launch.update(cx, |w, _| {
                        w.send_cmd(BackendCmd::LaunchIdeWithActiveRoute);
                    });
                })
                .child(status_dot(
                    if router_ok && hop_ok {
                        palette.status_ok
                    } else {
                        palette.status_warn
                    },
                    true,
                    7.5,
                ))
                .child(format!("独立路由 :{}", self.ide_router.port)),
        );

        // 账号一键遮蔽（隐私模式）圆钮：激活态反白高亮显示闭眼图标，全界面即时脱敏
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
                        palette.primary_fg
                    } else {
                        palette.text_secondary
                    },
                )),
        );

        // 昼夜主题切换圆钮
        right = right.child(
            round_icon_btn_base(false, palette)
                .id("btn-toggle-theme")
                .test_support()
                .on_click(move |_, _, cx| {
                    let _ = this_theme.update(cx, |w, cx| {
                        w.settings.theme = if w.is_dark() {
                            "light".into()
                        } else {
                            "dark".into()
                        };
                        theme::install(w.is_dark(), cx);
                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                        cx.notify();
                    });
                })
                .child(lucide_icon(
                    if self.is_dark() {
                        CatalogIcon::Sun
                    } else {
                        CatalogIcon::Moon
                    },
                    15.,
                    palette.text_secondary,
                )),
        );

        // 右上角唯一高饱和强调：橙色圆形加号（对齐 vps-switch）
        right = right.child(
            div()
                .id("btn-top-oauth")
                .test_support()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(px(32.))
                .rounded_full()
                .bg(palette.accent_orange)
                .text_color(rgb(0xffffff))
                .shadow(palette.button_shadow())
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0xea580c)))
                .on_click(move |_, window, cx| {
                    let _ = this_add.update(cx, |w, cx| {
                        if is_proxies_tab {
                            w.open_proxy_modal(None, false, window, cx);
                        } else {
                            w.open_oauth_modal(window, cx);
                        }
                    });
                })
                .child(lucide_icon(CatalogIcon::Plus, 16., Hsla::from(rgb(0xffffff)))),
        );

        left = left.min_w_0();

        h_flex()
            .w_full()
            .h(px(52.))
            .flex_shrink_0()
            .px(px(16.))
            .py(px(8.))
            .items_center()
            .justify_between()
            .gap(px(12.))
            .bg(palette.topbar_bg)
            .border_b_1()
            .border_color(palette.topbar_border)
            .child(left)
            .child(right)
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(ref mut om) = self.onboarding_modal {
            if !om.hop_input_synced {
                let init_val = om.default_local_hop.clone();
                om.hop_input_synced = true;
                self.onboarding_hop_input
                    .update(cx, |state, cx| state.set_value(init_val, window, cx));
            }
        }
        let palette = Palette::for_mode(self.is_dark());
        let this = cx.entity();

        let main_content: AnyElement = match self.tab {
            NavTab::Dashboard => dashboard_view::render(self, &this, &palette).into_any_element(),
            NavTab::Accounts => accounts_view::render(self, &this, &palette).into_any_element(),
            NavTab::Proxies => proxies_view::render(self, &this, &palette).into_any_element(),
            NavTab::Routing => routing_view::render(self, &this, &palette).into_any_element(),
            NavTab::Mcp => mcp_view::render(self, &this, &palette).into_any_element(),
            NavTab::GeminiBridge => {
                gemini_bridge_view::render(self, &this, &palette).into_any_element()
            }
            NavTab::IdeEnhance => {
                ide_enhance_view::render(self, &this, &palette).into_any_element()
            }
            NavTab::Settings => {
                events_settings_view::render_settings(self, &this, &palette).into_any_element()
            }
            NavTab::Events => {
                events_settings_view::render_events(self, &this, &palette).into_any_element()
            }
        };

        let this_toast = this.clone();
        let toast_el = self.toast.as_ref().map(|t| {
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
            h_flex()
                .id("toast-banner")
                .absolute()
                .bottom(px(18.))
                .right(px(20.))
                .max_w(px(540.))
                .px(px(14.))
                .py(px(10.))
                .gap(px(8.))
                .items_center()
                .rounded_xl()
                .bg(bg)
                .border_1()
                .border_color(border)
                .shadow(palette.card_shadow(true))
                .cursor_pointer()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(move |_, _, cx| {
                    let _ = this_toast.update(cx, |w, cx| {
                        w.toast = None;
                        cx.notify();
                    });
                })
                .child(lucide_icon(icon, 15., fg))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(self.display_text_redacted(&t.text)),
                )
                .child(lucide_icon(CatalogIcon::X, 12., fg.opacity(0.65)))
        });

        div()
            .relative()
            .size_full()
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .bg(palette.page_background())
            .text_color(palette.text_primary)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                if event.keystroke.key.eq_ignore_ascii_case("escape")
                    && this.dismiss_top_overlay(cx)
                {
                    cx.stop_propagation();
                    return;
                }
                let mods = &event.keystroke.modifiers;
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
                            .max_w(px(1260.))
                            .h_full()
                            .px(px(24.))
                            .py(px(18.))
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
            .when(self.proxy_modal.is_some(), |el| {
                el.child(modals::render_proxy_modal(self, &this, &palette))
            })
            .when(self.onboarding_modal.is_some(), |el| {
                el.child(modals::render_onboarding_modal(self, &this, &palette))
            })
            .when_some(toast_el, |el, t| el.child(t))
    }
}
