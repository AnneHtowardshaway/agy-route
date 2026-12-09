use gpui_kit::component::Root;
use gpui_kit::{AppContext as _, TestAppContext};

use agy_route::bridge::listener::{BridgeStatusSnapshot, IdeRouterSnapshot, RecentHostHit};
use agy_route::bridge::split::RouteRuleTarget;
use agy_route::core::autoswitch::AutoSwitchStatus;
use agy_route::core::models::{
    AccountRecord, AppSettings, BridgeMode, BrowserRegistrySummary, DeviceProfile, HopStatus,
    ModelQuota, OAuthToken, ProxyNode, QuotaBucket, QuotaGroup, QuotaSnapshot,
};
use agy_route::daemon::FullStateSnapshot;
use agy_route::ui::theme;
use agy_route::ui::workspace::{
    AccountFilterMenu, AccountModelFilter, AccountStatusFilter, AccountTierFilter,
    AccountViewMode, AccountsSubTab, EventsViewTab, NavTab, SettingsSection, Workspace,
};

#[gpui_kit::test]
fn workspace_renders_dashboard_accounts_bridge_hub_and_nav_switches(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::install(false, cx);
    });

    let win = cx.add_window(|window, cx| {
        let ws = cx.new(|cx| Workspace::new(None, window, cx));
        Root::new(ws, window, cx)
    });

    let proxy = ProxyNode {
        id: "p1".into(),
        name: "demo-us-node".into(),
        local_port: 10900,
        upstream_url: "socks5://u:p@203.0.113.10:12324".into(),
        local_hop: None,
        prefer_ipv6_local_dns: false,
        nature: "US 静态节点".into(),
        enabled: true,
        bridge_mode: BridgeMode::Managed,
        external_port: Some(10872),
        country_code: Some("US".into()),
        isp: Some("AS64500".into()),
        external_relay: None,
        source: "manual".into(),
        last_egress_ip: Some("203.0.113.10".into()),
        last_latency_ms: Some(180),
        hk_redirected: Some(false),
        last_checked_at: Some(1770000000),
        last_error: None,
        notes: String::new(),
    };
    let acc = AccountRecord {
        id: "a1".into(),
        email: "pro-user@gmail.com".into(),
        name: Some("Pro User".into()),
        token: OAuthToken::default(),
        bound_proxy_id: Some("p1".into()),
        browser_profile_dir: None,
        device_profile: DeviceProfile::generate(),
        quota: Some(QuotaSnapshot {
            subscription_tier: Some("ULTRA".into()),
            quota_groups: vec![QuotaGroup {
                display_name: "Gemini Models".into(),
                description: None,
                buckets: vec![
                    QuotaBucket {
                        bucket_id: "gemini-5h".into(),
                        window: "5h".into(),
                        remaining_fraction: 0.92,
                        reset_time: String::new(),
                        display_name: None,
                    },
                    QuotaBucket {
                        bucket_id: "gemini-weekly".into(),
                        window: "weekly".into(),
                        remaining_fraction: 0.84,
                        reset_time: String::new(),
                        display_name: None,
                    },
                ],
            }],
            models: vec![ModelQuota {
                name: "gemini-4-argon-high".into(),
                percentage: 82,
                reset_time: String::new(),
                display_name: Some("Gemini 4 Argon".into()),
            }],
            ..Default::default()
        }),
        disabled: false,
        disabled_reason: None,
        created_at: 1770000000,
        last_used_at: None,
        notes: String::new(),
        cli_alias: "a".into(),
    };

    let snap = FullStateSnapshot {
        accounts: vec![acc],
        proxies: vec![proxy],
        bridges: vec![BridgeStatusSnapshot {
            proxy_id: "p1".into(),
            local_port: 10900,
            bridge_mode: BridgeMode::Managed,
            listening: true,
            active_conns: 1,
            total_conns: 5,
            failed_conns: 0,
            bytes_tx: 4096,
            bytes_rx: 18432,
            last_error: None,
            recent_hosts: vec![RecentHostHit {
                proto: "CONNECT".into(),
                target: "oauth2.googleapis.com:443".into(),
                route: "account".into(),
                egress: "demo-us-node".into(),
                ok: true,
                timestamp: 1770000100,
            }],
        }],
        ide_router: IdeRouterSnapshot {
            port: 18921,
            listening: true,
            account_id: Some("a1".into()),
            account_email: Some("pro-user@gmail.com".into()),
            proxy_id: Some("p1".into()),
            proxy_name: Some("demo-us-node".into()),
            proxy_port: Some(10900),
            egress_ip: Some("203.0.113.10".into()),
            generation: 1,
            active_conns: 0,
            total_conns: 2,
            failed_conns: 0,
            route_mode: "split".into(),
            split_fallback: "auto".into(),
            split_account_conns: 2,
            split_bypass_conns: 0,
            bytes_tx: 1024,
            bytes_rx: 2048,
            last_error: None,
            recent_hosts: vec![],
        },
        auto_switch: AutoSwitchStatus::default(),
        recommended_next: None,
        ide_shortcut_installed: false,
        autostart_enabled: false,
        cli_shims: Default::default(),
        cli_statusline: Default::default(),
        mcp_config: Default::default(),
        acp_config: Default::default(),
        acp_live_sessions: vec![],
        hop_status: HopStatus {
            addr: "127.0.0.1:10808".into(),
            online: true,
            latency_ms: Some(1),
            checked_at: 1770000100,
        },
        camoufox: Default::default(),
        running_browser_profiles: Default::default(),
        detected_antigravity: Default::default(),
        detected_agy_cli: None,
        ide_runtime: Default::default(),
        detected_local_hops: vec![],
        browser_registry: BrowserRegistrySummary {
            registry_path: String::new(),
            exists: false,
            total_nodes: 0,
            active_108xx_ports: 0,
            detected_at: 1770000100,
        },
        events: vec![],
        settings: AppSettings::default(),
        active_keyring_email: Some("pro-user@gmail.com".into()),
        active_agy_installation_id: Some("c0b08007-f661-4100-855f-288c9348111e".into()),
    };

    win.update(cx, |root, window, cx| {
        let ws = root
            .view()
            .clone()
            .downcast::<Workspace>()
            .expect("workspace view");
        ws.update(cx, |w, cx| {
            w.apply_snapshot(snap, window, cx);
            assert_eq!(w.tab, NavTab::Dashboard);
            assert_eq!(w.filtered_accounts().len(), 1);
            assert_eq!(w.available_free_proxies(None).len(), 1);
            assert_eq!(w.proxy_bind_count(&w.proxies[0].id), 1);
            w.tab = NavTab::Accounts;
            // 验证多维组合筛选（模型 / 状态 / 等级）与下拉菜单渲染及 Esc 收起
            w.account_model_filter = AccountModelFilter::G4Argon;
            assert_eq!(w.filtered_accounts().len(), 1);
            w.account_model_filter = AccountModelFilter::G4Carbon;
            assert_eq!(w.filtered_accounts().len(), 0);
            w.account_model_filter = AccountModelFilter::Advanced;
            w.account_status_filter = AccountStatusFilter::Healthy;
            w.account_tier_filter = AccountTierFilter::Ultra;
            assert_eq!(w.filtered_accounts().len(), 1);
            w.account_filter_menu = Some(AccountFilterMenu::Model);
            cx.notify();
            assert!(w.dismiss_top_overlay(cx));
            assert_eq!(w.account_filter_menu, None);
            w.account_model_filter = AccountModelFilter::All;
            w.account_status_filter = AccountStatusFilter::All;
            w.account_tier_filter = AccountTierFilter::All;
            // 验证编排弹窗默认按高级模型筛选及一键智能编排
            w.open_relay_order_modal(window, cx);
            assert!(w.relay_order_modal.is_some());
            assert_eq!(
                w.relay_order_modal.as_ref().unwrap().model_filter,
                AccountModelFilter::Advanced
            );
            w.smart_arrange_relay_draft(cx);
            assert_eq!(w.relay_order_modal.as_ref().unwrap().draft_order, vec!["a1".to_string()]);
            w.relay_order_modal.as_mut().unwrap().model_menu_open = true;
            cx.notify();
            assert!(w.dismiss_top_overlay(cx));
            assert!(!w.relay_order_modal.as_ref().unwrap().model_menu_open);
            assert!(w.dismiss_top_overlay(cx));
            assert!(w.relay_order_modal.is_none());
            w.account_view_mode = AccountViewMode::Table;
            cx.notify();
            w.accounts_sub_tab = AccountsSubTab::AutoRelay;
            cx.notify();
            w.accounts_sub_tab = AccountsSubTab::List;
            cx.notify();
            w.tab = NavTab::Proxies;
            w.proxy_filter_menu_open = true;
            cx.notify();
            assert!(w.dismiss_top_overlay(cx));
            assert!(!w.proxy_filter_menu_open);
            w.tab = NavTab::Routing;
            // 验证独立「出站路由」页面的三栏规则自定义增删、跨栏去重与核心护栏拦截
            w.rule_domain_draft = "*.claude.ai".into();
            w.add_custom_route_rule(RouteRuleTarget::Account, window, cx);
            assert_eq!(w.settings.ide_split_extra_account_domains, "claude.ai");

            w.rule_domain_draft = "accounts.google.com".into();
            w.add_custom_route_rule(RouteRuleTarget::Direct, window, cx);
            w.add_custom_route_rule(RouteRuleTarget::Hop, window, cx);
            assert!(
                w.settings.ide_split_direct_domains.is_empty()
                    && w.settings.ide_split_hop_domains.is_empty(),
                "Google core domain must be rejected from both hop and direct"
            );

            w.rule_domain_draft = "aliyun.com".into();
            w.add_custom_route_rule(RouteRuleTarget::Direct, window, cx);
            assert_eq!(w.settings.ide_split_direct_domains, "aliyun.com");

            // 同域名改入「前置代理」时自动从「本机直连」去重移除
            w.rule_domain_draft = "aliyun.com".into();
            w.add_custom_route_rule(RouteRuleTarget::Hop, window, cx);
            assert!(w.settings.ide_split_direct_domains.is_empty());
            assert_eq!(w.settings.ide_split_hop_domains, "aliyun.com");

            w.remove_custom_route_rule(RouteRuleTarget::Account, "claude.ai", cx);
            assert!(w.settings.ide_split_extra_account_domains.is_empty());
            w.remove_custom_route_rule(RouteRuleTarget::Hop, "aliyun.com", cx);
            assert!(w.settings.ide_split_hop_domains.is_empty());

            // 分别在分流直连兜底、全局模式下渲染三栏目录
            w.settings.ide_split_fallback = "direct".into();
            cx.notify();
            w.settings.ide_route_mode = "global".into();
            cx.notify();

            w.tab = NavTab::Mcp;
            w.mcp_order_expanded = true;
            cx.notify();
            w.tab = NavTab::Acp;
            w.acp_order_expanded = true;
            cx.notify();
            w.tab = NavTab::IdeEnhance;
            cx.notify();
            w.tab = NavTab::Cli;
            cx.notify();
            w.tab = NavTab::Settings;
            for sec in [
                SettingsSection::General,
                SettingsSection::Proxy,
                SettingsSection::Browser,
                SettingsSection::Security,
            ] {
                w.settings_section = sec;
                cx.notify();
            }
            w.tab = NavTab::Events;
            w.events_tab = EventsViewTab::Account;
            cx.notify();
            w.events_tab = EventsViewTab::Proxy;
            cx.notify();

            // 首次初始化向导弹窗打开与关闭渲染验证
            w.open_onboarding_modal(cx);
            assert!(w.onboarding_modal.is_some());
            cx.notify();
            w.close_onboarding_modal(false, cx);
            assert!(w.onboarding_modal.is_none());
            cx.notify();

            // Cockpit Tools 兼容批量导入弹窗打开、快捷路径填入与关闭渲染验证
            w.tab = NavTab::Accounts;
            w.open_import_modal(window, cx);
            assert!(w.import_modal.is_some());
            w.set_import_quick_path("~/.cockpit_tools/accounts", window, cx);
            cx.notify();
            w.import_modal = None;
            cx.notify();
        });
    })
    .unwrap();
}
