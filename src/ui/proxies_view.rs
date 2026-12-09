use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::models::{AccountRecord, BridgeMode, ProxyNode};
use crate::daemon::BackendCmd;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{format_bytes, status_dot, tier_badge};
use crate::ui::workspace::{AccountViewMode, ProxyFilter, ToastKind, Workspace};

/// 代理桥接控制台：双列紧凑卡片网格 + 紧凑表格视图 + 多号拥挤风控预警 + 卡片内一键展开改绑。
pub fn render(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let this_add = this.clone();
    let this_batch = this.clone();
    let this_sync = this.clone();
    let this_refresh_tel = this.clone();
    let this_grid = this.clone();
    let this_table = this.clone();

    let managed_online = ws
        .bridges
        .iter()
        .filter(|b| b.bridge_mode == BridgeMode::Managed && b.listening)
        .count();
    let ext_online = ws
        .bridges
        .iter()
        .filter(|b| b.bridge_mode == BridgeMode::External && b.listening)
        .count();
    let active_conns: usize = ws.bridges.iter().map(|b| b.active_conns).sum();
    let total_conns: u64 = ws.bridges.iter().map(|b| b.total_conns).sum();
    let total_bytes: u64 = ws.bridges.iter().map(|b| b.bytes_tx + b.bytes_rx).sum();

    let count_all = ws.proxies.len();
    let count_healthy = ws
        .proxies
        .iter()
        .filter(|p| p.enabled && p.hk_redirected != Some(true))
        .count();
    let count_bound = ws
        .proxies
        .iter()
        .filter(|p| ws.proxy_bind_count(&p.id) > 0)
        .count();
    let count_crowded = ws
        .proxies
        .iter()
        .filter(|p| ws.proxy_bind_count(&p.id) >= 3)
        .count();
    let count_free = ws
        .proxies
        .iter()
        .filter(|p| p.enabled && p.hk_redirected != Some(true) && ws.proxy_bind_count(&p.id) == 0)
        .count();
    let count_risky = ws
        .proxies
        .iter()
        .filter(|p| !p.enabled || p.hk_redirected == Some(true))
        .count();

    let filtered_proxies: Vec<&ProxyNode> = ws
        .proxies
        .iter()
        .filter(|p| {
            let bind_cnt = ws.proxy_bind_count(&p.id);
            let match_filter = match ws.proxy_filter {
                ProxyFilter::All => true,
                ProxyFilter::Healthy => p.enabled && p.hk_redirected != Some(true),
                ProxyFilter::Bound => bind_cnt > 0,
                ProxyFilter::Crowded => bind_cnt >= 3,
                ProxyFilter::Free => p.enabled && p.hk_redirected != Some(true) && bind_cnt == 0,
                ProxyFilter::Risky => !p.enabled || p.hk_redirected == Some(true),
            };
            if !match_filter {
                return false;
            }
            if ws.search_query.is_empty() {
                return true;
            }
            let q = &ws.search_query;
            p.name.to_ascii_lowercase().contains(q)
                || p.nature.to_ascii_lowercase().contains(q)
                || p.effective_port().to_string().contains(q)
                || p.masked_upstream().to_ascii_lowercase().contains(q)
                || p.last_egress_ip
                    .as_deref()
                    .map(|ip| ip.to_ascii_lowercase().contains(q))
                    .unwrap_or(false)
                || p.country_code
                    .as_deref()
                    .map(|cc| cc.to_ascii_lowercase().contains(q))
                    .unwrap_or(false)
                || p.isp
                    .as_deref()
                    .map(|isp| isp.to_ascii_lowercase().contains(q))
                    .unwrap_or(false)
                || ws
                    .occupants_for_proxy(&p.id)
                    .iter()
                    .any(|a| a.email.to_ascii_lowercase().contains(q))
        })
        .collect();

    // 1. 页面主标题行（对齐账号页：左侧标题 + 计数 + 卡片/列表切换；右侧操作按钮）
    let header = h_flex()
        .w_full()
        .mb(px(10.))
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            h_flex()
                .items_center()
                .gap(px(10.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.text_primary)
                                .child("代理桥接"),
                        )
                        .child(
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(palette.subtle_bg)
                                .text_size(px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_muted)
                                .child(format!("{} / {}", filtered_proxies.len(), count_all)),
                        ),
                )
                .child(
                    h_flex()
                        .p(px(3.))
                        .rounded_lg()
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.border)
                        .gap(px(2.))
                        .child(
                            h_flex()
                                .id("btn-proxy-view-grid")
                                .items_center()
                                .gap(px(4.))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if ws.proxy_view_mode == AccountViewMode::Grid {
                                    palette.card_solid_bg
                                } else {
                                    Hsla::transparent_black()
                                })
                                .text_size(px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if ws.proxy_view_mode == AccountViewMode::Grid {
                                    palette.text_primary
                                } else {
                                    palette.text_muted
                                })
                                .on_click(move |_, _, cx| {
                                    let _ = this_grid.update(cx, |w, cx| {
                                        w.proxy_view_mode = AccountViewMode::Grid;
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::LayoutGrid,
                                    12.,
                                    if ws.proxy_view_mode == AccountViewMode::Grid {
                                        palette.accent_indigo
                                    } else {
                                        palette.text_muted
                                    },
                                ))
                                .child("卡片"),
                        )
                        .child(
                            h_flex()
                                .id("btn-proxy-view-table")
                                .items_center()
                                .gap(px(4.))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if ws.proxy_view_mode == AccountViewMode::Table {
                                    palette.card_solid_bg
                                } else {
                                    Hsla::transparent_black()
                                })
                                .text_size(px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if ws.proxy_view_mode == AccountViewMode::Table {
                                    palette.text_primary
                                } else {
                                    palette.text_muted
                                })
                                .on_click(move |_, _, cx| {
                                    let _ = this_table.update(cx, |w, cx| {
                                        w.proxy_view_mode = AccountViewMode::Table;
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::List,
                                    12.,
                                    if ws.proxy_view_mode == AccountViewMode::Table {
                                        palette.accent_indigo
                                    } else {
                                        palette.text_muted
                                    },
                                ))
                                .child("列表"),
                        ),
                ),
        )
        .child(
            h_flex()
                .gap(px(7.))
                .child(
                    h_flex()
                        .id("btn-proxy-sync")
                        .test_support()
                        .items_center()
                        .gap(px(5.))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded_lg()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.card_solid_bg)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(px(12.))
                        .text_color(palette.text_secondary)
                        .on_click(move |_, _, cx| {
                            let _ = this_sync.update(cx, |w, _| {
                                w.send_cmd(BackendCmd::SyncBridges);
                            });
                        })
                        .child(lucide_icon(CatalogIcon::RefreshCw, 12.5, palette.text_secondary))
                        .child("同步监听"),
                )
                .child(
                    h_flex()
                        .id("btn-proxy-batch")
                        .test_support()
                        .items_center()
                        .gap(px(5.))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded_lg()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.card_solid_bg)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(px(12.))
                        .text_color(palette.text_primary)
                        .on_click(move |_, window, cx| {
                            let _ = this_batch.update(cx, |w, cx| {
                                w.open_proxy_modal(None, true, window, cx);
                            });
                        })
                        .child(lucide_icon(CatalogIcon::FolderInput, 12.5, palette.text_secondary))
                        .child("批量导入"),
                )
                .child(
                    h_flex()
                        .id("btn-proxy-add")
                        .test_support()
                        .items_center()
                        .gap(px(5.))
                        .px(px(12.))
                        .py(px(6.))
                        .rounded_lg()
                        .bg(palette.brand_gradient())
                        .cursor_pointer()
                        .shadow(palette.button_shadow())
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.primary_fg)
                        .on_click(move |_, window, cx| {
                            let _ = this_add.update(cx, |w, cx| {
                                w.open_proxy_modal(None, false, window, cx);
                            });
                        })
                        .child(lucide_icon(CatalogIcon::Plus, 13., palette.primary_fg))
                        .child("新增节点"),
                ),
        );

    // 2. 顶部精简双栏状态条（前置跳板 + 本地桥接引擎）
    let hop_direct = ws.settings.default_local_hop.trim().is_empty();
    let hop_ok = hop_direct || ws.hop_status.online;
    let infra_banner = h_flex()
        .w_full()
        .mb(px(10.))
        .gap(px(10.))
        .items_stretch()
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .px(px(13.))
                .py(px(9.))
                .rounded_xl()
                .bg(palette.card_bg)
                .border_1()
                .border_color(if hop_ok {
                    palette.border
                } else {
                    palette.status_err.opacity(0.45)
                })
                .shadow(palette.card_shadow(false))
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(status_dot(
                            if hop_ok {
                                palette.status_ok
                            } else {
                                palette.status_err
                            },
                            true,
                            7.5,
                        ))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .child("前置跳板"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(if hop_ok {
                                    palette.text_secondary
                                } else {
                                    palette.status_err
                                })
                                .truncate()
                                .child(if hop_direct {
                                    "直连模式".to_string()
                                } else {
                                    format!(
                                        "{} · {}",
                                        ws.hop_status.addr,
                                        if ws.hop_status.online {
                                            format!("{}ms", ws.hop_status.latency_ms.unwrap_or(0))
                                        } else {
                                            "离线".into()
                                        }
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .id("btn-hop-recheck")
                        .px(px(8.))
                        .py(px(2.5))
                        .rounded_lg()
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(px(11.))
                        .text_color(palette.text_muted)
                        .on_click(move |_, _, cx| {
                            let _ = this_refresh_tel.update(cx, |w, _| {
                                w.send_cmd(BackendCmd::RefreshLiveTelemetry);
                            });
                        })
                        .child("检测"),
                ),
        )
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .px(px(13.))
                .py(px(9.))
                .rounded_xl()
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
                        .gap(px(7.))
                        .child(lucide_icon(CatalogIcon::Activity, 13.5, palette.text_secondary))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .child(format!(
                                    "托管 {managed_online} · 外部 {ext_online}"
                                )),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(palette.text_muted)
                        .child(format!(
                            "活跃 {active_conns} · 累计 {total_conns} 次 · {}",
                            format_bytes(total_bytes)
                        )),
                ),
        );

    // 3. 筛选胶囊条（新增「多号拥挤 ≥3」风控筛选）
    let filter_pill =
        |id: &'static str, label: &'static str, cnt: usize, f: ProxyFilter, warn_highlight: bool| {
            let active = ws.proxy_filter == f;
            let this_f = this.clone();
            h_flex()
                .id(id)
                .items_center()
                .gap(px(5.))
                .px(px(10.5))
                .py(px(4.5))
                .rounded_full()
                .border_1()
                .border_color(if active {
                    if warn_highlight {
                        palette.status_warn
                    } else {
                        palette.primary_bg
                    }
                } else if warn_highlight && cnt > 0 {
                    palette.status_warn.opacity(0.45)
                } else {
                    palette.border
                })
                .bg(if active {
                    if warn_highlight {
                        palette.warn_tint
                    } else {
                        palette.indigo_tint
                    }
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
                    if warn_highlight {
                        palette.status_warn
                    } else {
                        palette.accent_indigo
                    }
                } else if warn_highlight && cnt > 0 {
                    palette.status_warn
                } else {
                    palette.text_secondary
                })
                .on_click(move |_, _, cx| {
                    let _ = this_f.update(cx, |w, cx| {
                        w.proxy_filter = f;
                        cx.notify();
                    });
                })
                .child(label)
                .child(
                    div()
                        .px(px(5.5))
                        .py(px(0.5))
                        .rounded_full()
                        .bg(if warn_highlight && cnt > 0 {
                            palette.warn_tint
                        } else {
                            palette.subtle_bg
                        })
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if warn_highlight && cnt > 0 {
                            palette.status_warn
                        } else {
                            palette.text_muted
                        })
                        .child(cnt.to_string()),
                )
        };

    let filter_bar = h_flex()
        .w_full()
        .mb(px(10.))
        .items_center()
        .justify_between()
        .gap(px(10.))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .flex_wrap()
                .child(filter_pill("px-flt-all", "全部线路", count_all, ProxyFilter::All, false))
                .child(filter_pill(
                    "px-flt-healthy",
                    "可用健康",
                    count_healthy,
                    ProxyFilter::Healthy,
                    false,
                ))
                .child(filter_pill(
                    "px-flt-bound",
                    "已绑定",
                    count_bound,
                    ProxyFilter::Bound,
                    false,
                ))
                .child(filter_pill(
                    "px-flt-crowded",
                    "多号拥挤 (≥3)",
                    count_crowded,
                    ProxyFilter::Crowded,
                    true,
                ))
                .child(filter_pill(
                    "px-flt-free",
                    "空闲可绑",
                    count_free,
                    ProxyFilter::Free,
                    false,
                ))
                .child(filter_pill(
                    "px-flt-risky",
                    "已拦截 / 停用",
                    count_risky,
                    ProxyFilter::Risky,
                    false,
                )),
        )
        .child(ws.render_search_box(this, palette));

    // 4. 内容区：空状态 / 双列卡片网格 / 紧凑表格列表
    let content: AnyElement = if filtered_proxies.is_empty() {
        let this_empty_sync = this.clone();
        v_flex()
            .id("proxies-empty-state")
            .test_support()
            .w_full()
            .p(px(40.))
            .gap(px(10.))
            .rounded_2xl()
            .border_1()
            .border_dashed()
            .border_color(palette.border)
            .bg(palette.card_bg)
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(px(46.))
                    .rounded_2xl()
                    .bg(palette.indigo_tint)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(lucide_icon(CatalogIcon::Waypoints, 22., palette.accent_indigo)),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.text_primary)
                    .child("暂无匹配的代理节点"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(palette.text_muted)
                    .child("点击「新增节点」或「批量导入」添加代理"),
            )
            .when(ws.browser_registry.exists && ws.proxies.is_empty(), |el| {
                let total_nodes = ws.browser_registry.total_nodes;
                el.child(
                    h_flex()
                        .id("empty-sync-registry")
                        .mt(px(4.))
                        .items_center()
                        .gap(px(6.))
                        .px(px(14.))
                        .py(px(8.))
                        .rounded_xl()
                        .bg(palette.primary_bg)
                        .cursor_pointer()
                        .shadow(palette.button_shadow())
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.primary_fg)
                        .on_click(move |_, _, cx| {
                            let _ = this_empty_sync.update(cx, |w, _| {
                                w.send_cmd(BackendCmd::SyncBrowserRegistry {
                                    mode: BridgeMode::Managed,
                                });
                            });
                        })
                        .child(lucide_icon(CatalogIcon::RefreshCw, 13., palette.primary_fg))
                        .child(format!("同步本地台账 ({total_nodes} 条)")),
                )
            })
            .into_any_element()
    } else if ws.proxy_view_mode == AccountViewMode::Table {
        render_table_view(ws, &filtered_proxies, this, palette).into_any_element()
    } else {
        let mut grid = v_flex().w_full().gap(px(10.)).pb(px(12.));
        for pair in filtered_proxies.chunks(2) {
            let mut row = h_flex().w_full().gap(px(10.)).items_stretch();
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(render_bridge_card(ws, pair[0], this, palette)),
            );
            if pair.len() == 2 {
                row = row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(render_bridge_card(ws, pair[1], this, palette)),
                );
            } else {
                row = row.child(div().flex_1().min_w_0());
            }
            grid = grid.child(row);
        }
        grid.into_any_element()
    };

    v_flex()
        .size_full()
        .min_h_0()
        .child(header)
        .child(infra_banner)
        .child(filter_bar)
        .child(
            div()
                .id("proxies-scroll")
                .test_support()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pr(px(4.))
                .child(content),
        )
}

/// 渲染绑定数风控分级徽章（空闲灰 / 1-2 蓝 / 3-4 琥珀预警 / ≥5 红橙警示），点击展开已绑账号清单。
fn render_bind_count_badge(
    proxy_id: &str,
    bind_cnt: usize,
    expanded: bool,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> AnyElement {
    let (bg, border, fg, label) = if bind_cnt == 0 {
        (
            palette.subtle_bg,
            palette.border,
            palette.text_faint,
            "空闲".to_string(),
        )
    } else if bind_cnt <= 2 {
        (
            palette.indigo_tint,
            palette.accent_indigo.opacity(0.32),
            palette.accent_indigo,
            format!("已绑 {bind_cnt} 号 {}", if expanded { "▴" } else { "▾" }),
        )
    } else if bind_cnt <= 4 {
        (
            palette.warn_tint,
            palette.status_warn.opacity(0.45),
            palette.status_warn,
            format!("已绑 {bind_cnt} 号 {}", if expanded { "▴" } else { "▾" }),
        )
    } else {
        (
            palette.err_tint,
            palette.status_err.opacity(0.5),
            palette.status_err,
            format!("拥挤 · {bind_cnt} 号 {}", if expanded { "▴" } else { "▾" }),
        )
    };

    let pid = proxy_id.to_string();
    let this_toggle = this.clone();
    let mut pill = h_flex()
        .id(SharedString::from(format!("px-bind-toggle-{proxy_id}")))
        .flex_shrink_0()
        .items_center()
        .gap(px(4.))
        .px(px(8.))
        .py(px(2.5))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(px(10.5))
        .font_weight(if bind_cnt >= 3 {
            FontWeight::BOLD
        } else {
            FontWeight::SEMIBOLD
        })
        .text_color(fg)
        .child(lucide_icon(
            if bind_cnt >= 5 {
                CatalogIcon::ShieldAlert
            } else {
                CatalogIcon::Users
            },
            10.5,
            fg,
        ))
        .child(label);

    if bind_cnt > 0 {
        pill = pill
            .cursor_pointer()
            .hover(|s| s.opacity(0.85))
            .on_click(move |_, _, cx| {
                let id_c = pid.clone();
                let _ = this_toggle.update(cx, |w, cx| {
                    if !w.expanded_proxy_bindings.remove(&id_c) {
                        w.expanded_proxy_bindings.insert(id_c);
                    }
                    cx.notify();
                });
            });
    }
    pill.into_any_element()
}

/// 展开后的已绑账号明细面板：列出全部绑定到此节点的账号，点任意账号直达管理弹窗改绑出口。
fn render_expanded_occupants(
    ws: &Workspace,
    proxy_id: &str,
    occupants: &[&AccountRecord],
    this: &Entity<Workspace>,
    palette: &Palette,
) -> AnyElement {
    let mut panel = v_flex()
        .w_full()
        .p(px(8.))
        .gap(px(5.))
        .rounded_xl()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_secondary)
                        .child(format!("已绑定此出口的 {} 个账号（点击账号可改绑）", occupants.len())),
                ),
        );

    for acc in occupants {
        let aid = acc.id.clone();
        let this_open = this.clone();
        let issue = acc.quota.as_ref().and_then(|q| q.short_issue_badge());
        panel = panel.child(
            h_flex()
                .id(SharedString::from(format!("px-occ-{proxy_id}-{}", acc.id)))
                .w_full()
                .px(px(8.))
                .py(px(5.))
                .rounded_lg()
                .bg(palette.card_solid_bg)
                .border_1()
                .border_color(palette.border)
                .items_center()
                .justify_between()
                .gap(px(6.))
                .cursor_pointer()
                .hover(|s| s.border_color(palette.accent_indigo))
                .on_click(move |_, window, cx| {
                    let id_c = aid.clone();
                    let _ = this_open.update(cx, |w, cx| {
                        w.open_account_manage_modal(id_c, window, cx);
                    });
                })
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .flex_1()
                        .child(tier_badge(acc.tier_label(), palette))
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if acc.disabled {
                                    palette.text_faint
                                } else {
                                    palette.text_primary
                                })
                                .truncate()
                                .child(ws.display_email(&acc.email)),
                        )
                        .when(acc.disabled, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded_full()
                                    .bg(palette.subtle_bg)
                                    .text_size(px(9.5))
                                    .text_color(palette.text_faint)
                                    .child("已停用"),
                            )
                        })
                        .when_some(issue, |el, badge| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded_full()
                                    .bg(palette.err_tint)
                                    .text_size(px(9.5))
                                    .text_color(palette.status_err)
                                    .child(badge),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.accent_indigo)
                        .child("改绑 →"),
                ),
        );
    }

    panel.into_any_element()
}

/// 双列模式单张代理卡片：3 层干净布局（身份+风控绑定徽章 -> 出口/上游信息盒 -> 极简流量与精简操作栏）。
fn render_bridge_card(
    ws: &Workspace,
    p: &ProxyNode,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let snap = ws.bridge_snapshot(&p.id);
    let listening = snap.map(|s| s.listening).unwrap_or(false);
    let probing = ws.probing_proxies.contains(&p.id);
    let occupants = ws.occupants_for_proxy(&p.id);
    let bind_cnt = occupants.len();
    let expanded = ws.expanded_proxy_bindings.contains(&p.id) && bind_cnt > 0;

    let hk_bad = p.hk_redirected == Some(true);
    let is_hk_cc = p
        .country_code
        .as_deref()
        .is_some_and(|c| c.eq_ignore_ascii_case("HK") || c.eq_ignore_ascii_case("CN"));
    let eff_port = p.effective_port();

    let dot_color = if !p.enabled || hk_bad {
        palette.status_err
    } else if is_hk_cc || !listening {
        palette.status_warn
    } else {
        palette.status_ok
    };

    let pid_probe = p.id.clone();
    let pid_toggle = p.id.clone();
    let pid_del = p.id.clone();
    let p_edit = p.clone();
    let p_toggle = p.clone();
    let socks_url = p.local_socks5h_url();
    let del_armed = ws.is_delete_proxy_armed(&p.id);

    let this_probe = this.clone();
    let this_edit = this.clone();
    let this_toggle = this.clone();
    let this_del = this.clone();
    let this_copy_socks = this.clone();

    let ip_disp = p.last_egress_ip.as_deref().unwrap_or("待实测公网出口");
    let latency_opt = p.last_latency_ms;
    let upstream_masked = p.masked_upstream();

    // 仅在跳板与全局默认不同时显示差异标签，避免每张卡片重复刷屏同一个默认跳板
    let default_hop = ws.settings.default_local_hop.trim();
    let node_hop = p.local_hop.as_deref().unwrap_or("").trim();
    let hop_diff_tag = if node_hop.is_empty() && !default_hop.is_empty() {
        Some("直连".to_string())
    } else if !node_hop.is_empty() && !node_hop.eq_ignore_ascii_case(default_hop) {
        Some(format!("跳板 {node_hop}"))
    } else {
        None
    };

    let sub_meta = {
        let mut parts = Vec::new();
        if !p.nature.trim().is_empty() {
            parts.push(p.nature.trim().to_string());
        }
        parts.push(upstream_masked);
        if let Some(tag) = hop_diff_tag {
            parts.push(tag);
        }
        if p.prefer_ipv6_local_dns {
            parts.push(p.dns_mode_label().to_string());
        }
        parts.join(" · ")
    };

    let active_c = snap.map(|s| s.active_conns).unwrap_or(0);
    let total_c = snap.map(|s| s.total_conns).unwrap_or(0);
    let total_b = snap.map(|s| s.bytes_tx + s.bytes_rx).unwrap_or(0);
    let stats_text = if !p.enabled {
        "已停用".to_string()
    } else if p.bridge_mode == BridgeMode::External {
        if listening {
            format!("外部复用 :{eff_port} 在线")
        } else {
            format!("外部端口 :{eff_port} 未监听")
        }
    } else if listening {
        format!(
            "活跃 {active_c} · 累计 {total_c} 次 · {}",
            format_bytes(total_b)
        )
    } else {
        "端口未监听".to_string()
    };

    v_flex()
        .id(SharedString::from(format!("proxy-card-{}", p.id)))
        .w_full()
        .h_full()
        .p(px(13.))
        .gap(px(9.))
        .rounded_2xl()
        .bg(palette.card_bg)
        .border_1()
        .border_color(if hk_bad {
            palette.status_err.opacity(0.6)
        } else if bind_cnt >= 5 {
            palette.status_err.opacity(0.45)
        } else if bind_cnt >= 3 {
            palette.status_warn.opacity(0.45)
        } else {
            palette.border
        })
        .shadow(palette.card_shadow(bind_cnt > 0))
        // 1. 顶部：状态灯 + 名称 + 端口 + 地区/送中徽章 + 右侧风控分级绑定胶囊
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .flex_1()
                        .child(status_dot(
                            dot_color,
                            listening && p.enabled && !hk_bad && !is_hk_cc,
                            8.,
                        ))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if p.enabled {
                                    palette.text_primary
                                } else {
                                    palette.text_muted
                                })
                                .truncate()
                                .child(p.name.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px(px(6.))
                                .py(px(1.5))
                                .rounded_md()
                                .bg(if p.bridge_mode == BridgeMode::External {
                                    palette.cyan_tint
                                } else {
                                    palette.subtle_bg
                                })
                                .border_1()
                                .border_color(palette.border)
                                .text_size(px(10.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if p.bridge_mode == BridgeMode::External {
                                    palette.accent_cyan
                                } else {
                                    palette.text_secondary
                                })
                                .child(format!(":{eff_port}")),
                        )
                        .when(hk_bad, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(6.))
                                    .py(px(1.5))
                                    .rounded_full()
                                    .bg(palette.err_tint)
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(palette.status_err)
                                    .child("送中拦截"),
                            )
                        })
                        .when(!hk_bad && p.country_code.is_some(), |el| {
                            let cc = p.country_code.as_deref().unwrap_or("");
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(6.))
                                    .py(px(1.5))
                                    .rounded_md()
                                    .bg(if is_hk_cc {
                                        palette.warn_tint
                                    } else {
                                        palette.ok_tint
                                    })
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if is_hk_cc {
                                        palette.status_warn
                                    } else {
                                        palette.status_ok
                                    })
                                    .child(cc.to_string()),
                            )
                        }),
                )
                .child(render_bind_count_badge(&p.id, bind_cnt, expanded, this, palette)),
        )
        // 2. 中部：出口公网 IP + ISP + 延迟 & 上游/性质紧凑双行盒
        .child(
            v_flex()
                .w_full()
                .px(px(10.))
                .py(px(8.))
                .gap(px(4.))
                .rounded_xl()
                .bg(if hk_bad {
                    palette.err_tint
                } else {
                    palette.muted_surface_bg
                })
                .border_1()
                .border_color(if hk_bad {
                    palette.status_err.opacity(0.35)
                } else {
                    palette.border
                })
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(6.))
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if hk_bad {
                                            palette.status_err
                                        } else if p.last_egress_ip.is_some() {
                                            palette.text_primary
                                        } else {
                                            palette.text_faint
                                        })
                                        .truncate()
                                        .child(ip_disp.to_string()),
                                )
                                .when_some(
                                    p.isp.as_deref().filter(|s| !s.trim().is_empty()),
                                    |el, isp| {
                                        el.child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(palette.text_muted)
                                                .truncate()
                                                .child(isp.to_string()),
                                        )
                                    },
                                ),
                        )
                        .when_some(latency_opt, |el, ms| {
                            let lat_color = if ms >= 2500 {
                                palette.status_warn
                            } else {
                                palette.status_ok
                            };
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(6.))
                                    .py(px(1.))
                                    .rounded_md()
                                    .bg(palette.card_solid_bg)
                                    .border_1()
                                    .border_color(palette.border)
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(lat_color)
                                    .child(format!("{ms}ms")),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(palette.text_muted)
                        .truncate()
                        .child(sub_meta),
                ),
        )
        // 按需展开的全部已绑账号清单（点击绑定胶囊触发）
        .when(expanded, |el| {
            el.child(render_expanded_occupants(ws, &p.id, &occupants, this, palette))
        })
        // 备注/异常提示
        .when(!p.notes.is_empty(), |el| {
            el.child(
                h_flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded_lg()
                    .bg(if hk_bad || !p.enabled {
                        palette.err_tint
                    } else {
                        palette.subtle_bg
                    })
                    .child(lucide_icon(
                        CatalogIcon::CircleAlert,
                        11.,
                        if hk_bad || !p.enabled {
                            palette.status_err
                        } else {
                            palette.text_muted
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(if hk_bad || !p.enabled {
                                palette.status_err
                            } else {
                                palette.text_muted
                            })
                            .truncate()
                            .child(p.notes.clone()),
                    ),
            )
        })
        // 3. 底部：极简流量统计 + 紧凑操作栏
        .child(
            h_flex()
                .mt_auto()
                .pt(px(4.))
                .border_t_1()
                .border_color(palette.divider)
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .text_size(px(10.5))
                        .text_color(if !listening && p.enabled {
                            palette.status_warn
                        } else {
                            palette.text_faint
                        })
                        .truncate()
                        .child(stats_text),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("proxy-probe-{}", p.id)))
                                .items_center()
                                .gap(px(3.5))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded_lg()
                                .bg(palette.indigo_tint)
                                .border_1()
                                .border_color(palette.accent_indigo.opacity(0.24))
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.blue_tint))
                                .text_size(px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.accent_indigo)
                                .on_click(move |_, _, cx| {
                                    if probing {
                                        return;
                                    }
                                    let id_c = pid_probe.clone();
                                    let _ = this_probe.update(cx, |w, cx| {
                                        w.trigger_probe_proxy(id_c, cx);
                                    });
                                })
                                .child(lucide_icon(CatalogIcon::Zap, 11., palette.accent_indigo))
                                .child(if probing { "实测中" } else { "实测" }),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("copy-socks-{}", p.id)))
                                .items_center()
                                .justify_center()
                                .size(px(24.))
                                .rounded_lg()
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.card_solid_bg)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        socks_url.clone(),
                                    ));
                                    let _ = this_copy_socks.update(cx, |w, cx| {
                                        w.set_toast(ToastKind::Ok, format!("已复制 {socks_url}"));
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(CatalogIcon::Copy, 11.5, palette.text_secondary)),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("proxy-edit-{}", p.id)))
                                .items_center()
                                .justify_center()
                                .size(px(24.))
                                .rounded_lg()
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.card_solid_bg)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .on_click(move |_, window, cx| {
                                    let node_c = p_edit.clone();
                                    let _ = this_edit.update(cx, |w, cx| {
                                        w.open_proxy_modal(Some(&node_c), false, window, cx);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Pencil,
                                    11.5,
                                    palette.text_secondary,
                                )),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("proxy-toggle-{}", pid_toggle)))
                                .items_center()
                                .gap(px(3.))
                                .px(px(7.))
                                .py(px(4.))
                                .rounded_lg()
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.card_solid_bg)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .text_size(px(10.5))
                                .text_color(if p.enabled {
                                    palette.text_secondary
                                } else {
                                    palette.status_ok
                                })
                                .on_click(move |_, _, cx| {
                                    let mut n = p_toggle.clone();
                                    n.enabled = !n.enabled;
                                    let _ = this_toggle.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::UpsertProxy(n));
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Power,
                                    11.,
                                    if p.enabled {
                                        palette.text_secondary
                                    } else {
                                        palette.status_ok
                                    },
                                ))
                                .child(if p.enabled { "停用" } else { "启用" }),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("proxy-del-{}", pid_del)))
                                .items_center()
                                .justify_center()
                                .gap(px(3.))
                                .px(px(if del_armed { 7. } else { 6. }))
                                .py(px(4.))
                                .rounded_lg()
                                .border_1()
                                .border_color(if del_armed {
                                    palette.status_err
                                } else {
                                    palette.border
                                })
                                .bg(if del_armed {
                                    palette.status_err
                                } else {
                                    palette.card_solid_bg
                                })
                                .cursor_pointer()
                                .hover(|s| {
                                    s.bg(if del_armed {
                                        palette.status_err
                                    } else {
                                        palette.err_tint
                                    })
                                })
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Hsla::from(rgb(0xffffff)))
                                .on_click(move |_, _, cx| {
                                    let id_c = pid_del.clone();
                                    let _ = this_del.update(cx, |w, cx| {
                                        w.request_delete_proxy_with_confirm(id_c, cx);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::X,
                                    11.5,
                                    if del_armed {
                                        Hsla::from(rgb(0xffffff))
                                    } else {
                                        palette.status_err
                                    },
                                ))
                                .when(del_armed, |el| el.child("删?")),
                        ),
                ),
        )
}

/// 紧凑表格视图（适合 20+ 节点快速总览、排查多号拥挤与一键展开改绑）。
fn render_table_view(
    ws: &Workspace,
    proxies: &[&ProxyNode],
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let mut table = v_flex()
        .w_full()
        .rounded_2xl()
        .bg(palette.card_bg)
        .border_1()
        .border_color(palette.border)
        .overflow_hidden()
        .child(
            h_flex()
                .w_full()
                .px(px(14.))
                .py(px(8.))
                .bg(palette.subtle_bg)
                .border_b_1()
                .border_color(palette.divider)
                .gap(px(10.))
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.text_muted)
                .child(div().w(px(210.)).child("节点 / 本地端口"))
                .child(div().flex_1().min_w_0().child("公网出口 / 地区 / ISP"))
                .child(div().w(px(120.)).child("绑定负载"))
                .child(div().w(px(200.)).flex().justify_end().child("操作")),
        );

    for (idx, p) in proxies.iter().enumerate() {
        let snap = ws.bridge_snapshot(&p.id);
        let listening = snap.map(|s| s.listening).unwrap_or(false);
        let probing = ws.probing_proxies.contains(&p.id);
        let occupants = ws.occupants_for_proxy(&p.id);
        let bind_cnt = occupants.len();
        let expanded = ws.expanded_proxy_bindings.contains(&p.id) && bind_cnt > 0;
        let hk_bad = p.hk_redirected == Some(true);
        let is_hk_cc = p
            .country_code
            .as_deref()
            .is_some_and(|c| c.eq_ignore_ascii_case("HK") || c.eq_ignore_ascii_case("CN"));
        let eff_port = p.effective_port();
        let dot_color = if !p.enabled || hk_bad {
            palette.status_err
        } else if is_hk_cc || !listening {
            palette.status_warn
        } else {
            palette.status_ok
        };

        let pid_probe = p.id.clone();
        let pid_toggle = p.id.clone();
        let pid_del = p.id.clone();
        let p_edit = (*p).clone();
        let p_toggle = (*p).clone();
        let del_armed = ws.is_delete_proxy_armed(&p.id);
        let this_probe = this.clone();
        let this_edit = this.clone();
        let this_toggle = this.clone();
        let this_del = this.clone();

        let egress_line = {
            let mut parts = Vec::new();
            parts.push(p.last_egress_ip.as_deref().unwrap_or("待实测").to_string());
            if let Some(ref cc) = p.country_code {
                parts.push(format!("[{cc}]"));
            }
            if let Some(ref isp) = p.isp {
                if !isp.trim().is_empty() {
                    parts.push(isp.clone());
                }
            }
            if let Some(ms) = p.last_latency_ms {
                parts.push(format!("{ms}ms"));
            }
            parts.join(" · ")
        };

        table = table.child(
            v_flex()
                .w_full()
                .when(idx > 0, |el| el.border_t_1().border_color(palette.divider))
                .child(
                    h_flex()
                        .w_full()
                        .px(px(14.))
                        .py(px(9.))
                        .gap(px(10.))
                        .items_center()
                        .hover(|s| s.bg(palette.subtle_bg.opacity(0.6)))
                        .child(
                            h_flex()
                                .w(px(210.))
                                .items_center()
                                .gap(px(7.))
                                .min_w_0()
                                .child(status_dot(
                                    dot_color,
                                    listening && p.enabled && !hk_bad && !is_hk_cc,
                                    7.5,
                                ))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if p.enabled {
                                            palette.text_primary
                                        } else {
                                            palette.text_muted
                                        })
                                        .truncate()
                                        .child(p.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .px(px(5.5))
                                        .py(px(1.))
                                        .rounded_md()
                                        .bg(palette.subtle_bg)
                                        .text_size(px(10.))
                                        .text_color(palette.text_muted)
                                        .child(format!(":{eff_port}")),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(11.5))
                                .text_color(if hk_bad {
                                    palette.status_err
                                } else {
                                    palette.text_secondary
                                })
                                .truncate()
                                .child(if hk_bad {
                                    format!("送中拦截 · {egress_line}")
                                } else {
                                    egress_line
                                }),
                        )
                        .child(
                            div().w(px(120.)).child(render_bind_count_badge(
                                &p.id,
                                bind_cnt,
                                expanded,
                                this,
                                palette,
                            )),
                        )
                        .child(
                            h_flex()
                                .w(px(200.))
                                .justify_end()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    h_flex()
                                        .id(SharedString::from(format!("tbl-px-probe-{}", p.id)))
                                        .items_center()
                                        .gap(px(3.))
                                        .px(px(7.))
                                        .py(px(3.5))
                                        .rounded_md()
                                        .bg(palette.indigo_tint)
                                        .cursor_pointer()
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.accent_indigo)
                                        .on_click(move |_, _, cx| {
                                            if probing {
                                                return;
                                            }
                                            let id_c = pid_probe.clone();
                                            let _ = this_probe.update(cx, |w, cx| {
                                                w.trigger_probe_proxy(id_c, cx);
                                            });
                                        })
                                        .child(if probing { "实测中" } else { "实测" }),
                                )
                                .child(
                                    h_flex()
                                        .id(SharedString::from(format!("tbl-px-edit-{}", p.id)))
                                        .items_center()
                                        .justify_center()
                                        .size(px(24.))
                                        .rounded_md()
                                        .border_1()
                                        .border_color(palette.border)
                                        .bg(palette.card_solid_bg)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.subtle_bg))
                                        .on_click(move |_, window, cx| {
                                            let node_c = p_edit.clone();
                                            let _ = this_edit.update(cx, |w, cx| {
                                                w.open_proxy_modal(Some(&node_c), false, window, cx);
                                            });
                                        })
                                        .child(lucide_icon(
                                            CatalogIcon::Pencil,
                                            11.5,
                                            palette.text_secondary,
                                        )),
                                )
                                .child(
                                    h_flex()
                                        .id(SharedString::from(format!("tbl-px-tog-{pid_toggle}")))
                                        .items_center()
                                        .px(px(6.5))
                                        .py(px(3.5))
                                        .rounded_md()
                                        .border_1()
                                        .border_color(palette.border)
                                        .bg(palette.card_solid_bg)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.subtle_bg))
                                        .text_size(px(10.5))
                                        .text_color(if p.enabled {
                                            palette.text_secondary
                                        } else {
                                            palette.status_ok
                                        })
                                        .on_click(move |_, _, cx| {
                                            let mut n = p_toggle.clone();
                                            n.enabled = !n.enabled;
                                            let _ = this_toggle.update(cx, |w, _| {
                                                w.send_cmd(BackendCmd::UpsertProxy(n));
                                            });
                                        })
                                        .child(if p.enabled { "停用" } else { "启用" }),
                                )
                                .child(
                                    h_flex()
                                        .id(SharedString::from(format!("tbl-px-del-{pid_del}")))
                                        .items_center()
                                        .justify_center()
                                        .px(px(6.))
                                        .py(px(3.5))
                                        .rounded_md()
                                        .border_1()
                                        .border_color(if del_armed {
                                            palette.status_err
                                        } else {
                                            palette.border
                                        })
                                        .bg(if del_armed {
                                            palette.status_err
                                        } else {
                                            palette.card_solid_bg
                                        })
                                        .cursor_pointer()
                                        .on_click(move |_, _, cx| {
                                            let id_c = pid_del.clone();
                                            let _ = this_del.update(cx, |w, cx| {
                                                w.request_delete_proxy_with_confirm(id_c, cx);
                                            });
                                        })
                                        .child(lucide_icon(
                                            CatalogIcon::X,
                                            11.5,
                                            if del_armed {
                                                Hsla::from(rgb(0xffffff))
                                            } else {
                                                palette.status_err
                                            },
                                        )),
                                ),
                        ),
                )
                .when(expanded, |el| {
                    el.child(
                        div()
                            .px(px(14.))
                            .pb(px(10.))
                            .child(render_expanded_occupants(ws, &p.id, &occupants, this, palette)),
                    )
                }),
        );
    }

    table
}
