use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::daemon::BackendCmd;
use crate::ui::layout::zpx;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::theme::{
    QuotaBarStyle, QuotaColorMode, QuotaResetFormat, ThemeAccent, ThemeModePref, ThemePreset,
    TrayTitleMode, UiDensity,
};
use crate::ui::widgets::{
    CpaQuotaBucketRow, CpaQuotaGroupView, format_reset_by_mode, render_cpa_quota_panel, status_dot,
    toggle_switch,
};
use crate::ui::workspace::{
    EventsViewTab, ProxyLogFilter, SettingsSection, ToastKind, Workspace,
};

pub fn render_events(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let q = ws.search_query.trim();

    // 汇总代理转发日志（Antigravity :18921 动态路由 + 所有 :109XX 单号桥接，按时间倒序）
    struct ProxyLogRow {
        port: u16,
        source_label: String,
        proto: String,
        target: String,
        route: String,
        egress: String,
        ok: bool,
        timestamp: i64,
    }
    let mut proxy_rows: Vec<ProxyLogRow> = Vec::new();
    for h in &ws.ide_router.recent_hosts {
        let egress = if h.egress.is_empty() {
            ws.ide_router.proxy_name.clone().unwrap_or_default()
        } else {
            h.egress.clone()
        };
        proxy_rows.push(ProxyLogRow {
            port: ws.ide_router.port,
            source_label: "Antigravity".into(),
            proto: h.proto.clone(),
            target: h.target.clone(),
            route: if h.route.is_empty() {
                "account".into()
            } else {
                h.route.clone()
            },
            egress,
            ok: h.ok,
            timestamp: h.timestamp,
        });
    }
    for b in &ws.bridges {
        let p_name = ws
            .proxies
            .iter()
            .find(|p| p.id == b.proxy_id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("节点:{}", b.local_port));
        for h in &b.recent_hosts {
            let egress = if h.egress.is_empty() {
                p_name.clone()
            } else {
                h.egress.clone()
            };
            proxy_rows.push(ProxyLogRow {
                port: b.local_port,
                source_label: "桥接".into(),
                proto: h.proto.clone(),
                target: h.target.clone(),
                route: if h.route.is_empty() {
                    "account".into()
                } else {
                    h.route.clone()
                },
                egress,
                ok: h.ok,
                timestamp: h.timestamp,
            });
        }
    }
    proxy_rows.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

    let account_total = ws.events.len();
    let proxy_total = proxy_rows.len();

    let this_tab_acc = this.clone();
    let this_tab_px = this.clone();
    let this_refresh_px = this.clone();

    let tab_seg = h_flex()
        .p(zpx(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(zpx(2.))
        .child(
            h_flex()
                .id("events-tab-account")
                .test_support()
                .items_center()
                .gap(zpx(5.))
                .px(zpx(10.))
                .py(zpx(4.5))
                .rounded_md()
                .cursor_pointer()
                .bg(if ws.events_tab == EventsViewTab::Account {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
                })
                .text_size(zpx(12.))
                .font_weight(if ws.events_tab == EventsViewTab::Account {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if ws.events_tab == EventsViewTab::Account {
                    palette.text_primary
                } else {
                    palette.text_muted
                })
                .on_click(move |_, _, cx| {
                    let _ = this_tab_acc.update(cx, |w, cx| {
                        w.events_tab = EventsViewTab::Account;
                        cx.notify();
                    });
                })
                .child("账号审计")
                .child(
                    div()
                        .text_size(zpx(10.5))
                        .text_color(palette.text_faint)
                        .child(account_total.to_string()),
                ),
        )
        .child(
            h_flex()
                .id("events-tab-proxy")
                .test_support()
                .items_center()
                .gap(zpx(5.))
                .px(zpx(10.))
                .py(zpx(4.5))
                .rounded_md()
                .cursor_pointer()
                .bg(if ws.events_tab == EventsViewTab::Proxy {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
                })
                .text_size(zpx(12.))
                .font_weight(if ws.events_tab == EventsViewTab::Proxy {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if ws.events_tab == EventsViewTab::Proxy {
                    palette.text_primary
                } else {
                    palette.text_muted
                })
                .on_click(move |_, _, cx| {
                    let _ = this_tab_px.update(cx, |w, cx| {
                        w.events_tab = EventsViewTab::Proxy;
                        w.send_cmd(BackendCmd::RefreshLiveTelemetry);
                        cx.notify();
                    });
                })
                .child("代理日志")
                .child(
                    div()
                        .text_size(zpx(10.5))
                        .text_color(palette.text_faint)
                        .child(proxy_total.to_string()),
                ),
        );

    let header = h_flex()
        .w_full()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(zpx(12.))
        .child(
            h_flex()
                .items_center()
                .gap(zpx(12.))
                .child(
                    div()
                        .text_size(zpx(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.text_primary)
                        .child("审计日志"),
                )
                .child(tab_seg),
        )
        .child(
            h_flex()
                .items_center()
                .gap(zpx(8.))
                .child(ws.render_search_box(this, palette))
                .when(ws.events_tab == EventsViewTab::Proxy, |el| {
                    el.child(
                        h_flex()
                            .id("btn-proxy-log-refresh")
                            .items_center()
                            .gap(zpx(5.))
                            .px(zpx(10.))
                            .py(zpx(5.5))
                            .rounded_lg()
                            .border_1()
                            .border_color(palette.border)
                            .bg(palette.card_solid_bg)
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.subtle_bg))
                            .text_size(zpx(11.5))
                            .text_color(palette.text_secondary)
                            .on_click(move |_, _, cx| {
                                let _ = this_refresh_px.update(cx, |w, _| {
                                    w.send_cmd(BackendCmd::RefreshLiveTelemetry);
                                });
                            })
                            .child(lucide_icon(
                                CatalogIcon::RefreshCw,
                                12.,
                                palette.text_secondary,
                            ))
                            .child("刷新"),
                    )
                }),
        );

    let body: AnyElement = match ws.events_tab {
        EventsViewTab::Account => {
            let filtered: Vec<_> = ws
                .events
                .iter()
                .filter(|ev| {
                    q.is_empty()
                        || ev.email.to_ascii_lowercase().contains(q)
                        || ev.target.to_ascii_lowercase().contains(q)
                        || ev.message.to_ascii_lowercase().contains(q)
                })
                .collect();

            let mut rows = v_flex().w_full().gap(zpx(7.)).pb(zpx(12.));
            if filtered.is_empty() {
                rows = rows.child(
                    v_flex()
                        .p(zpx(40.))
                        .gap(zpx(8.))
                        .rounded_2xl()
                        .border_1()
                        .border_dashed()
                        .border_color(palette.border)
                        .bg(palette.card_bg)
                        .items_center()
                        .justify_center()
                        .child(lucide_icon(CatalogIcon::FileText, 24., palette.text_faint))
                        .child(
                            div()
                                .text_size(zpx(13.))
                                .text_color(palette.text_muted)
                                .child(if ws.events.is_empty() {
                                    "暂无切换记录"
                                } else {
                                    "无匹配日志"
                                }),
                        ),
                );
            } else {
                for ev in filtered {
                    let ts = chrono::DateTime::from_timestamp(ev.created_at, 0)
                        .map(|d| {
                            d.with_timezone(&chrono::Local)
                                .format("%m-%d %H:%M:%S")
                                .to_string()
                        })
                        .unwrap_or_default();
                    let disp_email = ws.display_email(&ev.email);
                    let disp_msg = ws.display_text_redacted(&ev.message);
                    let copy_text = format!("[{ts}] {disp_email} ({}) {disp_msg}", ev.target);
                    let this_copy = this.clone();
                    rows = rows.child(
                        v_flex()
                            .id(SharedString::from(format!("ev-row-{}", ev.id)))
                            .w_full()
                            .px(zpx(14.))
                            .py(zpx(10.))
                            .gap(zpx(5.))
                            .rounded_xl()
                            .bg(palette.card_bg)
                            .border_1()
                            .border_color(palette.border)
                            .shadow(palette.card_shadow(false))
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.subtle_bg))
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                                let _ = this_copy.update(cx, |w, cx| {
                                    w.set_toast(ToastKind::Ok, "已复制日志");
                                    cx.notify();
                                });
                            })
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap(zpx(10.))
                                    .child(
                                        h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .items_center()
                                            .gap(zpx(8.))
                                            .child(status_dot(
                                                if ev.success {
                                                    palette.status_ok
                                                } else {
                                                    palette.status_err
                                                },
                                                true,
                                                7.5,
                                            ))
                                            .child(
                                                div()
                                                    .text_size(zpx(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.text_primary)
                                                    .truncate()
                                                    .child(disp_email),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px(zpx(7.))
                                                    .py(zpx(1.5))
                                                    .rounded_full()
                                                    .bg(palette.indigo_tint)
                                                    .text_size(zpx(10.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.accent_indigo)
                                                    .child(ev.target.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(zpx(11.))
                                            .text_color(palette.text_faint)
                                            .child(ts),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .pl(zpx(15.5))
                                    .text_size(zpx(12.))
                                    .text_color(if ev.success {
                                        palette.text_secondary
                                    } else {
                                        palette.status_err
                                    })
                                    .child(disp_msg),
                            ),
                    );
                }
            }
            div()
                .id("events-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pr(zpx(4.))
                .child(rows)
                .into_any_element()
        }
        EventsViewTab::Proxy => {
            let cnt_acc = proxy_rows
                .iter()
                .filter(|r| r.ok && r.route == "account")
                .count();
            let cnt_hop = proxy_rows
                .iter()
                .filter(|r| r.ok && r.route == "hop")
                .count();
            let cnt_dir = proxy_rows
                .iter()
                .filter(|r| r.ok && r.route == "direct")
                .count();
            let cnt_blk = proxy_rows
                .iter()
                .filter(|r| !r.ok || r.route == "blocked")
                .count();

            let filter_pill =
                |id: &'static str, label: &'static str, cnt: usize, f: ProxyLogFilter| {
                    let active = ws.proxy_log_filter == f;
                    let this_f = this.clone();
                    h_flex()
                        .id(id)
                        .items_center()
                        .gap(zpx(5.))
                        .px(zpx(10.))
                        .py(zpx(4.5))
                        .rounded_full()
                        .border_1()
                        .border_color(if active {
                            palette.primary_bg
                        } else {
                            palette.border
                        })
                        .bg(if active {
                            palette.indigo_tint
                        } else {
                            palette.card_bg
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(11.5))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if active {
                            palette.accent_indigo
                        } else {
                            palette.text_secondary
                        })
                        .on_click(move |_, _, cx| {
                            let _ = this_f.update(cx, |w, cx| {
                                w.proxy_log_filter = f;
                                cx.notify();
                            });
                        })
                        .child(label)
                        .child(
                            div()
                                .text_size(zpx(10.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if active {
                                    palette.accent_indigo
                                } else {
                                    palette.text_faint
                                })
                                .child(cnt.to_string()),
                        )
                };

            let filter_bar = h_flex()
                .w_full()
                .gap(zpx(7.))
                .flex_wrap()
                .child(filter_pill("plog-all", "全部", proxy_total, ProxyLogFilter::All))
                .child(filter_pill(
                    "plog-acc",
                    "账号出口",
                    cnt_acc,
                    ProxyLogFilter::Account,
                ))
                .child(filter_pill(
                    "plog-hop",
                    "前置代理",
                    cnt_hop,
                    ProxyLogFilter::Hop,
                ))
                .child(filter_pill(
                    "plog-dir",
                    "本机直连",
                    cnt_dir,
                    ProxyLogFilter::Direct,
                ))
                .child(filter_pill(
                    "plog-blk",
                    "阻断 / 失败",
                    cnt_blk,
                    ProxyLogFilter::Blocked,
                ));

            let filtered: Vec<&ProxyLogRow> = proxy_rows
                .iter()
                .filter(|r| {
                    let route_ok = match ws.proxy_log_filter {
                        ProxyLogFilter::All => true,
                        ProxyLogFilter::Account => r.ok && r.route == "account",
                        ProxyLogFilter::Hop => r.ok && r.route == "hop",
                        ProxyLogFilter::Direct => r.ok && r.route == "direct",
                        ProxyLogFilter::Blocked => !r.ok || r.route == "blocked",
                    };
                    if !route_ok {
                        return false;
                    }
                    q.is_empty()
                        || r.target.to_ascii_lowercase().contains(q)
                        || r.egress.to_ascii_lowercase().contains(q)
                        || r.proto.to_ascii_lowercase().contains(q)
                        || r.route.to_ascii_lowercase().contains(q)
                        || r.port.to_string().contains(q)
                })
                .collect();

            let mut rows = v_flex().w_full().gap(zpx(6.)).pb(zpx(12.));
            if filtered.is_empty() {
                rows = rows.child(
                    v_flex()
                        .p(zpx(40.))
                        .gap(zpx(8.))
                        .rounded_2xl()
                        .border_1()
                        .border_dashed()
                        .border_color(palette.border)
                        .bg(palette.card_bg)
                        .items_center()
                        .justify_center()
                        .child(lucide_icon(CatalogIcon::Waypoints, 24., palette.text_faint))
                        .child(
                            div()
                                .text_size(zpx(13.))
                                .text_color(palette.text_muted)
                                .child(if proxy_rows.is_empty() {
                                    "暂无代理转发记录"
                                } else {
                                    "无匹配代理日志"
                                }),
                        ),
                );
            } else {
                for (idx, r) in filtered.into_iter().enumerate() {
                    let ts = chrono::DateTime::from_timestamp(r.timestamp, 0)
                        .map(|d| {
                            d.with_timezone(&chrono::Local)
                                .format("%H:%M:%S")
                                .to_string()
                        })
                        .unwrap_or_default();
                    let (route_label, badge_bg, badge_fg) = if !r.ok {
                        ("阻断", palette.err_tint, palette.status_err)
                    } else {
                        match r.route.as_str() {
                            "hop" => ("前置", palette.ok_tint, palette.status_ok),
                            "direct" => ("直连", palette.warn_tint, palette.accent_amber),
                            _ => ("账号", palette.indigo_tint, palette.accent_indigo),
                        }
                    };
                    let copy_text = format!(
                        "[{ts}] [{route_label}] {} :{} ({}) {} -> {}",
                        r.proto, r.port, r.source_label, r.target, r.egress
                    );
                    let this_copy = this.clone();
                    rows = rows.child(
                        h_flex()
                            .id(("proxy-log-row", idx))
                            .w_full()
                            .px(zpx(12.))
                            .py(zpx(8.5))
                            .gap(zpx(10.))
                            .rounded_xl()
                            .bg(palette.card_bg)
                            .border_1()
                            .border_color(palette.border)
                            .shadow(palette.card_shadow(false))
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.subtle_bg))
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                                let _ = this_copy.update(cx, |w, cx| {
                                    w.set_toast(ToastKind::Ok, "已复制代理日志");
                                    cx.notify();
                                });
                            })
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(zpx(8.))
                                    .child(status_dot(
                                        if r.ok {
                                            palette.status_ok
                                        } else {
                                            palette.status_err
                                        },
                                        false,
                                        6.5,
                                    ))
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .px(zpx(6.))
                                            .py(zpx(1.5))
                                            .rounded_md()
                                            .bg(palette.subtle_bg)
                                            .text_size(zpx(10.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.text_secondary)
                                            .child(r.proto.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(zpx(11.))
                                            .text_color(palette.text_faint)
                                            .child(format!(":{} {}", r.port, r.source_label)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(zpx(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.text_primary)
                                            .truncate()
                                            .child(r.target.clone()),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(zpx(8.))
                                    .when(!r.egress.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .max_w(zpx(160.))
                                                .truncate()
                                                .text_size(zpx(11.))
                                                .text_color(palette.text_muted)
                                                .child(format!("→ {}", r.egress)),
                                        )
                                    })
                                    .child(
                                        div()
                                            .px(zpx(7.))
                                            .py(zpx(1.5))
                                            .rounded_full()
                                            .bg(badge_bg)
                                            .text_size(zpx(10.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(badge_fg)
                                            .child(route_label),
                                    )
                                    .child(
                                        div()
                                            .text_size(zpx(11.))
                                            .text_color(palette.text_faint)
                                            .child(ts),
                                    ),
                            ),
                    );
                }
            }

            v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(zpx(10.))
                .child(filter_bar)
                .child(
                    div()
                        .id("proxy-events-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .pr(zpx(4.))
                        .child(rows),
                )
                .into_any_element()
        }
    };

    v_flex()
        .size_full()
        .min_h_0()
        .gap(zpx(12.))
        .child(header)
        .child(body)
}

pub fn render_settings(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let this_save = this.clone();

    let field = |label: &'static str, input: gpui_kit::component::input::Input| {
        v_flex()
            .w_full()
            .gap(zpx(5.))
            .child(
                div()
                    .text_size(zpx(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.text_secondary)
                    .child(label),
            )
            .child(input)
    };

    let section_header = |icon: CatalogIcon, title: &'static str| {
        h_flex()
            .w_full()
            .items_center()
            .gap(zpx(9.))
            .pb(zpx(10.))
            .border_b_1()
            .border_color(palette.divider)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(zpx(28.))
                    .rounded_lg()
                    .bg(palette.indigo_tint)
                    .child(lucide_icon(icon, 14., palette.accent_indigo)),
            )
            .child(
                div()
                    .text_size(zpx(13.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text_primary)
                    .child(title),
            )
    };

    let card_shell = || {
        v_flex()
            .w_full()
            .p(zpx(18.))
            .gap(zpx(12.))
            .rounded_2xl()
            .bg(palette.card_bg)
            .border_1()
            .border_color(palette.border)
            .shadow(palette.card_shadow(false))
    };

    let setting_row_base = |id: &'static str| {
        h_flex()
            .id(id)
            .w_full()
            .items_center()
            .justify_between()
            .gap(zpx(14.))
            .px(zpx(12.))
            .py(zpx(10.))
            .rounded_xl()
            .bg(palette.muted_surface_bg)
            .border_1()
            .border_color(palette.border)
            .hover(|s| s.bg(palette.subtle_bg))
            .cursor_pointer()
    };

    let categories: [(SettingsSection, &'static str, &'static str, CatalogIcon); 6] = [
        (
            SettingsSection::General,
            "settings-cat-general",
            "常规与托盘",
            CatalogIcon::Rocket,
        ),
        (
            SettingsSection::Appearance,
            "settings-cat-appearance",
            "外观与主题",
            CatalogIcon::Sparkles,
        ),
        (
            SettingsSection::Proxy,
            "settings-cat-proxy",
            "代理与协议",
            CatalogIcon::Waypoints,
        ),
        (
            SettingsSection::Browser,
            "settings-cat-browser",
            "隔离浏览器",
            CatalogIcon::Globe,
        ),
        (
            SettingsSection::Sync,
            "settings-cat-sync",
            "加密同步",
            CatalogIcon::RefreshCw,
        ),
        (
            SettingsSection::Security,
            "settings-cat-security",
            "安全与维护",
            CatalogIcon::ShieldCheck,
        ),
    ];

    let use_sidebar = ws.layout.settings_sidebar();
    let mut nav_rail = if use_sidebar {
        v_flex()
            .w(zpx(ws.layout.settings_sidebar_w()))
            .flex_shrink_0()
            .p(zpx(6.))
            .gap(zpx(4.))
            .rounded_2xl()
            .bg(palette.card_bg)
            .border_1()
            .border_color(palette.border)
            .shadow(palette.card_shadow(false))
    } else {
        h_flex()
            .w_full()
            .flex_wrap()
            .flex_shrink_0()
            .p(zpx(5.))
            .gap(zpx(4.))
            .rounded_2xl()
            .bg(palette.card_bg)
            .border_1()
            .border_color(palette.border)
            .shadow(palette.card_shadow(false))
    };

    for (sec, id, title, icon) in categories {
        let active = ws.settings_section == sec;
        let this_sec = this.clone();
        nav_rail = nav_rail.child(
            h_flex()
                .id(id)
                .test_support()
                .when(use_sidebar, |el| el.w_full())
                .items_center()
                .gap(zpx(if use_sidebar { 9. } else { 6. }))
                .px(zpx(if use_sidebar { 11. } else { 10. }))
                .py(zpx(if use_sidebar { 9. } else { 6.5 }))
                .rounded_xl()
                .bg(if active {
                    palette.accent_tint
                } else {
                    Hsla::transparent_black()
                })
                .when(active, |el| el.border_1().border_color(palette.accent_border))
                .hover(|s| {
                    if active {
                        s
                    } else {
                        s.bg(palette.subtle_bg)
                    }
                })
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    let _ = this_sec.update(cx, |w, cx| {
                        w.settings_section = sec;
                        cx.notify();
                    });
                })
                .child(lucide_icon(
                    icon,
                    14.,
                    if active {
                        palette.accent_primary
                    } else {
                        palette.text_muted
                    },
                ))
                .child(
                    div()
                        .text_size(zpx(12.5))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            palette.text_primary
                        } else {
                            palette.text_secondary
                        })
                        .child(title),
                ),
        );
    }

    let detail_panel: AnyElement = match ws.settings_section {
        SettingsSection::General => {
            let this_autostart = this.clone();
            let this_close_action = this.clone();
            let this_privacy_mask = this.clone();
            let this_open_onboarding = this.clone();

            v_flex()
                .w_full()
                .gap(zpx(14.))
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::Sparkles, "首次初始化与路径自愈"))
                        .child(
                            h_flex()
                                .w_full()
                                .px(zpx(12.))
                                .py(zpx(10.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .items_center()
                                .justify_between()
                                .gap(zpx(10.))
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .flex_1()
                                        .gap(zpx(2.))
                                        .child(
                                            div()
                                                .text_size(zpx(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child("环境体检与一键接管向导"),
                                        )
                                        .child(
                                            div()
                                                .text_size(zpx(11.))
                                                .text_color(palette.text_muted)
                                                .child("支持随时重跑环境探测与四件套配置；每次启动也会自动校准搬家后的快捷方式/自启/shims/statusLine 路径"),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("btn-reopen-onboarding")
                                        .flex_shrink_0()
                                        .px(zpx(11.))
                                        .py(zpx(6.))
                                        .rounded_lg()
                                        .bg(palette.card_solid_bg)
                                        .border_1()
                                        .border_color(palette.border)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.subtle_bg))
                                        .text_size(zpx(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_primary)
                                        .on_click(move |_, _, cx| {
                                            let _ = this_open_onboarding.update(cx, |w, cx| {
                                                w.send_cmd(BackendCmd::DetectEnvironment);
                                                w.open_onboarding_modal(cx);
                                            });
                                        })
                                        .child("打开初始化向导"),
                                ),
                        ),
                )
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::Rocket, "常规与托盘"))
                        .child(
                            setting_row_base("toggle-autostart")
                                .test_support()
                                .on_click(move |_, _, cx| {
                                    let _ = this_autostart.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::SetAutostart(!w.autostart_enabled));
                                    });
                                })
                                .child(
                                    v_flex()
                                        .gap(zpx(2.))
                                        .child(
                                            div()
                                                .text_size(zpx(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child("开机自动启动"),
                                        )
                                        .child(
                                            div()
                                                .text_size(zpx(11.))
                                                .text_color(palette.text_muted)
                                                .child("登录系统后静默驻留托盘"),
                                        ),
                                )
                                .child(toggle_switch(ws.autostart_enabled, palette)),
                        )
                        .child(
                            setting_row_base("toggle-close-action")
                                .on_click(move |_, _, cx| {
                                    let _ = this_close_action.update(cx, |w, cx| {
                                        w.settings.close_action =
                                            if w.settings.close_action == "tray" {
                                                "exit".into()
                                            } else {
                                                "tray".into()
                                            };
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(
                                    v_flex()
                                        .gap(zpx(2.))
                                        .child(
                                            div()
                                                .text_size(zpx(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child("关闭窗口时最小化到托盘"),
                                        )
                                        .child(
                                            div()
                                                .text_size(zpx(11.))
                                                .text_color(palette.text_muted)
                                                .child("保持后台代理与路由运行"),
                                        ),
                                )
                                .child(toggle_switch(ws.settings.close_action == "tray", palette)),
                        )
                        .child(
                            setting_row_base("toggle-privacy-mask")
                                .test_support()
                                .on_click(move |_, _, cx| {
                                    let _ = this_privacy_mask.update(cx, |w, cx| {
                                        w.toggle_privacy_mask(cx);
                                    });
                                })
                                .child(
                                    v_flex()
                                        .gap(zpx(2.))
                                        .child(
                                            div()
                                                .text_size(zpx(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child("账号一键遮蔽（隐私模式）"),
                                        )
                                        .child(
                                            div()
                                                .text_size(zpx(11.))
                                                .text_color(palette.text_muted)
                                                .child(if cfg!(target_os = "macos") {
                                                    "全界面即时脱敏邮箱、头像、备注与日志内嵌邮箱（顶栏眼睛图标 / ⌘⇧M）"
                                                } else {
                                                    "全界面即时脱敏邮箱、头像、备注与日志内嵌邮箱（顶栏眼睛图标 / Ctrl+Shift+M）"
                                                }),
                                        ),
                                )
                                .child(toggle_switch(ws.is_privacy_masked(), palette)),
                        )
                        .child(div().max_w(zpx(300.)).child(field(
                            "手动切换冷却提示（分钟，0 关闭）",
                            Input::new(&ws.settings_form.switch_cooldown_minutes),
                        ))),
                )
                .into_any_element()
        }
        SettingsSection::Appearance => {
            let cur_mode = ws.theme_mode_pref();
            let cur_preset = ws.theme_preset();
            let cur_accent = ws.theme_accent();
            let cur_density = ws.ui_density();
            let cur_bar_style = ws.quota_bar_style();
            let cur_color_mode = ws.quota_color_mode();
            let cur_reset_fmt = ws.quota_reset_format();
            let cur_tray_mode = ws.tray_title_mode();
            let resolved_dark = ws.is_dark();

            // 1. 明暗模式（跟随系统 / 浅色 / 深色）
            let mut mode_seg = h_flex().flex_wrap().gap(zpx(6.));
            for mode in ThemeModePref::ALL {
                let active = cur_mode == mode;
                let this_m = this.clone();
                let icon = match mode {
                    ThemeModePref::System => CatalogIcon::Monitor,
                    ThemeModePref::Light => CatalogIcon::Sun,
                    ThemeModePref::Dark => CatalogIcon::Moon,
                };
                mode_seg = mode_seg.child(
                    h_flex()
                        .id(SharedString::from(format!(
                            "theme-mode-{}",
                            mode.as_str()
                        )))
                        .test_support()
                        .items_center()
                        .gap(zpx(6.))
                        .px(zpx(13.))
                        .py(zpx(7.5))
                        .rounded_xl()
                        .bg(if active {
                            palette.accent_tint
                        } else {
                            palette.muted_surface_bg
                        })
                        .border_1()
                        .border_color(if active {
                            palette.accent_border
                        } else {
                            palette.border
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .on_click(move |_, _, cx| {
                            let _ = this_m.update(cx, |w, cx| {
                                w.set_appearance(Some(mode), None, None, None, cx);
                            });
                        })
                        .child(lucide_icon(
                            icon,
                            13.5,
                            if active {
                                palette.accent_primary
                            } else {
                                palette.text_muted
                            },
                        ))
                        .child(
                            div()
                                .text_size(zpx(12.))
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if active {
                                    palette.text_primary
                                } else {
                                    palette.text_secondary
                                })
                                .child(mode.label()),
                        ),
                );
            }

            // 2. 主题预设网格（1 / 2 / 4 列响应式）
            let preset_cols = ws.layout.preset_cols();
            let mut preset_grid = v_flex().w_full().gap(zpx(8.));
            for chunk in ThemePreset::ALL.chunks(preset_cols) {
                let mut row = h_flex().w_full().gap(zpx(8.)).items_stretch();
                for preset in chunk {
                    let active = cur_preset == *preset;
                    let (bg_hex, card_hex, fg_hex) = preset.swatch_rgb(resolved_dark);
                    let this_p = this.clone();
                    let p_copy = *preset;
                    row = row.child(
                        v_flex()
                            .id(SharedString::from(format!(
                                "theme-preset-{}",
                                preset.as_str()
                            )))
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .p(zpx(12.))
                            .gap(zpx(8.))
                            .rounded_xl()
                            .bg(if active {
                                palette.accent_tint
                            } else {
                                palette.muted_surface_bg
                            })
                            .border_1()
                            .border_color(if active {
                                palette.accent_border
                            } else {
                                palette.border
                            })
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.border_strong))
                            .on_click(move |_, _, cx| {
                                let _ = this_p.update(cx, |w, cx| {
                                    w.set_appearance(None, Some(p_copy), None, None, cx);
                                });
                            })
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap(zpx(6.))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap(zpx(4.))
                                            .child(
                                                div()
                                                    .size(zpx(14.))
                                                    .rounded_full()
                                                    .bg(Hsla::from(rgb(bg_hex)))
                                                    .border_1()
                                                    .border_color(palette.border),
                                            )
                                            .child(
                                                div()
                                                    .size(zpx(14.))
                                                    .rounded_full()
                                                    .bg(Hsla::from(rgb(card_hex)))
                                                    .border_1()
                                                    .border_color(palette.border),
                                            )
                                            .child(
                                                div()
                                                    .size(zpx(14.))
                                                    .rounded_full()
                                                    .bg(Hsla::from(rgb(fg_hex))),
                                            ),
                                    )
                                    .when(active, |el| {
                                        el.child(lucide_icon(
                                            CatalogIcon::Check,
                                            13.,
                                            palette.accent_primary,
                                        ))
                                    }),
                            )
                            .child(
                                v_flex()
                                    .gap(zpx(2.))
                                    .child(
                                        div()
                                            .text_size(zpx(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.text_primary)
                                            .truncate()
                                            .child(preset.label()),
                                    )
                                    .child(
                                        div()
                                            .text_size(zpx(10.5))
                                            .text_color(palette.text_muted)
                                            .truncate()
                                            .child(preset.subtitle()),
                                    ),
                            ),
                    );
                }
                for _ in chunk.len()..preset_cols {
                    row = row.child(div().flex_1().min_w_0());
                }
                preset_grid = preset_grid.child(row);
            }

            // 3. 强调色选择
            let mut accent_row = h_flex().flex_wrap().gap(zpx(7.));
            for accent in ThemeAccent::ALL {
                let active = cur_accent == accent;
                let swatch = Hsla::from(rgb(accent.swatch_rgb(resolved_dark)));
                let this_a = this.clone();
                accent_row = accent_row.child(
                    h_flex()
                        .id(SharedString::from(format!(
                            "theme-accent-{}",
                            accent.as_str()
                        )))
                        .test_support()
                        .items_center()
                        .gap(zpx(6.))
                        .px(zpx(11.))
                        .py(zpx(6.5))
                        .rounded_full()
                        .bg(if active {
                            palette.accent_tint
                        } else {
                            palette.muted_surface_bg
                        })
                        .border_1()
                        .border_color(if active {
                            palette.accent_border
                        } else {
                            palette.border
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .on_click(move |_, _, cx| {
                            let _ = this_a.update(cx, |w, cx| {
                                w.set_appearance(None, None, Some(accent), None, cx);
                            });
                        })
                        .child(
                            div()
                                .size(zpx(12.))
                                .rounded_full()
                                .bg(swatch)
                                .border_1()
                                .border_color(palette.border),
                        )
                        .child(
                            div()
                                .text_size(zpx(12.))
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if active {
                                    palette.text_primary
                                } else {
                                    palette.text_secondary
                                })
                                .child(accent.label()),
                        ),
                );
            }

            // 4. 信息密度切换
            let mut density_seg = h_flex().flex_wrap().gap(zpx(6.));
            for d in UiDensity::ALL {
                let active = cur_density == d;
                let this_d = this.clone();
                density_seg = density_seg.child(
                    div()
                        .id(SharedString::from(format!("ui-density-{}", d.as_str())))
                        .test_support()
                        .px(zpx(14.))
                        .py(zpx(6.5))
                        .rounded_xl()
                        .bg(if active {
                            palette.accent_tint
                        } else {
                            palette.muted_surface_bg
                        })
                        .border_1()
                        .border_color(if active {
                            palette.accent_border
                        } else {
                            palette.border
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(12.))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            palette.text_primary
                        } else {
                            palette.text_secondary
                        })
                        .on_click(move |_, _, cx| {
                            let _ = this_d.update(cx, |w, cx| {
                                w.set_appearance(None, None, None, Some(d), cx);
                            });
                        })
                        .child(d.label()),
                );
            }

            // 5. 全局 UI 等比缩放（80%–150%，快捷键 Cmd/Ctrl + / - / 0）
            let cur_zoom = ws.ui_zoom_pct();
            let this_z_out = this.clone();
            let this_z_in = this.clone();
            let this_z_reset = this.clone();
            let mut zoom_steps_row = h_flex().flex_wrap().items_center().gap(zpx(5.));
            zoom_steps_row = zoom_steps_row.child(
                div()
                    .id("settings-zoom-out")
                    .px(zpx(9.))
                    .py(zpx(5.))
                    .rounded_lg()
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.card_solid_bg)
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.subtle_bg))
                    .opacity(if cur_zoom <= 80 { 0.4 } else { 1.0 })
                    .on_click(move |_, window, cx| {
                        let _ = this_z_out.update(cx, |w, cx| {
                            w.step_ui_zoom(-1, window, cx);
                        });
                    })
                    .child(lucide_icon(CatalogIcon::Minus, 12., palette.text_primary)),
            );
            for pct in crate::core::models::UI_ZOOM_STEPS {
                let active = cur_zoom == pct;
                let this_zp = this.clone();
                zoom_steps_row = zoom_steps_row.child(
                    div()
                        .id(SharedString::from(format!("ui-zoom-{pct}")))
                        .test_support()
                        .px(zpx(10.))
                        .py(zpx(5.))
                        .rounded_lg()
                        .bg(if active {
                            palette.accent_tint
                        } else {
                            palette.muted_surface_bg
                        })
                        .border_1()
                        .border_color(if active {
                            palette.accent_border
                        } else {
                            palette.border
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(11.5))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            palette.text_primary
                        } else {
                            palette.text_secondary
                        })
                        .on_click(move |_, window, cx| {
                            let _ = this_zp.update(cx, |w, cx| {
                                w.set_ui_zoom(pct, window, cx);
                            });
                        })
                        .child(format!("{pct}%")),
                );
            }
            zoom_steps_row = zoom_steps_row
                .child(
                    div()
                        .id("settings-zoom-in")
                        .px(zpx(9.))
                        .py(zpx(5.))
                        .rounded_lg()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.card_solid_bg)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .opacity(if cur_zoom >= 150 { 0.4 } else { 1.0 })
                        .on_click(move |_, window, cx| {
                            let _ = this_z_in.update(cx, |w, cx| {
                                w.step_ui_zoom(1, window, cx);
                            });
                        })
                        .child(lucide_icon(CatalogIcon::Plus, 12., palette.text_primary)),
                )
                .when(cur_zoom != 100, |el| {
                    el.child(
                        div()
                            .id("settings-zoom-reset")
                            .px(zpx(9.))
                            .py(zpx(5.))
                            .rounded_lg()
                            .border_1()
                            .border_color(palette.accent_border)
                            .bg(palette.accent_tint)
                            .cursor_pointer()
                            .text_size(zpx(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.accent_primary)
                            .on_click(move |_, window, cx| {
                                let _ = this_z_reset.update(cx, |w, cx| {
                                    w.set_ui_zoom(100, window, cx);
                                });
                            })
                            .child("重置 100%"),
                    )
                });

            let zoom_shortcut_hint = if cfg!(target_os = "macos") {
                "⌘+ / ⌘− / ⌘0"
            } else {
                "Ctrl+ / Ctrl− / Ctrl+0"
            };

            let preview_email = ws.display_email("demo-account@example.com");
            let sys_hint = if ws.system_dark {
                "当前系统为深色外观"
            } else {
                "当前系统为浅色外观"
            };
            let sample_5h_raw = (chrono::Utc::now() + chrono::Duration::hours(3) + chrono::Duration::minutes(24)).to_rfc3339();
            let sample_wk_raw = (chrono::Utc::now() + chrono::Duration::days(4) + chrono::Duration::hours(2)).to_rfc3339();
            let preview_groups = vec![CpaQuotaGroupView {
                title: "GEMINI 模型".into(),
                model_tags: vec!["G4 Carbon".into(), "G4 Neon".into()],
                unavailable_hint: None,
                five_h: Some(CpaQuotaBucketRow {
                    pct: 76,
                    reset_text: format_reset_by_mode(&sample_5h_raw, cur_reset_fmt),
                    reset_raw: sample_5h_raw,
                }),
                weekly: Some(CpaQuotaBucketRow {
                    pct: 48,
                    reset_text: format_reset_by_mode(&sample_wk_raw, cur_reset_fmt),
                    reset_raw: sample_wk_raw,
                }),
            }];

            // 5. CodexBar 配额条样式 / 着色 / 重置时间切换
            let mut bar_style_seg = h_flex().flex_wrap().gap(zpx(6.));
            for st in QuotaBarStyle::ALL {
                let active = cur_bar_style == st;
                let this_s = this.clone();
                bar_style_seg = bar_style_seg.child(
                    div()
                        .id(SharedString::from(format!("quota-bar-style-{}", st.as_str())))
                        .test_support()
                        .px(zpx(12.))
                        .py(zpx(6.))
                        .rounded_xl()
                        .bg(if active { palette.accent_tint } else { palette.muted_surface_bg })
                        .border_1()
                        .border_color(if active { palette.accent_border } else { palette.border })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(12.))
                        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(if active { palette.text_primary } else { palette.text_secondary })
                        .on_click(move |_, _, cx| {
                            let _ = this_s.update(cx, |w, cx| {
                                w.set_quota_display(Some(st), None, None, cx);
                            });
                        })
                        .child(st.label()),
                );
            }

            let mut color_mode_seg = h_flex().flex_wrap().gap(zpx(6.));
            for cm in QuotaColorMode::ALL {
                let active = cur_color_mode == cm;
                let this_c = this.clone();
                color_mode_seg = color_mode_seg.child(
                    div()
                        .id(SharedString::from(format!("quota-color-mode-{}", cm.as_str())))
                        .test_support()
                        .px(zpx(12.))
                        .py(zpx(6.))
                        .rounded_xl()
                        .bg(if active { palette.accent_tint } else { palette.muted_surface_bg })
                        .border_1()
                        .border_color(if active { palette.accent_border } else { palette.border })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(12.))
                        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(if active { palette.text_primary } else { palette.text_secondary })
                        .on_click(move |_, _, cx| {
                            let _ = this_c.update(cx, |w, cx| {
                                w.set_quota_display(None, Some(cm), None, cx);
                            });
                        })
                        .child(cm.label()),
                );
            }

            let mut reset_fmt_seg = h_flex().flex_wrap().gap(zpx(6.));
            for rf in QuotaResetFormat::ALL {
                let active = cur_reset_fmt == rf;
                let this_r = this.clone();
                reset_fmt_seg = reset_fmt_seg.child(
                    div()
                        .id(SharedString::from(format!("quota-reset-fmt-{}", rf.as_str())))
                        .test_support()
                        .px(zpx(12.))
                        .py(zpx(6.))
                        .rounded_xl()
                        .bg(if active { palette.accent_tint } else { palette.muted_surface_bg })
                        .border_1()
                        .border_color(if active { palette.accent_border } else { palette.border })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(12.))
                        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(if active { palette.text_primary } else { palette.text_secondary })
                        .on_click(move |_, _, cx| {
                            let _ = this_r.update(cx, |w, cx| {
                                w.set_quota_display(None, None, Some(rf), cx);
                            });
                        })
                        .child(rf.label()),
                );
            }

            let mut tray_mode_seg = h_flex().flex_wrap().gap(zpx(6.));
            for tm in TrayTitleMode::ALL {
                let active = cur_tray_mode == tm;
                let this_t = this.clone();
                tray_mode_seg = tray_mode_seg.child(
                    div()
                        .id(SharedString::from(format!("tray-title-mode-{}", tm.as_str())))
                        .test_support()
                        .px(zpx(12.))
                        .py(zpx(6.))
                        .rounded_xl()
                        .bg(if active { palette.accent_tint } else { palette.muted_surface_bg })
                        .border_1()
                        .border_color(if active { palette.accent_border } else { palette.border })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(12.))
                        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(if active { palette.text_primary } else { palette.text_secondary })
                        .on_click(move |_, _, cx| {
                            let _ = this_t.update(cx, |w, cx| {
                                w.set_tray_title_mode(tm, cx);
                            });
                        })
                        .child(tm.label()),
                );
            }
            let tray_preview_txt = match cur_tray_mode {
                TrayTitleMode::Off => "预览：仅显示品牌图标".to_string(),
                TrayTitleMode::Compact => "预览：76%（低于 20% 时显示 ⚠ 15%）".to_string(),
                TrayTitleMode::Dual => "预览：5H 76% · W 48%".to_string(),
            };

            // 6. Floating HUD 只读识别与可选主题联动
            let hud = &ws.floating_hud;
            let this_hud_refresh = this.clone();
            let this_hud_apply = this.clone();
            let this_hud_sync = this.clone();
            let hud_badge_txt = if !hud.supported {
                "仅 macOS 支持"
            } else if hud.detected && hud.running {
                "已识别 · 运行中"
            } else if hud.detected {
                "已识别 · 未运行"
            } else {
                "未检测到"
            };
            let hud_dot_color = if hud.detected && hud.running {
                palette.status_ok
            } else if hud.detected {
                palette.status_warn
            } else {
                palette.status_idle
            };
            let hud_summary_line = if let Some(ref cfg) = hud.config {
                let active_key = hud.active_theme_key().unwrap_or("pewter");
                let theme_zh = crate::core::floating_hud::display_hud_theme_name(active_key);
                let style_zh = crate::core::floating_hud::display_hud_style_mode(&cfg.style_mode);
                let col_zh = crate::core::floating_hud::display_hud_collapsed_style(&cfg.collapsed_style);
                let tone_zh = match hud.resolved_tone() {
                    Some("dark") => "深色",
                    _ => "浅色",
                };
                let opacity_txt = cfg
                    .opacity
                    .map(|o| format!("{:.0}%", (o * 100.0).clamp(0.0, 100.0)))
                    .unwrap_or_else(|| "-".into());
                format!(
                    "当前 {theme_zh}({active_key}) · {tone_zh} · {col_zh} · {style_zh} · 透明度 {opacity_txt}"
                )
            } else if let Some(ref err) = hud.error {
                err.clone()
            } else {
                "只读检测 ~/.gemini/antigravity/plugin_data/agy-floating-hud/settings.json（不会写入外部插件）".into()
            };
            let hud_map_hint = hud.mapped_appearance().map(|(tone, preset, accent)| {
                format!(
                    "映射预览：{} · {} · {}",
                    ThemeModePref::from_str(tone).label(),
                    ThemePreset::from_str(preset).label(),
                    ThemeAccent::from_str(accent).label()
                )
            });

            v_flex()
                .w_full()
                .gap(zpx(14.))
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::Sparkles, "实时预览"))
                        .child(
                            v_flex()
                                .w_full()
                                .p(zpx(palette.scale(14.)))
                                .gap(zpx(palette.scale(10.)))
                                .rounded_xl()
                                .bg(palette.page_background())
                                .border_1()
                                .border_color(palette.border)
                                .child(
                                    h_flex()
                                        .w_full()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_between()
                                        .gap(zpx(10.))
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap(zpx(8.))
                                                .min_w_0()
                                                .child(status_dot(palette.status_ok, true, 7.))
                                                .child(
                                                    div()
                                                        .text_size(zpx(12.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(palette.text_primary)
                                                        .truncate()
                                                        .child(preview_email),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .px(zpx(10.))
                                                .py(zpx(4.))
                                                .rounded_lg()
                                                .bg(palette.brand_gradient())
                                                .text_size(zpx(11.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.primary_fg)
                                                .child("主操作按钮"),
                                        ),
                                )
                                .child(render_cpa_quota_panel(&preview_groups, palette)),
                        ),
                )
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::Sun, "明暗模式与主题预设"))
                        .child(
                            v_flex()
                                .w_full()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child(format!(
                                            "模式（即时生效 · {sys_hint} · 快捷键 {}）",
                                            if cfg!(target_os = "macos") {
                                                "⌘,"
                                            } else {
                                                "Ctrl+,"
                                            }
                                        )),
                                )
                                .child(mode_seg),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child("主题色板预设"),
                                )
                                .child(preset_grid),
                        ),
                )
                .child(
                    card_shell()
                        .child(section_header(
                            CatalogIcon::Activity,
                            "CodexBar 配额条与重置时间",
                        ))
                        .child(
                            v_flex()
                                .w_full()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child("进度条样式"),
                                )
                                .child(bar_style_seg),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child("着色模式"),
                                )
                                .child(color_mode_seg),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child("重置时间格式"),
                                )
                                .child(reset_fmt_seg),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child(format!(
                                            "菜单栏 / 托盘配额显示 · {tray_preview_txt}"
                                        )),
                                )
                                .child(tray_mode_seg),
                        ),
                )
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::SlidersHorizontal, "强调色与布局密度"))
                        .child(
                            v_flex()
                                .w_full()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child("主强调色（不影响状态红黄绿告警语义）"),
                                )
                                .child(accent_row),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child(format!(
                                            "界面密度 · 当前有效视口 {:.0}×{:.0}（窗口 {:.0}×{:.0}px · {:?}）",
                                            ws.layout.width,
                                            ws.layout.height,
                                            ws.layout.raw_width,
                                            ws.layout.raw_height,
                                            ws.layout.size_class
                                        )),
                                )
                                .child(density_seg),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child(format!(
                                            "界面缩放 · 当前 {cur_zoom}%（支持快捷键 {zoom_shortcut_hint}，放大时自动重排网格列数）"
                                        )),
                                )
                                .child(zoom_steps_row),
                        ),
                )
                .child(
                    card_shell()
                        .child(section_header(
                            CatalogIcon::Monitor,
                            "Floating HUD 识别与主题联动（只读）",
                        ))
                        .child(
                            v_flex()
                                .w_full()
                                .p(zpx(12.))
                                .gap(zpx(8.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .child(
                                    h_flex()
                                        .w_full()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_between()
                                        .gap(zpx(8.))
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap(zpx(7.))
                                                .child(status_dot(
                                                    hud_dot_color,
                                                    hud.detected && hud.running,
                                                    7.,
                                                ))
                                                .child(
                                                    div()
                                                        .text_size(zpx(12.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(palette.text_primary)
                                                        .child(format!("AgyFloatingHud · {hud_badge_txt}")),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_wrap()
                                                .gap(zpx(6.))
                                                .child(
                                                    div()
                                                        .id("btn-hud-refresh")
                                                        .test_support()
                                                        .px(zpx(10.))
                                                        .py(zpx(5.))
                                                        .rounded_lg()
                                                        .bg(palette.card_solid_bg)
                                                        .border_1()
                                                        .border_color(palette.border)
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(palette.subtle_bg))
                                                        .text_size(zpx(11.5))
                                                        .text_color(palette.text_secondary)
                                                        .on_click(move |_, _, cx| {
                                                            let _ = this_hud_refresh.update(cx, |w, cx| {
                                                                w.refresh_floating_hud(false, cx);
                                                            });
                                                        })
                                                        .child("刷新检测"),
                                                )
                                                .when(hud.config.is_some(), |el| {
                                                    el.child(
                                                        div()
                                                            .id("btn-hud-apply-once")
                                                            .test_support()
                                                            .px(zpx(10.))
                                                            .py(zpx(5.))
                                                            .rounded_lg()
                                                            .bg(palette.accent_tint)
                                                            .border_1()
                                                            .border_color(palette.accent_border)
                                                            .cursor_pointer()
                                                            .hover(|s| s.opacity(0.9))
                                                            .text_size(zpx(11.5))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(palette.accent_primary)
                                                            .on_click(move |_, _, cx| {
                                                                let _ = this_hud_apply.update(cx, |w, cx| {
                                                                    w.apply_floating_hud_theme_once(cx);
                                                                });
                                                            })
                                                            .child("应用 HUD 主题"),
                                                    )
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(zpx(11.5))
                                        .text_color(palette.text_muted)
                                        .child(hud_summary_line),
                                )
                                .when_some(hud_map_hint, |el, hint| {
                                    el.child(
                                        div()
                                            .text_size(zpx(11.))
                                            .text_color(palette.text_secondary)
                                            .child(hint),
                                    )
                                }),
                        )
                        .child(
                            setting_row_base("toggle-sync-floating-hud")
                                .test_support()
                                .on_click(move |_, _, cx| {
                                    let _ = this_hud_sync.update(cx, |w, cx| {
                                        w.set_sync_floating_hud_theme(
                                            !w.settings.sync_floating_hud_theme,
                                            cx,
                                        );
                                    });
                                })
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .flex_1()
                                        .gap(zpx(2.))
                                        .child(
                                            div()
                                                .text_size(zpx(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child("自动跟随 Floating HUD 主题（只读）"),
                                        )
                                        .child(
                                            div()
                                                .text_size(zpx(11.))
                                                .text_color(palette.text_muted)
                                                .child("仅读取 settings.json 同步主题与明暗基调，不修改外部插件"),
                                        ),
                                )
                                .child(toggle_switch(
                                    ws.settings.sync_floating_hud_theme,
                                    palette,
                                )),
                        ),
                )
                .into_any_element()
        }
        SettingsSection::Proxy => {
            let this_clear_hop = this.clone();
            let this_detect_env_hop = this.clone();
            let this_force_h1 = this.clone();

            let mut hop_bar = h_flex().w_full().flex_wrap().items_center().gap(zpx(6.));
            hop_bar = hop_bar.child(
                div()
                    .text_size(zpx(11.))
                    .text_color(palette.text_muted)
                    .child("快速选择："),
            );
            hop_bar = hop_bar.child(
                div()
                    .id("hop-quick-direct")
                    .px(zpx(8.))
                    .py(zpx(3.))
                    .rounded_md()
                    .bg(if ws.settings.default_local_hop.trim().is_empty() {
                        palette.ok_tint
                    } else {
                        palette.subtle_bg
                    })
                    .border_1()
                    .border_color(palette.border)
                    .cursor_pointer()
                    .text_size(zpx(11.))
                    .text_color(if ws.settings.default_local_hop.trim().is_empty() {
                        palette.status_ok
                    } else {
                        palette.text_secondary
                    })
                    .on_click(move |_, _, cx| {
                        let _ = this_clear_hop.update(cx, |w, cx| {
                            w.settings.default_local_hop.clear();
                            w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                            cx.notify();
                        });
                    })
                    .child("直连"),
            );
            for (idx, cand) in ws.detected_local_hops.iter().enumerate() {
                let addr = cand.addr.clone();
                let active = ws.settings.default_local_hop.trim() == addr;
                let this_pick = this.clone();
                hop_bar = hop_bar.child(
                    div()
                        .id(("hop-quick-cand", idx))
                        .px(zpx(8.))
                        .py(zpx(3.))
                        .rounded_md()
                        .bg(if active {
                            palette.indigo_tint
                        } else {
                            palette.subtle_bg
                        })
                        .border_1()
                        .border_color(palette.border)
                        .cursor_pointer()
                        .text_size(zpx(11.))
                        .text_color(if active {
                            palette.accent_indigo
                        } else {
                            palette.text_secondary
                        })
                        .on_click(move |_, _, cx| {
                            let chosen = addr.clone();
                            let _ = this_pick.update(cx, |w, cx| {
                                w.settings.default_local_hop = chosen;
                                w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                cx.notify();
                            });
                        })
                        .child(format!("{} · {}", cand.addr, cand.label)),
                );
            }
            hop_bar = hop_bar.child(
                div()
                    .id("hop-redetect")
                    .px(zpx(8.))
                    .py(zpx(3.))
                    .rounded_md()
                    .bg(palette.subtle_bg)
                    .border_1()
                    .border_color(palette.border)
                    .cursor_pointer()
                    .text_size(zpx(11.))
                    .text_color(palette.text_muted)
                    .hover(|s| s.text_color(palette.text_primary))
                    .on_click(move |_, _, cx| {
                        let _ = this_detect_env_hop.update(cx, |w, _| {
                            w.send_cmd(BackendCmd::DetectEnvironment);
                        });
                    })
                    .child("探测端口"),
            );

            v_flex()
                .w_full()
                .gap(zpx(14.))
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::Waypoints, "前置跳板与路由端口"))
                        .child(field(
                            "默认前置跳板（留空直连）",
                            Input::new(&ws.settings_form.default_local_hop),
                        ))
                        .child(hop_bar)
                        .child(if use_sidebar {
                            h_flex()
                                .w_full()
                                .gap(zpx(12.))
                                .items_end()
                                .child(div().w(zpx(220.)).child(field(
                                    "动态路由端口",
                                    Input::new(&ws.settings_form.ide_router_port),
                                )))
                                .child(
                                    div().flex_1().min_w_0().child(
                                        setting_row_base("toggle-ide-force-http1")
                                            .on_click(move |_, _, cx| {
                                                let _ = this_force_h1.update(cx, |w, cx| {
                                                    w.settings.ide_force_http1 =
                                                        !w.settings.ide_force_http1;
                                                    w.send_cmd(BackendCmd::SaveSettings(
                                                        w.settings.clone(),
                                                    ));
                                                    cx.notify();
                                                });
                                            })
                                            .child(
                                                v_flex()
                                                    .min_w_0()
                                                    .flex_1()
                                                    .gap(zpx(2.))
                                                    .child(
                                                        div()
                                                            .text_size(zpx(12.5))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(palette.text_primary)
                                                            .child("强制 HTTP/1.1"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(zpx(11.))
                                                            .text_color(palette.text_muted)
                                                            .child("减少代理下流式 EOF 断流"),
                                                    ),
                                            )
                                            .child(toggle_switch(
                                                ws.settings.ide_force_http1,
                                                palette,
                                            )),
                                    ),
                                )
                                .into_any_element()
                        } else {
                            v_flex()
                                .w_full()
                                .gap(zpx(10.))
                                .child(field(
                                    "动态路由端口",
                                    Input::new(&ws.settings_form.ide_router_port),
                                ))
                                .child(
                                    setting_row_base("toggle-ide-force-http1")
                                        .on_click(move |_, _, cx| {
                                            let _ = this_force_h1.update(cx, |w, cx| {
                                                w.settings.ide_force_http1 =
                                                    !w.settings.ide_force_http1;
                                                w.send_cmd(BackendCmd::SaveSettings(
                                                    w.settings.clone(),
                                                ));
                                                cx.notify();
                                            });
                                        })
                                        .child(
                                            v_flex()
                                                .min_w_0()
                                                .flex_1()
                                                .gap(zpx(2.))
                                                .child(
                                                    div()
                                                        .text_size(zpx(12.5))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(palette.text_primary)
                                                        .child("强制 HTTP/1.1"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(zpx(11.))
                                                        .text_color(palette.text_muted)
                                                        .child("减少代理下流式 EOF 断流"),
                                                ),
                                        )
                                        .child(toggle_switch(
                                            ws.settings.ide_force_http1,
                                            palette,
                                        )),
                                )
                                .into_any_element()
                        }),
                )
                .child(
                    card_shell()
                        .child(section_header(
                            CatalogIcon::SlidersHorizontal,
                            "台账与控制面协议",
                        ))
                        .child(field(
                            "外部代理台账路径（可选）",
                            Input::new(&ws.settings_form.browser_registry_path),
                        ))
                        .child(if use_sidebar {
                            h_flex()
                                .w_full()
                                .gap(zpx(12.))
                                .child(div().flex_1().min_w_0().child(field(
                                    "Hub User-Agent 版本",
                                    Input::new(&ws.settings_form.hub_version),
                                )))
                                .child(div().flex_1().min_w_0().child(field(
                                    "Hub CL 编号",
                                    Input::new(&ws.settings_form.hub_cl),
                                )))
                                .into_any_element()
                        } else {
                            v_flex()
                                .w_full()
                                .gap(zpx(10.))
                                .child(field(
                                    "Hub User-Agent 版本",
                                    Input::new(&ws.settings_form.hub_version),
                                ))
                                .child(field(
                                    "Hub CL 编号",
                                    Input::new(&ws.settings_form.hub_cl),
                                ))
                                .into_any_element()
                        }),
                )
                .into_any_element()
        }
        SettingsSection::Browser => {
            let this_sync_profiles = this.clone();
            let this_install_camoufox = this.clone();
            let this_pick_camoufox = this.clone();
            let bound_profiles_cnt = ws
                .accounts
                .iter()
                .filter(|a| {
                    a.browser_profile_dir
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|p| std::path::Path::new(p).is_dir())
                        .unwrap_or(false)
                })
                .count();
            let total_accounts_cnt = ws.accounts.len();

            card_shell()
                .child(section_header(CatalogIcon::Globe, "隔离浏览器（Camoufox）"))
                .child(
                    h_flex()
                        .w_full()
                        .px(zpx(12.))
                        .py(zpx(10.))
                        .rounded_xl()
                        .bg(palette.muted_surface_bg)
                        .border_1()
                        .border_color(palette.border)
                        .items_center()
                        .justify_between()
                        .gap(zpx(10.))
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .gap(zpx(2.))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(zpx(7.))
                                        .child(status_dot(
                                            if ws.camoufox.available {
                                                palette.status_ok
                                            } else {
                                                palette.status_warn
                                            },
                                            ws.camoufox.available,
                                            7.,
                                        ))
                                        .child(
                                            div()
                                                .text_size(zpx(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child(if ws.camoufox.available {
                                                    format!(
                                                        "Camoufox 已就绪{}",
                                                        ws.camoufox
                                                            .version
                                                            .as_deref()
                                                            .map(|v| format!(" · {v}"))
                                                            .unwrap_or_default()
                                                    )
                                                } else {
                                                    "未安装 Camoufox".into()
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(zpx(11.))
                                        .text_color(palette.text_muted)
                                        .truncate()
                                        .child(format!(
                                            "已绑定 {bound_profiles_cnt}/{total_accounts_cnt}{}",
                                            ws.camoufox
                                                .executable
                                                .as_deref()
                                                .map(|p| format!(" · {p}"))
                                                .unwrap_or_default()
                                        )),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .gap(zpx(6.))
                                .when(!ws.settings.browser_registry_path.trim().is_empty(), |el| {
                                    el.child(
                                        h_flex()
                                            .id("btn-sync-browser-profiles")
                                            .items_center()
                                            .gap(zpx(5.))
                                            .px(zpx(10.))
                                            .py(zpx(6.))
                                            .rounded_lg()
                                            .bg(palette.subtle_bg)
                                            .border_1()
                                            .border_color(palette.border)
                                            .cursor_pointer()
                                            .text_size(zpx(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.text_secondary)
                                            .on_click(move |_, _, cx| {
                                                let _ = this_sync_profiles.update(cx, |w, _| {
                                                    w.send_cmd(BackendCmd::SyncBrowserProfiles);
                                                });
                                            })
                                            .child(lucide_icon(
                                                CatalogIcon::FolderInput,
                                                12.,
                                                palette.text_secondary,
                                            ))
                                            .child("认领 Profile"),
                                    )
                                })
                                .child({
                                    let installing = ws.camoufox_install.is_some();
                                    h_flex()
                                        .id("btn-install-camoufox")
                                        .items_center()
                                        .gap(zpx(5.))
                                        .px(zpx(11.))
                                        .py(zpx(6.))
                                        .rounded_lg()
                                        .bg(if ws.camoufox.available && !installing {
                                            gpui_kit::Background::from(palette.subtle_bg)
                                        } else {
                                            palette.brand_gradient()
                                        })
                                        .border_1()
                                        .border_color(if ws.camoufox.available && !installing {
                                            palette.border
                                        } else {
                                            palette.accent_indigo
                                        })
                                        .cursor(if installing {
                                            CursorStyle::Arrow
                                        } else {
                                            CursorStyle::PointingHand
                                        })
                                        .opacity(if installing { 0.7 } else { 1.0 })
                                        .text_size(zpx(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if ws.camoufox.available && !installing {
                                            palette.text_secondary
                                        } else {
                                            palette.primary_fg
                                        })
                                        .on_click(move |_, _, cx| {
                                            if installing {
                                                return;
                                            }
                                            let _ = this_install_camoufox.update(cx, |w, _| {
                                                w.send_cmd(BackendCmd::InstallCamoufox { proxy_addr: None });
                                            });
                                        })
                                        .child(lucide_icon(
                                            CatalogIcon::Globe,
                                            12.,
                                            if ws.camoufox.available && !installing {
                                                palette.text_secondary
                                            } else {
                                                palette.primary_fg
                                            },
                                        ))
                                        .child(if installing {
                                            "安装中…"
                                        } else if ws.camoufox.available {
                                            "更新内核"
                                        } else {
                                            "在线安装"
                                        })
                                }),
                        ),
                )
                .when_some(ws.camoufox_install.clone(), |el, prog| {
                    let pct = prog
                        .total_bytes
                        .filter(|&t| t > 0)
                        .map(|t| {
                            ((prog.downloaded_bytes as f64 / t as f64) * 100.0).clamp(0.0, 100.0)
                        })
                        .unwrap_or(0.0);
                    let detail = if let Some(total) = prog.total_bytes.filter(|&t| t > 0) {
                        format!(
                            "{} · {:.0}% ({:.1} / {:.1} MB)",
                            prog.stage,
                            pct,
                            prog.downloaded_bytes as f64 / 1_048_576.0,
                            total as f64 / 1_048_576.0
                        )
                    } else {
                        prog.stage.clone()
                    };
                    el.child(
                        v_flex()
                            .w_full()
                            .gap(zpx(5.))
                            .px(zpx(12.))
                            .py(zpx(8.))
                            .rounded_lg()
                            .bg(palette.indigo_tint)
                            .border_1()
                            .border_color(palette.border)
                            .child(
                                div()
                                    .text_size(zpx(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text_primary)
                                    .child(detail),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(zpx(5.))
                                    .rounded_full()
                                    .bg(palette.subtle_bg)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative((pct as f32 / 100.0).max(0.04)))
                                            .rounded_full()
                                            .bg(palette.status_ok),
                                    ),
                            ),
                    )
                })
                .child({
                    let camoufox_picker = h_flex()
                        .w_full()
                        .gap(zpx(6.))
                        .items_end()
                        .child(div().flex_1().min_w_0().child(field(
                            "Camoufox 路径",
                            Input::new(&ws.settings_form.camoufox_executable),
                        )))
                        .child(
                            div()
                                .id("btn-browse-camoufox")
                                .flex_shrink_0()
                                .px(zpx(10.))
                                .py(zpx(7.))
                                .rounded_lg()
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.card_bg))
                                .text_size(zpx(11.5))
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    let _ = this_pick_camoufox.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::PickExecutablePath {
                                            target: "camoufox".into(),
                                        });
                                    });
                                })
                                .child("浏览…"),
                        );
                    let profiles_field = field(
                        "Profile 存储目录",
                        Input::new(&ws.settings_form.browser_profiles_dir),
                    );
                    if use_sidebar {
                        h_flex()
                            .w_full()
                            .gap(zpx(12.))
                            .items_end()
                            .child(div().flex_1().min_w_0().child(camoufox_picker))
                            .child(div().flex_1().min_w_0().child(profiles_field))
                            .into_any_element()
                    } else {
                        v_flex()
                            .w_full()
                            .gap(zpx(10.))
                            .child(camoufox_picker)
                            .child(profiles_field)
                            .into_any_element()
                    }
                })
                .into_any_element()
        }
        SettingsSection::Sync => render_settings_sync_section(ws, this, palette),
        SettingsSection::Security => {
            let this_restore = this.clone();
            let restore_armed = ws.is_confirm_armed("restore-baseline");
            card_shell()
                .child(section_header(CatalogIcon::ShieldCheck, "安全与基线恢复"))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(zpx(12.))
                        .child(
                            v_flex()
                                .gap(zpx(2.))
                                .child(
                                    div()
                                        .text_size(zpx(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.text_primary)
                                        .child("原机基线回滚"),
                                )
                                .child(
                                    div()
                                        .text_size(zpx(11.))
                                        .text_color(palette.text_muted)
                                        .child("恢复首次接管前的原始凭据与设备指纹"),
                                ),
                        )
                        .child(
                            h_flex()
                                .id("btn-restore-baseline")
                                .items_center()
                                .gap(zpx(5.))
                                .px(zpx(12.))
                                .py(zpx(6.5))
                                .rounded_lg()
                                .border_1()
                                .border_color(if restore_armed {
                                    palette.status_err
                                } else {
                                    palette.status_warn
                                })
                                .bg(if restore_armed {
                                    palette.err_tint
                                } else {
                                    palette.warn_tint
                                })
                                .cursor_pointer()
                                .text_size(zpx(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if restore_armed {
                                    palette.status_err
                                } else {
                                    palette.status_warn
                                })
                                .on_click(move |_, _, cx| {
                                    let _ = this_restore.update(cx, |w, cx| {
                                        if w.arm_or_confirm(
                                            "restore-baseline",
                                            "高危操作：5 秒内再次点击确认回滚原机凭据与设备指纹",
                                            cx,
                                        ) {
                                            w.send_cmd(BackendCmd::RestoreBaseline);
                                        }
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::RotateCcw,
                                    12.5,
                                    if restore_armed {
                                        palette.status_err
                                    } else {
                                        palette.status_warn
                                    },
                                ))
                                .child(if restore_armed {
                                    "确认回滚基线?"
                                } else {
                                    "回滚原机基线"
                                }),
                        ),
                )
                .into_any_element()
        }
    };

    v_flex()
        .size_full()
        .min_h_0()
        .gap(zpx(14.))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(zpx(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.text_primary)
                        .child("设置"),
                )
                .child(if ws.settings_section == SettingsSection::Appearance {
                    h_flex()
                        .id("settings-appearance-autosaved")
                        .items_center()
                        .gap(zpx(5.))
                        .px(zpx(11.))
                        .py(zpx(5.5))
                        .rounded_full()
                        .bg(palette.ok_tint)
                        .border_1()
                        .border_color(palette.status_ok.opacity(0.32))
                        .text_size(zpx(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.status_ok)
                        .child(lucide_icon(CatalogIcon::Check, 12.5, palette.status_ok))
                        .child("已即时生效")
                        .into_any_element()
                } else {
                    h_flex()
                        .id("btn-save-settings")
                        .test_support()
                        .items_center()
                        .gap(zpx(6.))
                        .px(zpx(15.))
                        .py(zpx(7.5))
                        .rounded_lg()
                        .bg(palette.brand_gradient())
                        .shadow(palette.button_shadow())
                        .cursor_pointer()
                        .text_size(zpx(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.primary_fg)
                        .on_click(move |_, _, cx| {
                            let _ = this_save.update(cx, |w, cx| w.submit_settings(cx));
                        })
                        .child(lucide_icon(CatalogIcon::Check, 13., palette.primary_fg))
                        .child("保存设置")
                        .into_any_element()
                }),
        )
        .child(if use_sidebar {
            h_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(zpx(palette.scale(16.)))
                .items_start()
                .child(nav_rail)
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-detail-scroll-{:?}",
                            ws.settings_section
                        )))
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_y_scroll()
                        .pr(zpx(4.))
                        .pb(zpx(16.))
                        .child(detail_panel),
                )
                .into_any_element()
        } else {
            v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(zpx(palette.scale(12.)))
                .child(nav_rail)
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-detail-scroll-{:?}",
                            ws.settings_section
                        )))
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .pr(zpx(4.))
                        .pb(zpx(16.))
                        .child(detail_panel),
                )
                .into_any_element()
        })
}

/// 独立抽离「加密同步 (.agybundle)」设置面板，避免 `render_settings` 在 debug 下单函数栈帧膨胀。
#[inline(never)]
fn render_settings_sync_section(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> AnyElement {
    let field = |label: &'static str, input: AnyElement| {
        v_flex()
            .w_full()
            .gap(zpx(5.))
            .child(
                div()
                    .text_size(zpx(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.text_secondary)
                    .child(label),
            )
            .child(input)
    };
    let section_header = |icon: CatalogIcon, title: &'static str| {
        h_flex()
            .w_full()
            .items_center()
            .gap(zpx(9.))
            .pb(zpx(10.))
            .border_b_1()
            .border_color(palette.divider)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(zpx(28.))
                    .rounded_lg()
                    .bg(palette.indigo_tint)
                    .child(lucide_icon(icon, 14., palette.accent_indigo)),
            )
            .child(
                div()
                    .text_size(zpx(13.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text_primary)
                    .child(title),
            )
    };
    let card_shell = || {
        v_flex()
            .w_full()
            .p(zpx(18.))
            .gap(zpx(12.))
            .rounded_2xl()
            .bg(palette.card_bg)
            .border_1()
            .border_color(palette.border)
            .shadow(palette.card_shadow(false))
    };
    let setting_row_base = |id: &'static str| {
        h_flex()
            .id(id)
            .w_full()
            .items_center()
            .justify_between()
            .gap(zpx(14.))
            .px(zpx(12.))
            .py(zpx(10.))
            .rounded_xl()
            .bg(palette.muted_surface_bg)
            .border_1()
            .border_color(palette.border)
            .hover(|s| s.bg(palette.subtle_bg))
            .cursor_pointer()
    };

    let busy = ws.bundle_busy;
    let with_profiles = ws.bundle_export_with_profiles;
    let replace_mode = ws.bundle_import_replace;
    let sync_hop = ws.bundle_import_sync_hop;
    let this_prof = this.clone();
    let this_exp = this.clone();
    let this_mode_merge = this.clone();
    let this_mode_rep = this.clone();
    let this_hop = this.clone();
    let this_imp = this.clone();

    v_flex()
        .w_full()
        .gap(zpx(14.))
        .child(
            card_shell()
                .child(section_header(
                    CatalogIcon::Download,
                    "导出加密同步包 (.agybundle)",
                ))
                .child(
                    div()
                        .text_size(zpx(11.5))
                        .text_color(palette.text_muted)
                        .child(format!(
                            "使用 PBKDF2-HMAC-SHA256（60 万轮）+ AES-256-GCM 端到端加密，可将当前 {} 个代理、{} 个账号凭据、设备指纹与接力顺位安全备份或迁移至其他 Mac 设备。",
                            ws.proxies.len(),
                            ws.accounts.len()
                        )),
                )
                .child(field(
                    "加密口令",
                    Input::new(&ws.bundle_export_pass_input)
                        .mask_toggle()
                        .into_any_element(),
                ))
                .child(
                    setting_row_base("toggle-bundle-with-profiles")
                        .on_click(move |_, _, cx| {
                            let _ = this_prof.update(cx, |w, cx| {
                                w.bundle_export_with_profiles = !w.bundle_export_with_profiles;
                                cx.notify();
                            });
                        })
                        .child(
                            v_flex()
                                .gap(zpx(2.))
                                .child(
                                    div()
                                        .text_size(zpx(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.text_primary)
                                        .child("附带 Camoufox 浏览器登录态"),
                                )
                                .child(
                                    div()
                                        .text_size(zpx(11.))
                                        .text_color(palette.text_muted)
                                        .child("关闭时仅导出账号与代理台账（约几十 KB），开启后自动剔除缓存与锁文件"),
                                ),
                        )
                        .child(toggle_switch(with_profiles, palette)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .child(
                            h_flex()
                                .id("btn-export-sync-bundle")
                                .test_support()
                                .items_center()
                                .gap(zpx(6.))
                                .px(zpx(14.))
                                .py(zpx(7.5))
                                .rounded_lg()
                                .bg(palette.brand_gradient())
                                .shadow(palette.button_shadow())
                                .cursor(if busy {
                                    CursorStyle::Arrow
                                } else {
                                    CursorStyle::PointingHand
                                })
                                .opacity(if busy { 0.55 } else { 1.0 })
                                .text_size(zpx(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.primary_fg)
                                .on_click(move |_, _, cx| {
                                    if busy {
                                        return;
                                    }
                                    let _ = this_exp.update(cx, |w, cx| {
                                        let pass = w
                                            .bundle_export_pass_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_string();
                                        if pass.chars().count() < 4 {
                                            w.set_toast(
                                                ToastKind::Err,
                                                "请先输入至少 4 位加密口令",
                                            );
                                            cx.notify();
                                            return;
                                        }
                                        w.bundle_busy = true;
                                        let with_bp = w.bundle_export_with_profiles;
                                        w.send_cmd(BackendCmd::ExportSyncBundle {
                                            passphrase: pass,
                                            with_browser_profiles: with_bp,
                                        });
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Download,
                                    13.,
                                    palette.primary_fg,
                                ))
                                .child(if busy {
                                    "处理中…"
                                } else {
                                    "加密导出 .agybundle"
                                }),
                        ),
                ),
        )
        .child(
            card_shell()
                .child(section_header(
                    CatalogIcon::FolderInput,
                    "导入加密同步包 (.agybundle)",
                ))
                .child(
                    div()
                        .text_size(zpx(11.5))
                        .text_color(palette.text_muted)
                        .child("解密后自动以本机 macOS 原生密钥（mac_cc_v1）重新加密落盘；默认保留本机前置跳板，不会误串来源设备的本地代理端口。"),
                )
                .child(field(
                    "解密口令",
                    Input::new(&ws.bundle_import_pass_input)
                        .mask_toggle()
                        .into_any_element(),
                ))
                .child(
                    h_flex()
                        .w_full()
                        .px(zpx(12.))
                        .py(zpx(9.))
                        .rounded_xl()
                        .bg(palette.muted_surface_bg)
                        .border_1()
                        .border_color(palette.border)
                        .items_center()
                        .justify_between()
                        .gap(zpx(10.))
                        .child(
                            v_flex()
                                .gap(zpx(2.))
                                .child(
                                    div()
                                        .text_size(zpx(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.text_primary)
                                        .child("导入模式"),
                                )
                                .child(
                                    div()
                                        .text_size(zpx(11.))
                                        .text_color(palette.text_muted)
                                        .child("智能合并按邮箱与出口地址去重更新；覆盖替换将清空本机现有号池"),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .p(zpx(3.))
                                .gap(zpx(2.))
                                .rounded_lg()
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.border)
                                .child(
                                    div()
                                        .id("bundle-mode-merge")
                                        .px(zpx(10.))
                                        .py(zpx(4.))
                                        .rounded_md()
                                        .bg(if !replace_mode {
                                            palette.card_solid_bg
                                        } else {
                                            Hsla::transparent_black()
                                        })
                                        .cursor_pointer()
                                        .text_size(zpx(11.5))
                                        .font_weight(if !replace_mode {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if !replace_mode {
                                            palette.text_primary
                                        } else {
                                            palette.text_secondary
                                        })
                                        .on_click(move |_, _, cx| {
                                            let _ = this_mode_merge.update(cx, |w, cx| {
                                                w.bundle_import_replace = false;
                                                cx.notify();
                                            });
                                        })
                                        .child("智能合并"),
                                )
                                .child(
                                    div()
                                        .id("bundle-mode-replace")
                                        .px(zpx(10.))
                                        .py(zpx(4.))
                                        .rounded_md()
                                        .bg(if replace_mode {
                                            palette.err_tint
                                        } else {
                                            Hsla::transparent_black()
                                        })
                                        .cursor_pointer()
                                        .text_size(zpx(11.5))
                                        .font_weight(if replace_mode {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if replace_mode {
                                            palette.status_err
                                        } else {
                                            palette.text_secondary
                                        })
                                        .on_click(move |_, _, cx| {
                                            let _ = this_mode_rep.update(cx, |w, cx| {
                                                w.bundle_import_replace = true;
                                                cx.notify();
                                            });
                                        })
                                        .child("覆盖替换"),
                                ),
                        ),
                )
                .child(
                    setting_row_base("toggle-bundle-sync-hop")
                        .on_click(move |_, _, cx| {
                            let _ = this_hop.update(cx, |w, cx| {
                                w.bundle_import_sync_hop = !w.bundle_import_sync_hop;
                                cx.notify();
                            });
                        })
                        .child(
                            v_flex()
                                .gap(zpx(2.))
                                .child(
                                    div()
                                        .text_size(zpx(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.text_primary)
                                        .child("同步来源端前置代理跳板"),
                                )
                                .child(
                                    div()
                                        .text_size(zpx(11.))
                                        .text_color(palette.text_muted)
                                        .child("仅同环境完全镜像迁移时建议开启，默认关闭以保留本机前置代理设置"),
                                ),
                        )
                        .child(toggle_switch(sync_hop, palette)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .child(
                            h_flex()
                                .id("btn-import-sync-bundle")
                                .test_support()
                                .items_center()
                                .gap(zpx(6.))
                                .px(zpx(14.))
                                .py(zpx(7.5))
                                .rounded_lg()
                                .border_1()
                                .border_color(if replace_mode {
                                    palette.status_err.opacity(0.55)
                                } else {
                                    palette.border_strong
                                })
                                .bg(if replace_mode {
                                    palette.err_tint
                                } else {
                                    palette.card_solid_bg
                                })
                                .hover(|s| {
                                    s.bg(if replace_mode {
                                        palette.err_tint
                                    } else {
                                        palette.subtle_bg
                                    })
                                })
                                .cursor(if busy {
                                    CursorStyle::Arrow
                                } else {
                                    CursorStyle::PointingHand
                                })
                                .opacity(if busy { 0.55 } else { 1.0 })
                                .text_size(zpx(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if replace_mode {
                                    palette.status_err
                                } else {
                                    palette.text_primary
                                })
                                .on_click(move |_, _, cx| {
                                    if busy {
                                        return;
                                    }
                                    let _ = this_imp.update(cx, |w, cx| {
                                        let pass = w
                                            .bundle_import_pass_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_string();
                                        if pass.chars().count() < 4 {
                                            w.set_toast(
                                                ToastKind::Err,
                                                "请先输入同步包解密口令（至少 4 位）",
                                            );
                                            cx.notify();
                                            return;
                                        }
                                        w.bundle_busy = true;
                                        let rep = w.bundle_import_replace;
                                        let sh = w.bundle_import_sync_hop;
                                        w.send_cmd(BackendCmd::ImportSyncBundle {
                                            passphrase: pass,
                                            replace: rep,
                                            sync_local_hop: sh,
                                        });
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::FolderInput,
                                    13.,
                                    if replace_mode {
                                        palette.status_err
                                    } else {
                                        palette.text_primary
                                    },
                                ))
                                .child(if busy {
                                    "处理中…"
                                } else {
                                    "选择 .agybundle 导入"
                                }),
                        ),
                ),
        )
        .into_any_element()
}
