use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::daemon::BackendCmd;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{status_dot, toggle_switch};
use crate::ui::workspace::{
    EventsViewTab, NavTab, ProxyLogFilter, SettingsSection, ToastKind, Workspace,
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
        .p(px(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(px(2.))
        .child(
            h_flex()
                .id("events-tab-account")
                .test_support()
                .items_center()
                .gap(px(5.))
                .px(px(10.))
                .py(px(4.5))
                .rounded_md()
                .cursor_pointer()
                .bg(if ws.events_tab == EventsViewTab::Account {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
                })
                .text_size(px(12.))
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
                        .text_size(px(10.5))
                        .text_color(palette.text_faint)
                        .child(account_total.to_string()),
                ),
        )
        .child(
            h_flex()
                .id("events-tab-proxy")
                .test_support()
                .items_center()
                .gap(px(5.))
                .px(px(10.))
                .py(px(4.5))
                .rounded_md()
                .cursor_pointer()
                .bg(if ws.events_tab == EventsViewTab::Proxy {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
                })
                .text_size(px(12.))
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
                        .text_size(px(10.5))
                        .text_color(palette.text_faint)
                        .child(proxy_total.to_string()),
                ),
        );

    let header = h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            h_flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.text_primary)
                        .child("审计日志"),
                )
                .child(tab_seg),
        )
        .child(
            h_flex()
                .items_center()
                .gap(px(8.))
                .child(ws.render_search_box(this, palette))
                .when(ws.events_tab == EventsViewTab::Proxy, |el| {
                    el.child(
                        h_flex()
                            .id("btn-proxy-log-refresh")
                            .items_center()
                            .gap(px(5.))
                            .px(px(10.))
                            .py(px(5.5))
                            .rounded_lg()
                            .border_1()
                            .border_color(palette.border)
                            .bg(palette.card_solid_bg)
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.subtle_bg))
                            .text_size(px(11.5))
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

            let mut rows = v_flex().w_full().gap(px(7.)).pb(px(12.));
            if filtered.is_empty() {
                rows = rows.child(
                    v_flex()
                        .p(px(40.))
                        .gap(px(8.))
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
                                .text_size(px(13.))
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
                            .px(px(14.))
                            .py(px(10.))
                            .gap(px(5.))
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
                                    .gap(px(10.))
                                    .child(
                                        h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .items_center()
                                            .gap(px(8.))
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
                                                    .text_size(px(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.text_primary)
                                                    .truncate()
                                                    .child(disp_email),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px(px(7.))
                                                    .py(px(1.5))
                                                    .rounded_full()
                                                    .bg(palette.indigo_tint)
                                                    .text_size(px(10.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.accent_indigo)
                                                    .child(ev.target.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(11.))
                                            .text_color(palette.text_faint)
                                            .child(ts),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .pl(px(15.5))
                                    .text_size(px(12.))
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
                .pr(px(4.))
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
                        .gap(px(5.))
                        .px(px(10.))
                        .py(px(4.5))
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
                        .text_size(px(11.5))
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
                                .text_size(px(10.))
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
                .gap(px(7.))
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

            let mut rows = v_flex().w_full().gap(px(6.)).pb(px(12.));
            if filtered.is_empty() {
                rows = rows.child(
                    v_flex()
                        .p(px(40.))
                        .gap(px(8.))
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
                                .text_size(px(13.))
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
                            .px(px(12.))
                            .py(px(8.5))
                            .gap(px(10.))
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
                                    .gap(px(8.))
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
                                            .px(px(6.))
                                            .py(px(1.5))
                                            .rounded_md()
                                            .bg(palette.subtle_bg)
                                            .text_size(px(10.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.text_secondary)
                                            .child(r.proto.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(11.))
                                            .text_color(palette.text_faint)
                                            .child(format!(":{} {}", r.port, r.source_label)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.))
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
                                    .gap(px(8.))
                                    .when(!r.egress.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .max_w(px(160.))
                                                .truncate()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .child(format!("→ {}", r.egress)),
                                        )
                                    })
                                    .child(
                                        div()
                                            .px(px(7.))
                                            .py(px(1.5))
                                            .rounded_full()
                                            .bg(badge_bg)
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(badge_fg)
                                            .child(route_label),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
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
                .gap(px(10.))
                .child(filter_bar)
                .child(
                    div()
                        .id("proxy-events-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .pr(px(4.))
                        .child(rows),
                )
                .into_any_element()
        }
    };

    v_flex()
        .size_full()
        .min_h_0()
        .gap(px(12.))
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
            .gap(px(5.))
            .child(
                div()
                    .text_size(px(11.5))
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
            .gap(px(9.))
            .pb(px(10.))
            .border_b_1()
            .border_color(palette.divider)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.))
                    .rounded_lg()
                    .bg(palette.indigo_tint)
                    .child(lucide_icon(icon, 14., palette.accent_indigo)),
            )
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text_primary)
                    .child(title),
            )
    };

    let card_shell = || {
        v_flex()
            .w_full()
            .p(px(18.))
            .gap(px(12.))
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
            .gap(px(14.))
            .px(px(12.))
            .py(px(10.))
            .rounded_xl()
            .bg(palette.muted_surface_bg)
            .border_1()
            .border_color(palette.border)
            .hover(|s| s.bg(palette.subtle_bg))
            .cursor_pointer()
    };

    let categories: [(SettingsSection, &'static str, &'static str, CatalogIcon); 4] = [
        (
            SettingsSection::General,
            "settings-cat-general",
            "常规与托盘",
            CatalogIcon::Rocket,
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
            SettingsSection::Security,
            "settings-cat-security",
            "终端与安全",
            CatalogIcon::Terminal,
        ),
    ];

    let mut nav_rail = v_flex()
        .w(px(192.))
        .flex_shrink_0()
        .p(px(6.))
        .gap(px(4.))
        .rounded_2xl()
        .bg(palette.card_bg)
        .border_1()
        .border_color(palette.border)
        .shadow(palette.card_shadow(false));

    for (sec, id, title, icon) in categories {
        let active = ws.settings_section == sec;
        let this_sec = this.clone();
        nav_rail = nav_rail.child(
            h_flex()
                .id(id)
                .test_support()
                .w_full()
                .items_center()
                .gap(px(9.))
                .px(px(11.))
                .py(px(9.))
                .rounded_xl()
                .bg(if active {
                    palette.indigo_tint
                } else {
                    Hsla::transparent_black()
                })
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
                    14.5,
                    if active {
                        palette.accent_indigo
                    } else {
                        palette.text_muted
                    },
                ))
                .child(
                    div()
                        .text_size(px(12.5))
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
            let this_auto_ref = this.clone();
            let this_open_onboarding = this.clone();

            let interval_options: [(u64, &str); 4] = [
                (30, "30 分钟"),
                (60, "1 小时"),
                (120, "2 小时"),
                (360, "6 小时"),
            ];
            let mut interval_pills = h_flex()
                .p(px(3.))
                .rounded_lg()
                .bg(palette.subtle_bg)
                .border_1()
                .border_color(palette.border)
                .gap(px(2.));
            for (idx, (mins, label)) in interval_options.iter().enumerate() {
                let active = ws.settings.quota_auto_refresh_interval_mins == *mins;
                let this_pick = this.clone();
                let next_mins = *mins;
                interval_pills = interval_pills.child(
                    div()
                        .id(("quota-ref-interval-pill", idx))
                        .px(px(9.))
                        .py(px(4.))
                        .rounded_md()
                        .bg(if active {
                            palette.card_solid_bg
                        } else {
                            Hsla::transparent_black()
                        })
                        .when(active, |el| el.shadow(palette.button_shadow()))
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            palette.text_primary
                        } else {
                            palette.text_muted
                        })
                        .on_click(move |_, _, cx| {
                            let _ = this_pick.update(cx, |w, cx| {
                                w.settings.quota_auto_refresh_interval_mins = next_mins;
                                w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                cx.notify();
                            });
                        })
                        .child(*label),
                );
            }

            let scope_options: [(&str, &str); 3] = [
                ("non_banned", "全部非封禁"),
                ("healthy", "仅健康号"),
                ("paid", "仅 Ultra/Pro"),
            ];
            let mut scope_pills = h_flex()
                .p(px(3.))
                .rounded_lg()
                .bg(palette.subtle_bg)
                .border_1()
                .border_color(palette.border)
                .gap(px(2.));
            for (idx, (val, label)) in scope_options.iter().enumerate() {
                let active = ws.settings.quota_auto_refresh_scope == *val;
                let this_pick = this.clone();
                let next_val = (*val).to_string();
                scope_pills = scope_pills.child(
                    div()
                        .id(("quota-ref-scope-pill", idx))
                        .px(px(9.))
                        .py(px(4.))
                        .rounded_md()
                        .bg(if active {
                            palette.card_solid_bg
                        } else {
                            Hsla::transparent_black()
                        })
                        .when(active, |el| el.shadow(palette.button_shadow()))
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            palette.text_primary
                        } else {
                            palette.text_muted
                        })
                        .on_click(move |_, _, cx| {
                            let v = next_val.clone();
                            let _ = this_pick.update(cx, |w, cx| {
                                w.settings.quota_auto_refresh_scope = v;
                                w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                cx.notify();
                            });
                        })
                        .child(*label),
                );
            }

            v_flex()
                .w_full()
                .gap(px(14.))
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::Sparkles, "首次初始化与路径自愈"))
                        .child(
                            h_flex()
                                .w_full()
                                .px(px(12.))
                                .py(px(10.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .items_center()
                                .justify_between()
                                .gap(px(10.))
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .flex_1()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child("环境体检与一键接管向导"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .child("支持随时重跑环境探测与四件套配置；每次启动也会自动校准搬家后的快捷方式/自启/shims/statusLine 路径"),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("btn-reopen-onboarding")
                                        .flex_shrink_0()
                                        .px(px(11.))
                                        .py(px(6.))
                                        .rounded_lg()
                                        .bg(palette.card_solid_bg)
                                        .border_1()
                                        .border_color(palette.border)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.subtle_bg))
                                        .text_size(px(11.5))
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
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child("开机自动启动"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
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
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child("关闭窗口时最小化到托盘"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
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
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child("账号一键遮蔽（隐私模式）"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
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
                        .child(div().max_w(px(300.)).child(field(
                            "手动切换冷却提示（分钟，0 关闭）",
                            Input::new(&ws.settings_form.switch_cooldown_minutes),
                        ))),
                )
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::RefreshCw, "状态巡检"))
                        .child(
                            setting_row_base("toggle-quota-auto-refresh")
                                .on_click(move |_, _, cx| {
                                    let _ = this_auto_ref.update(cx, |w, cx| {
                                        w.settings.quota_auto_refresh_enabled =
                                            !w.settings.quota_auto_refresh_enabled;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(
                                    v_flex()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child("后台定时巡检"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .child("按绑定出口串行检测掉级与额度"),
                                        ),
                                )
                                .child(toggle_switch(
                                    ws.settings.quota_auto_refresh_enabled,
                                    palette,
                                )),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .px(px(12.))
                                .py(px(10.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .items_center()
                                .justify_between()
                                .gap(px(12.))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_primary)
                                        .child("巡检周期"),
                                )
                                .child(interval_pills),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .px(px(12.))
                                .py(px(10.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .items_center()
                                .justify_between()
                                .gap(px(12.))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_primary)
                                        .child("巡检范围"),
                                )
                                .child(scope_pills),
                        ),
                )
                .into_any_element()
        }
        SettingsSection::Proxy => {
            let this_clear_hop = this.clone();
            let this_detect_env_hop = this.clone();
            let this_force_h1 = this.clone();
            let this_open_routing = this.clone();

            let mut hop_bar = h_flex().w_full().flex_wrap().items_center().gap(px(6.));
            hop_bar = hop_bar.child(
                div()
                    .text_size(px(11.))
                    .text_color(palette.text_muted)
                    .child("快速选择："),
            );
            hop_bar = hop_bar.child(
                div()
                    .id("hop-quick-direct")
                    .px(px(8.))
                    .py(px(3.))
                    .rounded_md()
                    .bg(if ws.settings.default_local_hop.trim().is_empty() {
                        palette.ok_tint
                    } else {
                        palette.subtle_bg
                    })
                    .border_1()
                    .border_color(palette.border)
                    .cursor_pointer()
                    .text_size(px(11.))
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
                        .px(px(8.))
                        .py(px(3.))
                        .rounded_md()
                        .bg(if active {
                            palette.indigo_tint
                        } else {
                            palette.subtle_bg
                        })
                        .border_1()
                        .border_color(palette.border)
                        .cursor_pointer()
                        .text_size(px(11.))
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
                    .px(px(8.))
                    .py(px(3.))
                    .rounded_md()
                    .bg(palette.subtle_bg)
                    .border_1()
                    .border_color(palette.border)
                    .cursor_pointer()
                    .text_size(px(11.))
                    .text_color(palette.text_muted)
                    .hover(|s| s.text_color(palette.text_primary))
                    .on_click(move |_, _, cx| {
                        let _ = this_detect_env_hop.update(cx, |w, _| {
                            w.send_cmd(BackendCmd::DetectEnvironment);
                        });
                    })
                    .child("探测端口"),
            );

            let is_split_mode = !ws.settings.ide_route_mode.eq_ignore_ascii_case("global");

            v_flex()
                .w_full()
                .gap(px(14.))
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::Waypoints, "前置跳板与路由端口"))
                        .child(
                            h_flex()
                                .id("settings-goto-routing")
                                .w_full()
                                .px(px(12.))
                                .py(px(10.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .items_center()
                                .justify_between()
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .on_click(move |_, window, cx| {
                                    let _ = this_open_routing.update(cx, |w, cx| {
                                        w.switch_tab(NavTab::Routing, window, cx);
                                    });
                                })
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(lucide_icon(
                                            CatalogIcon::GitBranch,
                                            14.,
                                            palette.accent_indigo,
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child(if is_split_mode {
                                                    "出站模式与三栏规则（当前：智能分流）"
                                                } else {
                                                    "出站模式与三栏规则（当前：全局账号代理）"
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.accent_indigo)
                                        .child("前往「出站路由」→"),
                                ),
                        )
                        .child(field(
                            "默认前置跳板（留空直连）",
                            Input::new(&ws.settings_form.default_local_hop),
                        ))
                        .child(hop_bar)
                        .child(
                            h_flex()
                                .w_full()
                                .gap(px(12.))
                                .items_end()
                                .child(div().w(px(220.)).child(field(
                                    "动态路由端口",
                                    Input::new(&ws.settings_form.ide_router_port),
                                )))
                                .child(
                                    div().flex_1().child(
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
                                                    .gap(px(2.))
                                                    .child(
                                                        div()
                                                            .text_size(px(12.5))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(palette.text_primary)
                                                            .child("强制 HTTP/1.1"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.))
                                                            .text_color(palette.text_muted)
                                                            .child("减少代理下流式 EOF 断流"),
                                                    ),
                                            )
                                            .child(toggle_switch(
                                                ws.settings.ide_force_http1,
                                                palette,
                                            )),
                                    ),
                                ),
                        ),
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
                        .child(
                            h_flex()
                                .w_full()
                                .gap(px(12.))
                                .child(div().flex_1().child(field(
                                    "Hub User-Agent 版本",
                                    Input::new(&ws.settings_form.hub_version),
                                )))
                                .child(div().flex_1().child(field(
                                    "Hub CL 编号",
                                    Input::new(&ws.settings_form.hub_cl),
                                ))),
                        ),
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
                        .px(px(12.))
                        .py(px(10.))
                        .rounded_xl()
                        .bg(palette.muted_surface_bg)
                        .border_1()
                        .border_color(palette.border)
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .gap(px(2.))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(px(7.))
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
                                                .text_size(px(12.5))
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
                                        .text_size(px(11.))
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
                                .gap(px(6.))
                                .when(!ws.settings.browser_registry_path.trim().is_empty(), |el| {
                                    el.child(
                                        h_flex()
                                            .id("btn-sync-browser-profiles")
                                            .items_center()
                                            .gap(px(5.))
                                            .px(px(10.))
                                            .py(px(6.))
                                            .rounded_lg()
                                            .bg(palette.subtle_bg)
                                            .border_1()
                                            .border_color(palette.border)
                                            .cursor_pointer()
                                            .text_size(px(11.5))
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
                                        .gap(px(5.))
                                        .px(px(11.))
                                        .py(px(6.))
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
                                        .text_size(px(11.5))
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
                            .gap(px(5.))
                            .px(px(12.))
                            .py(px(8.))
                            .rounded_lg()
                            .bg(palette.indigo_tint)
                            .border_1()
                            .border_color(palette.border)
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text_primary)
                                    .child(detail),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(5.))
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
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(12.))
                        .items_end()
                        .child(
                            h_flex()
                                .flex_1()
                                .gap(px(6.))
                                .items_end()
                                .child(div().flex_1().child(field(
                                    "Camoufox 路径",
                                    Input::new(&ws.settings_form.camoufox_executable),
                                )))
                                .child(
                                    div()
                                        .id("btn-browse-camoufox")
                                        .px(px(10.))
                                        .py(px(7.))
                                        .rounded_lg()
                                        .bg(palette.subtle_bg)
                                        .border_1()
                                        .border_color(palette.border)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.card_bg))
                                        .text_size(px(11.5))
                                        .text_color(palette.text_secondary)
                                        .on_click(move |_, _, cx| {
                                            let _ = this_pick_camoufox.update(cx, |w, _| {
                                                w.send_cmd(BackendCmd::PickExecutablePath {
                                                    target: "camoufox".into(),
                                                });
                                            });
                                        })
                                        .child("浏览…"),
                                ),
                        )
                        .child(div().flex_1().child(field(
                            "Profile 存储目录",
                            Input::new(&ws.settings_form.browser_profiles_dir),
                        ))),
                )
                .into_any_element()
        }
        SettingsSection::Security => {
            let this_sync_file = this.clone();
            let this_restore = this.clone();
            let this_install_shims = this.clone();
            let this_override_agy = this.clone();
            let this_clean_legacy = this.clone();
            let this_toggle_statusline = this.clone();

            let shims_installed = ws.cli_shims.installed;
            let sl_enabled = ws.cli_statusline.enabled && ws.cli_statusline.points_to_current_cli;
            let sl_stale = ws.cli_statusline.enabled && !ws.cli_statusline.points_to_current_cli;
            let mut sl_feature_chips = h_flex().w_full().flex_wrap().gap(px(5.));
            for feat in [
                "上下文进度条 & 缓存率",
                "生成速度 tok/s",
                "5H / 周剩余额度",
                "账号与专属出口",
                "会话估算费用",
            ] {
                sl_feature_chips = sl_feature_chips.child(
                    div()
                        .px(px(8.))
                        .py(px(2.5))
                        .rounded_md()
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.border)
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_secondary)
                        .child(feat),
                );
            }
            let mut cmd_chips = h_flex().w_full().flex_wrap().gap(px(5.));
            for cmd in &ws.cli_shims.generated_commands {
                let is_agy = cmd == "agy" || cmd.starts_with("agy-");
                cmd_chips = cmd_chips.child(
                    div()
                        .px(px(8.))
                        .py(px(2.5))
                        .rounded_md()
                        .bg(if is_agy {
                            palette.indigo_tint
                        } else {
                            palette.subtle_bg
                        })
                        .border_1()
                        .border_color(if is_agy {
                            palette.accent_indigo.opacity(0.32)
                        } else {
                            palette.border
                        })
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if is_agy {
                            palette.accent_indigo
                        } else {
                            palette.text_primary
                        })
                        .child(cmd.clone()),
                );
            }

            let this_go_mcp = this.clone();

            v_flex()
                .w_full()
                .gap(px(14.))
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::Terminal, "终端启动器（agyr）"))
                        .child(
                            h_flex()
                                .w_full()
                                .px(px(12.))
                                .py(px(10.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .items_center()
                                .justify_between()
                                .gap(px(10.))
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .flex_1()
                                        .gap(px(2.))
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap(px(7.))
                                                .child(status_dot(
                                                    if shims_installed {
                                                        palette.status_ok
                                                    } else {
                                                        palette.status_idle
                                                    },
                                                    shims_installed,
                                                    7.,
                                                ))
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(palette.text_primary)
                                                        .child(if shims_installed {
                                                            "agyr 终端命令已安装"
                                                        } else {
                                                            "未安装 agyr 终端命令"
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .truncate()
                                                .child(if shims_installed {
                                                    format!(
                                                        "任意目录输入 agyr / agyr-<别名> 自动隔离启动 · {}",
                                                        ws.cli_shims.shims_dir
                                                    )
                                                } else {
                                                    "在任意文件夹直接输入 agyr 自动走当前账号隔离代理（Fail-Closed）"
                                                        .to_string()
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("btn-toggle-cli-shims")
                                        .flex_shrink_0()
                                        .px(px(11.))
                                        .py(px(6.))
                                        .rounded_lg()
                                        .bg(if shims_installed {
                                            gpui_kit::Background::from(palette.subtle_bg)
                                        } else {
                                            palette.brand_gradient()
                                        })
                                        .border_1()
                                        .border_color(if shims_installed {
                                            palette.border
                                        } else {
                                            palette.primary_bg
                                        })
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.88))
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if shims_installed {
                                            palette.text_secondary
                                        } else {
                                            palette.primary_fg
                                        })
                                        .on_click(move |_, _, cx| {
                                            let _ = this_install_shims.update(cx, |w, _| {
                                                if w.cli_shims.installed {
                                                    w.send_cmd(BackendCmd::UninstallCliShims);
                                                } else {
                                                    w.send_cmd(BackendCmd::InstallCliShims);
                                                }
                                            });
                                        })
                                        .child(if shims_installed {
                                            "卸载命令"
                                        } else {
                                            "安装 agyr"
                                        }),
                                ),
                        )
                        .child(
                            setting_row_base("toggle-cli-override-agy")
                                .on_click(move |_, _, cx| {
                                    let _ = this_override_agy.update(cx, |w, cx| {
                                        w.settings.cli_override_agy = !w.settings.cli_override_agy;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(
                                    v_flex()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child("将原命令 agy 托管指向 agyr"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .child("默认与原 agy 共存；开启后同时生成 agy 与 agy-<别名>"),
                                        ),
                                )
                                .child(toggle_switch(ws.settings.cli_override_agy, palette)),
                        )
                        .when(!ws.cli_shims.generated_commands.is_empty(), |el| {
                            el.child(
                                v_flex()
                                    .w_full()
                                    .gap(px(5.))
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(palette.text_muted)
                                            .child("已生成命令（在「账号 → 管理」设置短别名自动同步）："),
                                    )
                                    .child(cmd_chips),
                            )
                        })
                        .when_some(
                            ws.cli_shims.legacy_ps_profile_conflict.clone(),
                            |el, conflict_path| {
                                el.child(
                                    h_flex()
                                        .w_full()
                                        .px(px(12.))
                                        .py(px(9.))
                                        .rounded_xl()
                                        .bg(palette.warn_tint)
                                        .border_1()
                                        .border_color(palette.status_warn)
                                        .items_center()
                                        .justify_between()
                                        .gap(px(10.))
                                        .child(
                                            v_flex()
                                                .min_w_0()
                                                .flex_1()
                                                .gap(px(2.))
                                                .child(
                                                    div()
                                                        .text_size(px(12.))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(palette.status_warn)
                                                        .child("检测到旧版 10808 PowerShell agy 包装函数（会抢占 agy 命令导致串 IP）"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.5))
                                                        .text_color(palette.text_secondary)
                                                        .truncate()
                                                        .child(conflict_path),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("btn-clean-legacy-ps-profile")
                                                .flex_shrink_0()
                                                .px(px(10.))
                                                .py(px(5.5))
                                                .rounded_lg()
                                                .bg(palette.card_solid_bg)
                                                .border_1()
                                                .border_color(palette.status_warn)
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.88))
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.status_warn)
                                                .on_click(move |_, _, cx| {
                                                    let _ = this_clean_legacy.update(cx, |w, _| {
                                                        w.send_cmd(
                                                            BackendCmd::CleanLegacyPsProfile,
                                                        );
                                                    });
                                                })
                                                .child("备份并清理"),
                                        ),
                                )
                            },
                        ),
                )
                .child(
                    card_shell()
                        .child(section_header(
                            CatalogIcon::Activity,
                            "agy CLI 底部遥测状态栏（statusLine）",
                        ))
                        .child(
                            h_flex()
                                .w_full()
                                .px(px(12.))
                                .py(px(10.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .items_center()
                                .justify_between()
                                .gap(px(10.))
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .flex_1()
                                        .gap(px(2.))
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap(px(7.))
                                                .child(status_dot(
                                                    if sl_enabled {
                                                        palette.status_ok
                                                    } else if sl_stale {
                                                        palette.status_warn
                                                    } else {
                                                        palette.status_idle
                                                    },
                                                    sl_enabled,
                                                    7.,
                                                ))
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(palette.text_primary)
                                                        .child(if sl_enabled {
                                                            "已启用 agy CLI 原生 2 行遥测状态栏"
                                                        } else if sl_stale {
                                                            "已配置自定义状态栏（指向旧路径/其他命令）"
                                                        } else {
                                                            "未启用 agy CLI 遥测状态栏"
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .truncate()
                                                .child(if ws.cli_statusline.settings_path.is_empty() {
                                                    "通过官方 statusLine 协议在 agy 输入框下方实时渲染 2 行遥测信息".to_string()
                                                } else {
                                                    format!(
                                                        "通过官方 statusLine 协议实时渲染 · {}",
                                                        ws.cli_statusline.settings_path
                                                    )
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("btn-toggle-cli-statusline")
                                        .flex_shrink_0()
                                        .px(px(11.))
                                        .py(px(6.))
                                        .rounded_lg()
                                        .bg(if sl_enabled {
                                            gpui_kit::Background::from(palette.subtle_bg)
                                        } else {
                                            palette.brand_gradient()
                                        })
                                        .border_1()
                                        .border_color(if sl_enabled {
                                            palette.border
                                        } else {
                                            palette.primary_bg
                                        })
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.88))
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if sl_enabled {
                                            palette.text_secondary
                                        } else {
                                            palette.primary_fg
                                        })
                                        .on_click(move |_, _, cx| {
                                            let _ = this_toggle_statusline.update(cx, |w, _| {
                                                let active = w.cli_statusline.enabled
                                                    && w.cli_statusline.points_to_current_cli;
                                                if active {
                                                    w.send_cmd(BackendCmd::UninstallCliStatusline);
                                                } else {
                                                    w.send_cmd(BackendCmd::InstallCliStatusline);
                                                }
                                            });
                                        })
                                        .child(if sl_enabled {
                                            "停用还原"
                                        } else if sl_stale {
                                            "同步路径"
                                        } else {
                                            "一键启用"
                                        }),
                                ),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .gap(px(5.))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.text_muted)
                                        .child("终端底部实时遥测项（纯 Rust 同步快速路径，零延迟且可随时 /statusline reset 还原）："),
                                )
                                .child(sl_feature_chips),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .px(px(14.))
                        .py(px(11.))
                        .rounded_2xl()
                        .bg(palette.card_bg)
                        .border_1()
                        .border_color(palette.border)
                        .shadow(palette.card_shadow(false))
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(9.))
                                .child(lucide_icon(CatalogIcon::Cpu, 15., palette.accent_indigo))
                                .child(
                                    v_flex()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child("多账号并发 MCP Server 已升级为独立页面"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .child("支持暴露账号白名单、额度保护止损线、三端一键接入与 AI 自动配置提示词"),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .id("settings-go-mcp-tab")
                                .flex_shrink_0()
                                .px(px(12.))
                                .py(px(6.))
                                .rounded_xl()
                                .bg(palette.indigo_tint)
                                .border_1()
                                .border_color(palette.accent_indigo.opacity(0.38))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.88))
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.accent_indigo)
                                .on_click(move |_, window, cx| {
                                    let _ = this_go_mcp.update(cx, |w, cx| {
                                        w.switch_tab(
                                            crate::ui::workspace::NavTab::Mcp,
                                            window,
                                            cx,
                                        );
                                    });
                                })
                                .child("前往 MCP 页面 →"),
                        ),
                )
                .child(
                    card_shell()
                        .child(section_header(CatalogIcon::ShieldCheck, "CLI 路径与原机基线"))
                        .child(
                            h_flex()
                                .w_full()
                                .gap(px(12.))
                                .child(div().flex_1().child(field(
                                    if cfg!(target_os = "macos") {
                                        "agy CLI 路径"
                                    } else {
                                        "agy.exe 路径"
                                    },
                                    Input::new(&ws.settings_form.agy_executable),
                                )))
                                .child(div().flex_1().child(field(
                                    "默认工作目录",
                                    Input::new(&ws.settings_form.default_workspace_dir),
                                ))),
                        )
                        .child(
                            setting_row_base("toggle-agy-file-sync")
                                .on_click(move |_, _, cx| {
                                    let _ = this_sync_file.update(cx, |w, cx| {
                                        w.settings.sync_agy_file_fallback =
                                            !w.settings.sync_agy_file_fallback;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(
                                    v_flex()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child("同步写入 CLI 凭据文件"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .child("额外同步至本地回退文件"),
                                        ),
                                )
                                .child(toggle_switch(ws.settings.sync_agy_file_fallback, palette)),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .pt(px(10.))
                                .border_t_1()
                                .border_color(palette.divider)
                                .items_center()
                                .justify_between()
                                .child(
                                    v_flex()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child("原机基线回滚"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .child("恢复首次接管前的原始凭据与指纹"),
                                        ),
                                )
                                .child({
                                    let restore_armed = ws.is_confirm_armed("restore-baseline");
                                    h_flex()
                                        .id("btn-restore-baseline")
                                        .items_center()
                                        .gap(px(5.))
                                        .px(px(12.))
                                        .py(px(6.5))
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
                                        .text_size(px(11.5))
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
                                        })
                                }),
                        ),
                )
                .into_any_element()
        }
    };

    v_flex()
        .size_full()
        .min_h_0()
        .gap(px(14.))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.text_primary)
                        .child("设置"),
                )
                .child(
                    h_flex()
                        .id("btn-save-settings")
                        .test_support()
                        .items_center()
                        .gap(px(6.))
                        .px(px(15.))
                        .py(px(7.5))
                        .rounded_lg()
                        .bg(palette.brand_gradient())
                        .shadow(palette.button_shadow())
                        .cursor_pointer()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.primary_fg)
                        .on_click(move |_, _, cx| {
                            let _ = this_save.update(cx, |w, cx| w.submit_settings(cx));
                        })
                        .child(lucide_icon(CatalogIcon::Check, 13., palette.primary_fg))
                        .child("保存设置"),
                ),
        )
        .child(
            h_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(px(16.))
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
                        .pr(px(4.))
                        .pb(px(16.))
                        .child(detail_panel),
                ),
        )
}
