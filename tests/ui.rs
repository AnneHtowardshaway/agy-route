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
    AccountFilterMenu, AccountModelFilter, AccountStatusFilter, AccountTierFilter,
    AccountViewMode, AccountsSubTab, EventsViewTab, NavTab, SettingsSection, Toast, ToastKind,
    Workspace,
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
