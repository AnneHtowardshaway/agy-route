use gpui_kit::component::Root;
use gpui_kit::{AppContext as _, TestAppContext};

use agy_route::bridge::listener::{BridgeStatusSnapshot, IdeRouterSnapshot, RecentHostHit};
use agy_route::bridge::split::RouteRuleTarget;
use agy_route::core::autoswitch::AutoSwitchStatus;
use agy_route::core::models::{
    AccountRecord, AppSettings, BridgeMode, BrowserRegistrySummary, DeviceProfile, HopStatus,
    ModelQuota, OAuthToken, ProxyNode, QuotaBucket, QuotaGroup, QuotaSnapshot, SwitchEvent,
};
use agy_route::daemon::FullStateSnapshot;
use agy_route::ui::theme;
use agy_route::ui::workspace::{
    AccountFilterMenu, AccountModelFilter, AccountSortDir, AccountSortMode, AccountStatusFilter,
    AccountTierFilter, AccountViewMode, AccountsSubTab, EventsViewTab, NavTab, SettingsSection,
    Toast, ToastKind, Workspace,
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
        starred: false,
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
        weekly_anchor_state: Default::default(),
        hop_status: HopStatus {
            addr: "127.0.0.1:10808".into(),
            online: true,
            latency_ms: Some(1),
            checked_at: 1770000100,
        },
        camoufox: Default::default(),
        gemini_bridge: Default::default(),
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
            w.tab = NavTab::GeminiBridge;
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

            // 账号一键遮蔽（隐私模式）：明文 -> 遮蔽全视图/弹窗/事件渲染 -> 恢复明文验证
            w.events.push(SwitchEvent {
                id: 1,
                account_id: "a1".into(),
                email: "pro-user@gmail.com".into(),
                target: "ide".into(),
                proxy_id: Some("p1".into()),
                local_port: Some(10900),
                success: true,
                message: "已切换 ide -> pro-user@gmail.com (demo-us-node)".into(),
                created_at: 1770000120,
            });
            w.accounts[0].notes = "主力自续 2027-06".into();
            w.accounts[0].browser_profile_dir = Some("/tmp/pro-user-cfx-a1".into());
            w.settings.auto_switch_order = vec!["a1".into()];

            assert!(!w.is_privacy_masked());
            assert_eq!(w.display_email("pro-user@gmail.com"), "pro-user@gmail.com");
            assert_eq!(w.display_account_notes("主力自续"), "主力自续");

            w.toggle_privacy_mask(cx);
            assert!(w.is_privacy_masked());
            assert_eq!(w.display_email("pro-user@gmail.com"), "pr***@g***.com");
            assert_eq!(w.display_short_label("", "pro-user@gmail.com"), "pr***");
            assert_eq!(w.display_short_label("a", "pro-user@gmail.com"), "a");
            assert_eq!(w.display_account_notes("主力自续"), "••••••");
            assert_eq!(
                w.display_sensitive_id("c0b08007-f661-4100-855f-288c9348111e"),
                "••••111e"
            );
            assert_eq!(
                w.display_text_redacted("已切换 ide -> pro-user@gmail.com (127.0.0.1:18921)"),
                "已切换 ide -> pr***@g***.com (127.0.0.1:18921)"
            );

            // 遮蔽态下底层账号搜索过滤仍应精确命中真实邮箱
            w.search_query = "pro-user@gmail.com".into();
            assert_eq!(w.filtered_accounts().len(), 1);
            w.search_query.clear();

            // 遮蔽态下遍历所有导航页与关键弹窗渲染
            w.expanded_proxy_bindings.insert("p1".into());
            for tab in [
                NavTab::Dashboard,
                NavTab::Accounts,
                NavTab::Proxies,
                NavTab::Routing,
                NavTab::Mcp,
                NavTab::GeminiBridge,
                NavTab::IdeEnhance,
                NavTab::Settings,
                NavTab::Events,
            ] {
                w.tab = tab;
                cx.notify();
            }
            w.account_view_mode = AccountViewMode::Grid;
            w.tab = NavTab::Accounts;
            cx.notify();
            w.open_account_manage_modal("a1".into(), window, cx);
            assert!(w.account_manage_modal.is_some());
            cx.notify();
            w.close_account_manage_modal(cx);

            w.open_relay_order_modal(window, cx);
            assert!(w.relay_order_modal.is_some());
            cx.notify();
            w.close_relay_order_modal(cx);

            // 再次切换恢复明文
            w.toggle_privacy_mask(cx);
            assert!(!w.is_privacy_masked());
            assert_eq!(w.display_email("pro-user@gmail.com"), "pro-user@gmail.com");
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn privacy_mask_renders_each_tab_and_modal_without_panic(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::install(false, cx);
    });

    let win = cx.add_window(|window, cx| {
        let ws = cx.new(|cx| Workspace::new(None, window, cx));
        Root::new(ws, window, cx)
    });

    let mut snap = FullStateSnapshot {
        accounts: vec![AccountRecord {
            id: "a1".into(),
            email: "secret.alpha@company.io".into(),
            name: Some("Alpha".into()),
            token: OAuthToken {
                project_id: Some("gcp-secret-project-99".into()),
                ..Default::default()
            },
            bound_proxy_id: Some("p1".into()),
            browser_profile_dir: Some("/tmp/secret-alpha-cfx-a1".into()),
            device_profile: DeviceProfile::generate(),
            quota: Some(QuotaSnapshot {
                subscription_tier: Some("PRO".into()),
                ..Default::default()
            }),
            disabled: false,
            disabled_reason: None,
            created_at: 1770000000,
            last_used_at: None,
            notes: "公司主号 13800000000".into(),
            cli_alias: String::new(),
            starred: false,
        }],
        proxies: vec![ProxyNode {
            id: "p1".into(),
            name: "us-clean-1".into(),
            local_port: 10901,
            upstream_url: "socks5://u:p@203.0.113.11:12324".into(),
            local_hop: None,
            prefer_ipv6_local_dns: false,
            nature: "US 家宽".into(),
            enabled: true,
            bridge_mode: BridgeMode::Managed,
            external_port: None,
            country_code: Some("US".into()),
            isp: Some("ISP".into()),
            external_relay: None,
            source: "manual".into(),
            last_egress_ip: Some("203.0.113.11".into()),
            last_latency_ms: Some(120),
            hk_redirected: Some(false),
            last_checked_at: Some(1770000000),
            last_error: None,
            notes: String::new(),
        }],
        bridges: vec![],
        ide_router: IdeRouterSnapshot::default(),
        auto_switch: AutoSwitchStatus::default(),
        recommended_next: None,
        ide_shortcut_installed: false,
        autostart_enabled: false,
        cli_shims: Default::default(),
        cli_statusline: Default::default(),
        mcp_config: Default::default(),
        acp_config: Default::default(),
        acp_live_sessions: vec![],
        hop_status: HopStatus::default(),
        camoufox: Default::default(),
        gemini_bridge: Default::default(),
        running_browser_profiles: Default::default(),
        detected_antigravity: Default::default(),
        detected_agy_cli: None,
        ide_runtime: Default::default(),
        detected_local_hops: vec![],
        browser_registry: BrowserRegistrySummary::default(),
        events: vec![SwitchEvent {
            id: 7,
            account_id: "a1".into(),
            email: "secret.alpha@company.io".into(),
            target: "ide".into(),
            proxy_id: Some("p1".into()),
            local_port: Some(10901),
            success: true,
            message: "已切换 ide -> secret.alpha@company.io (us-clean-1)".into(),
            created_at: 1770000200,
        }],
        settings: AppSettings::default(),
        weekly_anchor_state: Default::default(),
        active_keyring_email: Some("secret.alpha@company.io".into()),
        active_agy_installation_id: None,
    };
    snap.settings.privacy_mask_accounts = true;
    snap.settings.auto_switch_order = vec!["a1".into()];

    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.apply_snapshot(snap, window, cx);
            w.expanded_proxy_bindings.insert("p1".into());
            assert!(w.is_privacy_masked());
        });
    })
    .unwrap();
    cx.run_until_parked();

    for tab in [
        NavTab::Dashboard,
        NavTab::Accounts,
        NavTab::Proxies,
        NavTab::Routing,
        NavTab::Acp,
        NavTab::Mcp,
        NavTab::GeminiBridge,
        NavTab::IdeEnhance,
        NavTab::Cli,
        NavTab::Settings,
        NavTab::Events,
    ] {
        win.update(cx, |root, window, cx| {
            let ws = root.view().clone().downcast::<Workspace>().unwrap();
            ws.update(cx, |w, cx| {
                w.switch_tab(tab, window, cx);
            });
        })
        .unwrap();
        cx.run_until_parked();
    }

    // 遮蔽态下逐个真实渲染账号管理弹窗、顺位编排弹窗与初始化向导
    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.account_view_mode = AccountViewMode::Table;
            w.switch_tab(NavTab::Accounts, window, cx);
            w.open_account_manage_modal("a1".into(), window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.close_account_manage_modal(cx);
            w.open_relay_order_modal(window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.close_relay_order_modal(cx);
            w.active_keyring_email = Some("unimported.user@gmail.com".into());
            w.open_onboarding_modal(cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn toast_long_error_wraps_redacts_and_gemini_bridge_banner_renders(cx: &mut TestAppContext) {
    use std::time::{Duration, Instant};

    // 1. 验证 Toast 自动消失时长分级与悬停暂停逻辑
    assert_eq!(Toast::ttl_for(ToastKind::Ok, "已复制"), Duration::from_secs(6));
    assert_eq!(
        Toast::ttl_for(ToastKind::Err, "节点不存在"),
        Duration::from_secs(10)
    );
    let long_err = "Gemini Bridge 隧道启动失败: gemini-bridge: Cloudflare rate-limited Quick Tunnel requests (HTTP 429). Please wait a few minutes and retry, or configure a Named Tunnel for user@example.com.";
    assert_eq!(
        Toast::ttl_for(ToastKind::Err, long_err),
        Duration::from_secs(18)
    );
    assert!(Toast::should_use_wide_box(long_err, 620.0, true));
    assert!(!Toast::should_use_wide_box("已复制", 620.0, false));
    assert!(Toast::should_use_wide_box("第一行\n第二行", 620.0, false));

    let mut hovered_toast = Toast::new(ToastKind::Err, long_err.to_string());
    let past = Instant::now() - Duration::from_secs(1);
    hovered_toast.expires_at = past;
    hovered_toast.hovered = true;
    assert!(!hovered_toast.is_expired(Instant::now()));
    hovered_toast.hovered = false;
    assert!(hovered_toast.is_expired(Instant::now()));

    // 2. 在真实 Headless GPUI 窗口渲染长报错 Toast、多行报错、遮蔽态与 Web 桥接页错误横幅
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::install(false, cx);
    });

    let win = cx.add_window(|window, cx| {
        let ws = cx.new(|cx| Workspace::new(None, window, cx));
        Root::new(ws, window, cx)
    });

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            // 渲染截图同款 Cloudflare 429 超长错误提示
            w.set_toast(ToastKind::Err, long_err);
            w.tab = NavTab::GeminiBridge;
            w.gemini_bridge.service_running = false;
            w.gemini_bridge.last_error = Some(
                "gemini-bridge: Cloudflare rate-limited Quick Tunnel requests (HTTP 429). Retry later or use Named Tunnel.".into(),
            );
            w.gemini_bridge.recent_logs = vec![
                "[agy-route] 正在启动 Gemini Bridge 隧道 (127.0.0.1:47645, 审批等待 30s)...".into(),
                "gemini-bridge: Cloudflare rate-limited Quick Tunnel requests (HTTP 429). Retry later or use Named Tunnel.".into(),
            ];
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    // 像素级实证 1：长报错 Toast 必须在容器内真实折成多行且无横向溢出
    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        let (bounds, max_off) = ws.read_with(cx, |w, _| {
            let t = w.toast.as_ref().expect("long err toast");
            (t.scroll_handle.bounds(), t.scroll_handle.max_offset())
        });
        let w_px = f32::from(bounds.size.width);
        let h_px = f32::from(bounds.size.height);
        let max_x = f32::from(max_off.x);
        assert!(
            w_px > 120.0 && w_px <= 540.0,
            "长报错文本区宽度应在约束范围内，实测 {w_px}"
        );
        assert!(
            h_px >= 36.0 && h_px <= 220.0,
            "长报错应自动折成至少 2 行且未塌缩，实测高度 {h_px}"
        );
        assert!(
            max_x <= 1.0,
            "长报错不得横向溢出，实测 max_offset.x = {max_x}"
        );
    })
    .unwrap();

    // 像素级实证 2：含超长无空格 URL 的报错（防长单词顶破右边界）
    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.set_toast(
                ToastKind::Err,
                "请求失败: https://extremely-long-quick-tunnel-subdomain-1234567890-abcdefghijk-lmnopqrstuv.trycloudflare.com/api/v1/very/long/endpoint/without/any/spaces/at/all?token=redacted&retry=429",
            );
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        let (bounds, max_off) = ws.read_with(cx, |w, _| {
            let t = w.toast.as_ref().expect("url err toast");
            (t.scroll_handle.bounds(), t.scroll_handle.max_offset())
        });
        let h_px = f32::from(bounds.size.height);
        let max_x = f32::from(max_off.x);
        assert!(
            h_px >= 36.0,
            "超长无空格 URL 也应多行折行展示，实测高度 {h_px}"
        );
        assert!(
            max_x <= 1.0,
            "超长无空格 URL 不得横向溢出，实测 max_offset.x = {max_x}"
        );
    })
    .unwrap();

    // 开启隐私遮蔽 + 渲染 14 行超长多行报错与已复制态，验证脱敏、高度封顶 220px 且可纵向滚动
    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.settings.privacy_mask_accounts = true;
            assert!(!w.display_text_redacted(long_err).contains("user@example.com"));
            let multiline_err = (1..=14)
                .map(|i| format!("第 {i} 行详细错误堆栈: https://very-long-quick-tunnel-host-{i}.trycloudflare.com/mcp"))
                .collect::<Vec<_>>()
                .join("\n");
            w.set_toast(ToastKind::Err, multiline_err);
            if let Some(ref mut t) = w.toast {
                t.copied_at = Some(Instant::now());
            }
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        let (bounds, max_off) = ws.read_with(cx, |w, _| {
            let t = w.toast.as_ref().expect("multiline err toast");
            (t.scroll_handle.bounds(), t.scroll_handle.max_offset())
        });
        let h_px = f32::from(bounds.size.height);
        let max_y = f32::from(max_off.y);
        assert!(
            h_px >= 200.0 && h_px <= 221.0,
            "14 行超长报错应封顶在 max_h=220px 内，实测 {h_px}"
        );
        assert!(
            max_y > 20.0,
            "14 行超长报错应支持纵向滚动查看全部内容，实测 max_offset.y = {max_y}"
        );
    })
    .unwrap();

    // 验证 Esc (dismiss_top_overlay) 先关弹窗、再关 Toast，并实测紧凑成功提示不会塌缩
    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.open_onboarding_modal(cx);
            assert!(w.dismiss_top_overlay(cx));
            assert!(w.onboarding_modal.is_none());
            assert!(w.toast.is_some());
            assert!(w.dismiss_top_overlay(cx));
            assert!(w.toast.is_none());
            assert!(!w.dismiss_top_overlay(cx));

            // 紧凑成功提示渲染验证
            w.set_toast(ToastKind::Ok, "已复制");
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        let (bounds, _max_off) = ws.read_with(cx, |w, _| {
            let t = w.toast.as_ref().expect("short ok toast");
            (t.scroll_handle.bounds(), t.scroll_handle.max_offset())
        });
        let w_px = f32::from(bounds.size.width);
        let h_px = f32::from(bounds.size.height);
        assert!(
            w_px >= 20.0 && w_px <= 220.0,
            "短成功提示应保持紧凑宽度，实测 {w_px}"
        );
        assert!(
            h_px >= 16.0 && h_px <= 36.0,
            "短成功提示应保持单行正常高度不塌缩，实测 {h_px}"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn starred_location_export_and_weekly_anchor_ui_work(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::install(false, cx);
    });

    let win = cx.add_window(|window, cx| {
        let ws = cx.new(|cx| Workspace::new(None, window, cx));
        Root::new(ws, window, cx)
    });

    let mk_acc = |id: &str, email: &str, starred: bool, code: Option<&str>, val: bool, banned: bool| {
        AccountRecord {
            id: id.into(),
            email: email.into(),
            name: None,
            token: OAuthToken {
                access_token: "at-demo".into(),
                refresh_token: format!("1//0gDEMO_RT_{id}"),
                expiry_timestamp: 0,
                id_token: None,
                project_id: Some("proj-demo".into()),
                oauth_client_key: None,
            },
            bound_proxy_id: None,
            browser_profile_dir: None,
            device_profile: DeviceProfile::generate(),
            quota: Some(QuotaSnapshot {
                subscription_tier: Some("PRO".into()),
                validation_required: val,
                is_forbidden: banned,
                ide_ineligible: val || banned || code.is_some(),
                ineligible_reason_code: code.map(ToOwned::to_owned),
                ..Default::default()
            }),
            disabled: false,
            disabled_reason: None,
            created_at: 1,
            last_used_at: None,
            notes: String::new(),
            cli_alias: String::new(),
            starred,
        }
    };

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.accounts = vec![
                mk_acc("a-loc", "loc@example.com", false, Some("UNSUPPORTED_LOCATION"), false, false),
                mk_acc("a-star", "star@example.com", true, Some("VALIDATION_REQUIRED"), true, false),
                mk_acc("a-ban", "ban@example.com", false, Some("TOS_VIOLATION"), false, true),
            ];
            assert!(!w.settings.weekly_anchor_enabled);
            assert_eq!(w.count_accounts_for(true, AccountStatusFilter::All, AccountModelFilter::All, AccountTierFilter::All), 1);
            assert_eq!(w.count_accounts_for(false, AccountStatusFilter::Location, AccountModelFilter::All, AccountTierFilter::All), 1);
            assert_eq!(w.count_accounts_for(false, AccountStatusFilter::Validation, AccountModelFilter::All, AccountTierFilter::All), 1);
            assert_eq!(w.count_accounts_for(false, AccountStatusFilter::Banned, AccountModelFilter::All, AccountTierFilter::All), 1);

            // 切到账号列表并打开收藏过滤
            w.tab = NavTab::Accounts;
            w.accounts_sub_tab = AccountsSubTab::List;
            w.account_starred_only = true;
            assert_eq!(w.filtered_accounts().len(), 1);
            assert_eq!(w.filtered_accounts()[0].id, "a-star");

            // 切回全部，检查收藏账号排在同状态组前面，且支持隐私遮蔽导出弹窗 + Esc 关闭
            w.account_starred_only = false;
            let ordered_ids: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(ordered_ids, vec!["a-star", "a-loc", "a-ban"]);

            w.settings.privacy_mask_accounts = true;
            w.open_export_single_modal("a-star".into(), cx);
            assert!(w.export_modal.is_some());
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            // Esc 关闭导出弹窗
            assert!(w.dismiss_top_overlay(cx));
            assert!(w.export_modal.is_none());

            // 切到「自动接力与巡检」子页渲染「固定刷新周额」卡片（含 weekly 模式展开星期与时段）
            w.accounts_sub_tab = AccountsSubTab::AutoRelay;
            w.settings.weekly_anchor_mode = "both".into();
            w.weekly_anchor_confirm_run = true;
            w.weekly_anchor_confirm_account_id = Some("a-star".into());
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            assert!(w.dismiss_top_overlay(cx));
            assert!(!w.weekly_anchor_confirm_run);
            assert!(w.weekly_anchor_confirm_account_id.is_none());
            // 切回表格视图验证无 panic
            w.accounts_sub_tab = AccountsSubTab::List;
            w.account_view_mode = AccountViewMode::Table;
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn responsive_viewports_and_appearance_presets_render_without_panic(cx: &mut TestAppContext) {
    use agy_route::ui::layout::ResponsiveLayout;
    use agy_route::ui::theme::{ThemeAccent, ThemeModePref, ThemePreset, UiDensity};

    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::install(false, cx);
    });

    let win = cx.add_window(|window, cx| {
        let ws = cx.new(|cx| Workspace::new(None, window, cx));
        Root::new(ws, window, cx)
    });

    // 验证全部主题模式、4 套预设、6 强调色与 2 种密度在「外观与主题」及隐私遮蔽下零 panic
    for mode in ThemeModePref::ALL {
        for preset in ThemePreset::ALL {
            win.update(cx, |root, _window, cx| {
                let ws = root.view().clone().downcast::<Workspace>().unwrap();
                ws.update(cx, |w, cx| {
                    w.system_dark = true;
                    w.tab = NavTab::Settings;
                    w.settings_section = SettingsSection::Appearance;
                    w.settings.privacy_mask_accounts = mode == ThemeModePref::System;
                    let accent = if preset == ThemePreset::Indigo {
                        ThemeAccent::Indigo
                    } else if preset == ThemePreset::Paper {
                        ThemeAccent::Amber
                    } else {
                        ThemeAccent::Neutral
                    };
                    let density = if mode == ThemeModePref::Dark {
                        UiDensity::Compact
                    } else {
                        UiDensity::Comfortable
                    };
                    w.set_appearance(Some(mode), Some(preset), Some(accent), Some(density), cx);
                });
            })
            .unwrap();
            cx.run_until_parked();
        }
    }

    // 验证全部强调色与 CodexBar 配额条样式/着色/重置格式及 Floating HUD 只读状态都能正常渲染
    for accent in ThemeAccent::ALL {
        win.update(cx, |root, _window, cx| {
            let ws = root.view().clone().downcast::<Workspace>().unwrap();
            ws.update(cx, |w, cx| {
                w.set_appearance(None, None, Some(accent), None, cx);
            });
        })
        .unwrap();
        cx.run_until_parked();
    }

    use agy_route::core::floating_hud::{FloatingHudConfig, FloatingHudStatus};
    use agy_route::ui::theme::{QuotaBarStyle, QuotaColorMode, QuotaResetFormat};
    for bar in QuotaBarStyle::ALL {
        for color_mode in QuotaColorMode::ALL {
            for reset_fmt in QuotaResetFormat::ALL {
                win.update(cx, |root, _window, cx| {
                    let ws = root.view().clone().downcast::<Workspace>().unwrap();
                    ws.update(cx, |w, cx| {
                        w.tab = NavTab::Settings;
                        w.settings_section = SettingsSection::Appearance;
                        w.floating_hud = FloatingHudStatus {
                            supported: true,
                            detected: true,
                            running: true,
                            config: Some(FloatingHudConfig {
                                visible: true,
                                theme: "pewter".into(),
                                dark_theme: "bamboo".into(),
                                light_theme: "pewter".into(),
                                follow_host_theme: true,
                                last_host_tone: "dark".into(),
                                style_mode: "aurora".into(),
                                collapsed_style: "e05".into(),
                                hover_morph: "m4".into(),
                                position_preset: "top_center".into(),
                                opacity: Some(0.94),
                            }),
                            error: None,
                        };
                        w.set_quota_display(Some(bar), Some(color_mode), Some(reset_fmt), cx);
                    });
                })
                .unwrap();
                cx.run_until_parked();
            }
        }
    }

    // 验证一键应用 Floating HUD 只读映射（dark + bamboo -> graphite + emerald）
    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.apply_floating_hud_theme_once(cx);
            assert_eq!(w.settings.theme, "dark");
            assert_eq!(w.settings.theme_preset, "graphite");
            assert_eq!(w.settings.theme_accent, "emerald");
        });
    })
    .unwrap();
    cx.run_until_parked();

    // 验证 TrayTitleMode 全模式、托盘隐私脱敏以及 Routing / Settings(Proxy,Browser) / IDE / CLI 渲染零 panic
    use agy_route::ui::theme::TrayTitleMode;
    use agy_route::ui::tray::build_tray_view_model;
    use agy_route::ui::workspace::{CardMenuTarget, InlineNoteTarget};
    for tm in TrayTitleMode::ALL {
        win.update(cx, |root, window, cx| {
            let ws = root.view().clone().downcast::<Workspace>().unwrap();
            ws.update(cx, |w, cx| {
                w.set_tray_title_mode(tm, cx);
                w.accounts = vec![AccountRecord {
                    id: "tray-a1".into(),
                    email: "secret-owner@gmail.com".into(),
                    name: Some("Owner".into()),
                    token: OAuthToken::default(),
                    bound_proxy_id: Some("tray-p1".into()),
                    browser_profile_dir: None,
                    device_profile: DeviceProfile::generate(),
                    quota: Some(QuotaSnapshot {
                        subscription_tier: Some("PRO".into()),
                        quota_groups: vec![QuotaGroup {
                            display_name: "Gemini Models".into(),
                            description: None,
                            buckets: vec![
                                QuotaBucket {
                                    bucket_id: "gemini-5h".into(),
                                    window: "5h".into(),
                                    remaining_fraction: 0.88,
                                    reset_time: String::new(),
                                    display_name: None,
                                },
                                QuotaBucket {
                                    bucket_id: "gemini-weekly".into(),
                                    window: "weekly".into(),
                                    remaining_fraction: 0.61,
                                    reset_time: String::new(),
                                    display_name: None,
                                },
                            ],
                        }],
                        ..Default::default()
                    }),
                    cli_alias: String::new(),
                    starred: true,
                    disabled: false,
                    disabled_reason: None,
                    notes: String::new(),
                    created_at: 0,
                    last_used_at: None,
                }];
                w.proxies = vec![ProxyNode {
                    id: "tray-p1".into(),
                    name: "us-static".into(),
                    local_port: 10901,
                    upstream_url: "socks5://127.0.0.1:1080".into(),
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
                    last_egress_ip: Some("203.0.113.10".into()),
                    last_latency_ms: Some(120),
                    hk_redirected: Some(false),
                    last_checked_at: None,
                    last_error: None,
                    notes: String::new(),
                }];
                w.active_keyring_email = Some("secret-owner@gmail.com".into());
                w.ide_router = IdeRouterSnapshot {
                    port: 18921,
                    listening: true,
                    proxy_name: Some("us-static".into()),
                    ..Default::default()
                };
                w.settings.privacy_mask_accounts = true;
                let snap = w.build_tray_snapshot();
                let vm = build_tray_view_model(&snap);
                assert!(!vm.status_line.contains("secret-owner@gmail.com"));
                assert!(!vm.tooltip.contains("secret-owner@gmail.com"));
                assert!(!vm.quick_switch_items[0].1.contains("secret-owner@gmail.com"));
                match tm {
                    TrayTitleMode::Off => assert!(vm.title.is_none()),
                    TrayTitleMode::Compact => assert_eq!(vm.title.as_deref(), Some("88%")),
                    TrayTitleMode::Dual => assert_eq!(vm.title.as_deref(), Some("5H 88% · W 61%")),
                }

                for tab in [NavTab::Routing, NavTab::IdeEnhance, NavTab::Cli, NavTab::Settings] {
                    w.switch_tab(tab, window, cx);
                }
                for sec in [
                    SettingsSection::Appearance,
                    SettingsSection::Proxy,
                    SettingsSection::Browser,
                ] {
                    w.settings_section = sec;
                    cx.notify();
                }
            });
        })
        .unwrap();
        cx.run_until_parked();
    }

    // 验证多档视口断点参数与所有核心视图（含弹窗钳制）兼容
    let viewports = [
        (760.0, 560.0),
        (1024.0, 720.0),
        (1440.0, 900.0),
        (1920.0, 1080.0),
        (2560.0, 1440.0),
    ];
    for (vw, vh) in viewports {
        let lay = ResponsiveLayout::from_viewport(vw, vh, UiDensity::Comfortable);
        assert!(lay.modal_w(820.0) <= vw - 32.0 + 0.5);
        assert!(lay.modal_max_h(720.0) <= vh - 32.0 + 0.5);
        assert!((1..=4).contains(&lay.account_cols()));
        assert!((1..=4).contains(&lay.proxy_cols()));
        assert!((1..=4).contains(&lay.preset_cols()));
    }
    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            for tab in [
                NavTab::Dashboard,
                NavTab::Accounts,
                NavTab::Proxies,
                NavTab::GeminiBridge,
                NavTab::Events,
                NavTab::Settings,
            ] {
                w.switch_tab(tab, window, cx);
            }
            w.settings_section = SettingsSection::Appearance;
            w.set_appearance(
                Some(ThemeModePref::System),
                Some(ThemePreset::Graphite),
                Some(ThemeAccent::Emerald),
                Some(UiDensity::Compact),
                cx,
            );
            assert!(w.is_dark());
            assert_eq!(w.theme_preset(), ThemePreset::Graphite);
            assert_eq!(w.theme_accent(), ThemeAccent::Emerald);
            assert_eq!(w.ui_density(), UiDensity::Compact);

            // 验证全局 UI 缩放（80%-150%）同步 rem_size、Theme 字号与响应式断点折算
            w.set_ui_zoom(130, window, cx);
            assert_eq!(w.ui_zoom_pct(), 130);
            assert!((f32::from(window.rem_size()) - 16.0 * 1.3).abs() < 0.1);
            assert_eq!(w.layout.zoom_pct, 130);
            assert!((w.layout.width - w.layout.raw_width / 1.3).abs() < 1.0);
            w.step_ui_zoom(1, window, cx);
            assert_eq!(w.ui_zoom_pct(), 140);
            w.set_ui_zoom(200, window, cx);
            assert_eq!(w.ui_zoom_pct(), 150);
            w.set_ui_zoom(50, window, cx);
            assert_eq!(w.ui_zoom_pct(), 80);
            w.set_ui_zoom(100, window, cx);
            assert!((f32::from(window.rem_size()) - 16.0).abs() < 0.1);

            // 验证账号/代理卡片「··· 更多」菜单与行内备注（含隐私遮蔽防直编铁律）
            w.switch_tab(NavTab::Accounts, window, cx);
            w.settings.privacy_mask_accounts = true;
            w.open_inline_note_editor(InlineNoteTarget::Account("tray-a1".into()), window, cx);
            assert!(
                w.inline_note_editor.is_none(),
                "privacy mask ON must block inline account note editing"
            );
            w.toggle_card_menu(CardMenuTarget::Account("tray-a1".into()), cx);
            assert_eq!(
                w.open_card_menu,
                Some(CardMenuTarget::Account("tray-a1".into()))
            );
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            assert!(w.dismiss_top_overlay(cx));
            assert!(w.open_card_menu.is_none());

            // 关闭隐私遮蔽后可打开账号备注编辑器；若编辑途中再次开启遮蔽必须立即强关防污染
            w.settings.privacy_mask_accounts = false;
            w.open_inline_note_editor(InlineNoteTarget::Account("tray-a1".into()), window, cx);
            assert!(w.inline_note_editor.is_some());
            w.toggle_privacy_mask(cx);
            assert!(
                w.inline_note_editor.is_none(),
                "enabling privacy mask mid-edit must close account inline note editor"
            );

            // 代理备注在隐私遮蔽态下仍可独立编辑与保存，且支持按备注检索
            w.switch_tab(NavTab::Proxies, window, cx);
            w.toggle_card_menu(CardMenuTarget::Proxy("tray-p1".into()), cx);
            w.open_inline_note_editor(InlineNoteTarget::Proxy("tray-p1".into()), window, cx);
            if let Some(ref editor) = w.inline_note_editor {
                editor
                    .input
                    .update(cx, |s, cx| s.set_value("住宅专线节点", window, cx));
            }
            w.save_inline_note(cx);
            assert_eq!(w.proxies[0].notes, "住宅专线节点");
            assert!(w.inline_note_editor.is_none());
            w.open_inline_note_editor(InlineNoteTarget::Proxy("tray-p1".into()), window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn account_sorting_modes_custom_order_and_privacy_work(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::install(false, cx);
    });

    let win = cx.add_window(|window, cx| {
        let ws = cx.new(|cx| Workspace::new(None, window, cx));
        Root::new(ws, window, cx)
    });

    let mk_acc = |id: &str,
                  email: &str,
                  starred: bool,
                  r5h: Option<&str>,
                  rw: Option<&str>,
                  claude_w: Option<&str>| {
        let mut g_buckets = Vec::new();
        if let Some(rt) = r5h {
            g_buckets.push(QuotaBucket {
                bucket_id: "gemini-5h".into(),
                window: "5h".into(),
                remaining_fraction: 0.5,
                reset_time: rt.into(),
                display_name: None,
            });
        }
        if let Some(rt) = rw {
            g_buckets.push(QuotaBucket {
                bucket_id: "gemini-weekly".into(),
                window: "weekly".into(),
                remaining_fraction: 0.6,
                reset_time: rt.into(),
                display_name: None,
            });
        }
        let mut groups = vec![QuotaGroup {
            display_name: "Gemini".into(),
            description: None,
            buckets: g_buckets,
        }];
        if let Some(rt) = claude_w {
            groups.push(QuotaGroup {
                display_name: "Claude".into(),
                description: None,
                buckets: vec![QuotaBucket {
                    bucket_id: "3p-weekly".into(),
                    window: "weekly".into(),
                    remaining_fraction: 0.8,
                    reset_time: rt.into(),
                    display_name: None,
                }],
            });
        }
        AccountRecord {
            id: id.into(),
            email: email.into(),
            name: None,
            token: OAuthToken {
                access_token: "at-demo".into(),
                refresh_token: format!("1//0gDEMO_{id}"),
                expiry_timestamp: 0,
                id_token: None,
                project_id: Some("proj-demo".into()),
                oauth_client_key: None,
            },
            bound_proxy_id: None,
            browser_profile_dir: None,
            device_profile: DeviceProfile::generate(),
            quota: Some(QuotaSnapshot {
                subscription_tier: Some("PRO".into()),
                quota_groups: groups,
                ..Default::default()
            }),
            disabled: false,
            disabled_reason: None,
            created_at: 1,
            last_used_at: None,
            notes: String::new(),
            cli_alias: String::new(),
            starred,
        }
    };

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.tab = NavTab::Accounts;
            w.accounts_sub_tab = AccountsSubTab::List;
            w.accounts = vec![
                // a-late: 最晚 5h & 最晚周额，收藏，设为当前生效
                mk_acc(
                    "a-late",
                    "late@example.com",
                    true,
                    Some("2026-12-31T16:00:00Z"),
                    Some("2027-01-08T00:00:00Z"),
                    None,
                ),
                // a-soon: 最早 5h & 最早周额，非收藏
                mk_acc(
                    "a-soon",
                    "soon@example.com",
                    false,
                    Some("2026-12-31T11:00:00Z"),
                    Some("2027-01-02T00:00:00Z"),
                    None,
                ),
                // a-tie-1 & a-tie-2: 相同 5h，验证 tie-breaker（收藏优先）
                mk_acc(
                    "a-tie-plain",
                    "a-plain@example.com",
                    false,
                    Some("2026-12-31T13:00:00Z"),
                    Some("2027-01-04T00:00:00Z"),
                    None,
                ),
                mk_acc(
                    "a-tie-star",
                    "z-star@example.com",
                    true,
                    Some("2026-12-31T13:00:00Z"),
                    None,
                    // 带 Claude 周额但无 Gemini 周额 -> 周额排序仍应视作缺失沉底
                    Some("2027-01-01T00:00:00Z"),
                ),
                // a-missing: 5h 为 1970 哨兵、周额为空 -> 升降序均必须沉底
                mk_acc(
                    "a-missing",
                    "missing@example.com",
                    false,
                    Some("1970-01-01T00:00:00Z"),
                    Some(""),
                    None,
                ),
                // a-bad: 5h 为非法文本、周额为垃圾 -> 升降序均必须沉底
                mk_acc(
                    "a-bad",
                    "bad@example.com",
                    false,
                    Some("not-a-date"),
                    Some("???"),
                    None,
                ),
            ];
            w.active_keyring_email = Some("late@example.com".into());

            // 1) 智能排序（默认）：生效中置顶，其余收藏优先，再按邮箱
            assert_eq!(w.account_sort_mode(), AccountSortMode::Smart);
            let smart_ids: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(
                smart_ids,
                vec!["a-late", "a-tie-star", "a-tie-plain", "a-bad", "a-missing", "a-soon"]
            );

            // 2) 5H 刷新时间升序（最快优先）：无效/哨兵沉底，同值按智能 tie-breaker（收藏优先）
            w.set_account_sort_mode(AccountSortMode::Reset5h, cx);
            assert_eq!(w.account_sort_dir(), AccountSortDir::Asc);
            let h_asc: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(
                h_asc,
                vec!["a-soon", "a-tie-star", "a-tie-plain", "a-late", "a-bad", "a-missing"]
            );

            // 3) 5H 刷新时间降序（最晚优先）：有效倒序，无效/哨兵依然稳居末尾！
            w.toggle_account_sort_dir(cx);
            assert_eq!(w.account_sort_dir(), AccountSortDir::Desc);
            let h_desc: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(
                h_desc,
                vec!["a-late", "a-tie-star", "a-tie-plain", "a-soon", "a-bad", "a-missing"]
            );

            // 4) 周额刷新时间升序 / 降序（a-tie-star 只有 Claude 周额，不可污染 Gemini 周额，应与 missing/bad 一起沉底）
            w.toggle_account_sort_dir(cx); // 切回 Asc
            w.set_account_sort_mode(AccountSortMode::ResetWeekly, cx);
            let w_asc: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(
                w_asc,
                vec!["a-soon", "a-tie-plain", "a-late", "a-tie-star", "a-bad", "a-missing"]
            );
            w.toggle_account_sort_dir(cx); // Desc
            let w_desc: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(
                w_desc,
                vec!["a-late", "a-tie-plain", "a-soon", "a-tie-star", "a-bad", "a-missing"]
            );

            // 5) 自定义排序：置顶非生效非收藏账号、上下移动、筛选子集内交换、新导入账号衔接末尾
            w.set_account_sort_mode(AccountSortMode::Custom, cx);
            w.move_account_custom_order_to_top("a-soon", cx);
            let c1: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(c1[0], "a-soon");
            assert_eq!(c1[1], "a-late");

            w.move_account_custom_order("a-soon", 1, cx);
            let c2: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(c2[0], "a-late");
            assert_eq!(c2[1], "a-soon");

            // 仅看收藏筛选子集内下移与置顶：均在可见范围内生效，不跨越上方隐藏账号
            // 先将非收藏账号 a-soon 放回首位，构造“上方存在隐藏账号”的筛选场景：[a-soon(隐), a-late(显), a-tie-star(显), ...]
            w.move_account_custom_order_to_top("a-soon", cx);
            assert_eq!(w.filtered_accounts()[0].id, "a-soon");
            w.account_starred_only = true;
            assert_eq!(
                w.filtered_accounts().iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
                vec!["a-late", "a-tie-star"]
            );
            // 可见首位调用置顶应为 no-op，不能越过上方隐藏的 a-soon
            w.move_account_custom_order_to_top("a-late", cx);
            // 可见第 2 项置顶：移至可见首位（a-late 之前），但不跨越隐藏的 a-soon
            w.move_account_custom_order_to_top("a-tie-star", cx);
            assert_eq!(
                w.filtered_accounts().iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
                vec!["a-tie-star", "a-late"]
            );
            // 再通过下移验证可见邻居交换
            w.move_account_custom_order("a-tie-star", 1, cx);
            assert_eq!(
                w.filtered_accounts().iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
                vec!["a-late", "a-tie-star"]
            );
            w.account_starred_only = false;
            let full_after_filtered_ops: Vec<&str> =
                w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(full_after_filtered_ops[0], "a-soon");
            assert_eq!(full_after_filtered_ops[1], "a-late");
            assert_eq!(full_after_filtered_ops[2], "a-tie-star");

            // 新导入账号不在 account_custom_order 中 -> 稳定追加在末尾
            w.accounts.push(mk_acc(
                "a-new",
                "new@example.com",
                false,
                Some("2026-12-31T10:30:00Z"),
                None,
                None,
            ));
            let with_new: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(with_new.last().copied(), Some("a-new"));

            // 开启隐私遮蔽 + 打开排序下拉菜单 + Grid 渲染
            w.settings.privacy_mask_accounts = true;
            w.account_filter_menu = Some(AccountFilterMenu::Sort);
            w.account_view_mode = AccountViewMode::Grid;
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            // Esc 关闭排序菜单
            assert!(w.dismiss_top_overlay(cx));
            assert!(w.account_filter_menu.is_none());

            // 切换 Table 视图并验证三种全局时间格式偏好（countdown / clock / both）均可正常渲染
            w.account_view_mode = AccountViewMode::Table;
            w.settings.quota_reset_format = "clock".into();
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.settings.quota_reset_format = "both".into();
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.settings.quota_reset_format = "countdown".into();
            // 恢复默认排序：清空自定义顺位并回到 Smart
            w.reset_account_custom_order(cx);
            assert!(w.settings.account_custom_order.is_empty());
            assert_eq!(w.account_sort_mode(), AccountSortMode::Smart);
            w.set_account_sort_mode(AccountSortMode::Reset5h, cx);
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn starred_and_location_filters_work_and_render_cleanly(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        agy_route::ui::theme::install(false, cx);
    });

    let win = cx.add_window(|window, cx| {
        let ws = cx.new(|cx| Workspace::new(None, window, cx));
        Root::new(ws, window, cx)
    });

    let proxy = ProxyNode {
        id: "p1".into(),
        name: "us-clean-1".into(),
        local_port: 10901,
        upstream_url: "socks5://u:p@203.0.113.11:12324".into(),
        local_hop: None,
        prefer_ipv6_local_dns: false,
        nature: "US".into(),
        enabled: true,
        bridge_mode: BridgeMode::Managed,
        external_port: None,
        country_code: Some("US".into()),
        isp: Some("AT&T".into()),
        external_relay: None,
        source: "manual".into(),
        last_egress_ip: Some("203.0.113.11".into()),
        last_latency_ms: Some(120),
        hk_redirected: Some(false),
        last_checked_at: Some(1770000000),
        last_error: None,
        notes: String::new(),
    };

    let make_acc = |id: &str, email: &str, starred: bool, quota: QuotaSnapshot| AccountRecord {
        id: id.into(),
        email: email.into(),
        name: None,
        token: OAuthToken::default(),
        bound_proxy_id: Some("p1".into()),
        browser_profile_dir: None,
        device_profile: DeviceProfile::generate(),
        quota: Some(quota),
        disabled: false,
        disabled_reason: None,
        created_at: 1770000000,
        last_used_at: None,
        notes: String::new(),
        cli_alias: String::new(),
        starred,
    };

    let accounts = vec![
        make_acc(
            "a_unstarred_val",
            "aaa_val@gmail.com",
            false,
            QuotaSnapshot {
                subscription_tier: Some("PRO".into()),
                validation_required: true,
                ide_ineligible: true,
                ineligible_reason_code: Some("VALIDATION_REQUIRED".into()),
                ..Default::default()
            },
        ),
        make_acc(
            "a_starred_val",
            "zzz_val@gmail.com",
            true,
            QuotaSnapshot {
                subscription_tier: Some("PRO".into()),
                validation_required: true,
                ide_ineligible: true,
                ineligible_reason_code: Some("VALIDATION_REQUIRED".into()),
                ..Default::default()
            },
        ),
        make_acc(
            "a_starred_loc",
            "mmm_loc@gmail.com",
            true,
            QuotaSnapshot {
                subscription_tier: Some("PRO".into()),
                ide_ineligible: true,
                ineligible_reason_code: Some("UNSUPPORTED_LOCATION".into()),
                ineligible_reason_message: Some(
                    "Your current account is not eligible for Antigravity, because it is not currently available in your location."
                        .into(),
                ),
                ..Default::default()
            },
        ),
    ];

    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.proxies = vec![proxy.clone()];
            w.accounts = accounts;
            w.switch_tab(NavTab::Accounts, window, cx);

            // 1. 全部异常里收藏号自动排在未收藏号前（即使邮箱字母更靠后）
            w.account_status_filter = agy_route::ui::workspace::AccountStatusFilter::Issue;
            let issue_ids: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(issue_ids, vec!["a_starred_loc", "a_starred_val", "a_unstarred_val"]);

            // 2. 地区受限细化筛选仅命中送中号
            w.account_status_filter = agy_route::ui::workspace::AccountStatusFilter::Location;
            let loc_ids: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(loc_ids, vec!["a_starred_loc"]);

            // 3. 需验证细化筛选仅命中需验证号
            w.account_status_filter = agy_route::ui::workspace::AccountStatusFilter::Validation;
            let val_ids: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(val_ids, vec!["a_starred_val", "a_unstarred_val"]);

            // 4. 收藏过滤覆盖所有收藏号（无论地区受限还是需验证）
            w.account_status_filter = agy_route::ui::workspace::AccountStatusFilter::All;
            w.account_starred_only = true;
            let star_ids: Vec<&str> = w.filtered_accounts().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(star_ids, vec!["a_starred_loc", "a_starred_val"]);

            // 5. 渲染卡片、列表、地区受限详情弹窗与导出凭据弹窗（明文 + 隐私遮蔽）不 panic
            w.open_account_manage_modal("a_starred_loc".into(), window, cx);
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, _window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.close_account_manage_modal(cx);
            for a in &mut w.accounts {
                a.token.refresh_token = "1//0gTEST_EXPORT_TOKEN_1234567890".into();
            }
            w.open_export_single_modal("a_starred_loc".into(), cx);
            w.set_export_format(
                agy_route::core::importer::ExportCredentialFormat::Delimited,
                cx,
            );
            w.settings.privacy_mask_accounts = true;
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.close_export_modal(cx);
            w.settings.privacy_mask_accounts = false;
            w.account_view_mode = AccountViewMode::Table;
            w.switch_tab(NavTab::Accounts, window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();

    // 6. 验证代理有效负载统计（排除已封禁/停用/异常）与选节点排序及代理页渲染
    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            let mut p2 = proxy.clone();
            p2.id = "p2".into();
            p2.name = "us-clean-2".into();
            p2.local_port = 10902;
            w.proxies = vec![proxy.clone(), p2];

            // p1: 1 个健康在用 + 2 个封禁/停用 (active=1, total=3, cleanable_dead=2)
            // p2: 2 个健康在用 (active=2, total=2, cleanable_dead=0)
            let mut healthy1 = w.accounts[0].clone();
            healthy1.id = "h1".into();
            healthy1.email = "h1@gmail.com".into();
            healthy1.bound_proxy_id = Some("p1".into());
            healthy1.disabled = false;
            healthy1.quota = Some(QuotaSnapshot {
                subscription_tier: Some("PRO".into()),
                ..Default::default()
            });
            let mut banned1 = healthy1.clone();
            banned1.id = "b1".into();
            banned1.email = "b1@gmail.com".into();
            banned1.quota = Some(QuotaSnapshot {
                subscription_tier: Some("PRO".into()),
                ban_probe_status: Some("banned".into()),
                is_forbidden: true,
                ..Default::default()
            });
            let mut disabled1 = healthy1.clone();
            disabled1.id = "d1".into();
            disabled1.email = "d1@gmail.com".into();
            disabled1.disabled = true;

            let mut healthy2a = healthy1.clone();
            healthy2a.id = "h2a".into();
            healthy2a.email = "h2a@gmail.com".into();
            healthy2a.bound_proxy_id = Some("p2".into());
            let mut healthy2b = healthy2a.clone();
            healthy2b.id = "h2b".into();
            healthy2b.email = "h2b@gmail.com".into();

            w.accounts = vec![disabled1, banned1, healthy1, healthy2a, healthy2b];

            let st1 = w.proxy_bind_stats("p1");
            assert_eq!(st1.active, 1);
            assert_eq!(st1.total, 3);
            assert_eq!(st1.cleanable_dead, 2);

            let st2 = w.proxy_bind_stats("p2");
            assert_eq!(st2.active, 2);
            assert_eq!(st2.total, 2);
            assert_eq!(st2.cleanable_dead, 0);

            // 选节点排序优先按有效在用数：p1(在用1/共3) 排在 p2(在用2/共2) 前
            let free_ids: Vec<&str> = w
                .available_free_proxies(None)
                .iter()
                .map(|p| p.id.as_str())
                .collect();
            assert_eq!(free_ids, vec!["p1", "p2"]);

            // 展开占号列表顺序：在用排最前，其次封禁，最后停用
            let occ_ids: Vec<&str> = w
                .occupants_for_proxy("p1")
                .iter()
                .map(|a| a.id.as_str())
                .collect();
            assert_eq!(occ_ids, vec!["h1", "b1", "d1"]);

            w.expanded_proxy_bindings.insert("p1".into());
            w.switch_tab(NavTab::Proxies, window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();

    // 7. 验证「新增代理」弹窗智能识别粘贴 v2ray Base64 + IPv6 + #备注 自动拆填与渲染
    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.open_proxy_modal(None, false, window, cx);
            w.apply_smart_proxy_text(
                "socks://ZGVtb191c2VyOnBhc3MxMjM=@[2001:db8:4:1::1]:1080#demo-sg-v6",
                true,
                window,
                cx,
            );
            let pm = w.proxy_modal.as_ref().expect("proxy modal open");
            assert_eq!(pm.host.read(cx).value().as_str(), "2001:db8:4:1::1");
            assert_eq!(pm.port.read(cx).value().as_str(), "1080");
            assert_eq!(pm.username.read(cx).value().as_str(), "demo_user");
            assert_eq!(pm.password.read(cx).value().as_str(), "pass123");
            assert_eq!(pm.name.read(cx).value().as_str(), "demo-sg-v6");
            assert!(pm.smart_hint.as_ref().is_some_and(|(ok, _)| *ok));
            w.proxy_modal = None;
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    // 8. 验证「Web 桥接」三模式切换、表单保存校验、Token 不回显及只读反代模板渲染
    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            use agy_route::core::models::GeminiBridgeTunnelMode;

            w.switch_tab(NavTab::GeminiBridge, window, cx);
            w.set_gemini_bridge_mode(GeminiBridgeTunnelMode::CloudflareNamed, cx);
            w.gb_named_origin_input.update(cx, |st, cx| {
                st.set_value("https://bridge.demo.org/mcp", window, cx);
            });
            w.gb_tunnel_token_input.update(cx, |st, cx| {
                st.set_value("tok_secret_value_123456", window, cx);
            });
            assert!(w.save_gemini_bridge_config(window, cx, true));
            assert_eq!(
                w.settings.gemini_bridge_named_origin,
                "https://bridge.demo.org"
            );
            assert_eq!(
                w.settings.gemini_bridge_tunnel_token,
                "tok_secret_value_123456"
            );
            assert!(w.gb_tunnel_token_input.read(cx).value().is_empty());
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            use agy_route::core::gemini_bridge::GeminiBridgeProbeReport;
            use agy_route::core::models::GeminiBridgeTunnelMode;

            w.set_gemini_bridge_mode(GeminiBridgeTunnelMode::CustomReverseProxy, cx);
            w.settings.gemini_bridge_ssh_tunnel_enabled = true;
            w.gb_custom_origin_input.update(cx, |st, cx| {
                st.set_value("https://mcp.selfhost.dev/mcp/", window, cx);
            });
            w.gb_ssh_target_input.update(cx, |st, cx| {
                st.set_value("deploy@vps.selfhost.dev", window, cx);
            });
            w.gb_ssh_port_input.update(cx, |st, cx| {
                st.set_value("2222", window, cx);
            });
            w.gb_ssh_remote_port_input.update(cx, |st, cx| {
                st.set_value("14764", window, cx);
            });
            assert!(w.save_gemini_bridge_config(window, cx, true));
            assert_eq!(
                w.settings.gemini_bridge_custom_origin,
                "https://mcp.selfhost.dev"
            );
            assert_eq!(w.settings.gemini_bridge_ssh_port, 2222);
            assert_eq!(w.settings.gemini_bridge_ssh_remote_port, 14764);

            w.gb_templates_expanded = true;
            w.gb_template_tab = 0;
            w.gb_probe_report = Some(GeminiBridgeProbeReport {
                local_port: 47645,
                local_port_ok: true,
                local_detail: "本机 127.0.0.1:47645 已监听".into(),
                checked_url: "https://mcp.selfhost.dev/mcp".into(),
                public_ok: true,
                public_status: Some(200),
                public_latency_ms: Some(128),
                public_detail: "HTTPS 证书有效 (128ms)".into(),
                summary: "端到端连通正常 (128ms)".into(),
            });
            cx.notify();
        });
    })
    .unwrap();
    cx.run_until_parked();

    // 9. 验证设置页「加密同步」(.agybundle) 与 ACP Remote SSH 片段渲染不 panic
    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.settings_section = agy_route::ui::workspace::SettingsSection::Sync;
            w.switch_tab(NavTab::Settings, window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();

    win.update(cx, |root, window, cx| {
        let ws = root.view().clone().downcast::<Workspace>().unwrap();
        ws.update(cx, |w, cx| {
            w.acp_snippet_tab = 3;
            w.switch_tab(NavTab::Acp, window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
}
