use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::models::{BridgeMode, ProxyNode};
use crate::daemon::BackendCmd;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{format_bytes, status_dot};
use crate::ui::workspace::{ProxyFilter, ToastKind, Workspace};

/// 桥接控制台（Bridge Hub）：把“我们的那一套二级桥接”可视化与双模能力完整呈现出来。
pub fn render(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let this_add = this.clone();
    let this_batch = this.clone();
    let this_sync = this.clone();
    let this_refresh_tel = this.clone();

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
        .filter(|p| ws.occupant_for_proxy(&p.id).is_some())
        .count();
    let count_free = ws
        .proxies
        .iter()
        .filter(|p| p.enabled && p.hk_redirected != Some(true) && ws.occupant_for_proxy(&p.id).is_none())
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
            let match_filter = match ws.proxy_filter {
                ProxyFilter::All => true,
                ProxyFilter::Healthy => p.enabled && p.hk_redirected != Some(true),
                ProxyFilter::Bound => ws.occupant_for_proxy(&p.id).is_some(),
                ProxyFilter::Free => {
                    p.enabled && p.hk_redirected != Some(true) && ws.occupant_for_proxy(&p.id).is_none()
                }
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
        })
        .collect();

    // 1. 页面主标题行
    let header = h_flex()
        .w_full()
        .mb(px(12.))
        .items_center()
        .justify_between()
        .gap(px(12.))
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
                        .child(format!("{} 条", ws.proxies.len())),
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
        .mb(px(12.))
        .gap(px(10.))
        .items_stretch()
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .px(px(14.))
                .py(px(11.))
                .rounded_2xl()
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
                            8.,
                        ))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .child("前置跳板"),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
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
                        .py(px(3.))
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
                        .gap(px(7.))
                        .child(lucide_icon(CatalogIcon::Activity, 14., palette.text_secondary))
                        .child(
                            div()
                                .text_size(px(12.5))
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

    // 3. 筛选胶囊条
    let filter_pill = |id: &'static str, label: &'static str, cnt: usize, f: ProxyFilter| {
        let active = ws.proxy_filter == f;
        let this_f = this.clone();
        h_flex()
            .id(id)
            .items_center()
            .gap(px(5.))
            .px(px(11.))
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
                    .bg(palette.subtle_bg)
                    .text_size(px(10.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text_muted)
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
                .gap(px(7.))
                .flex_wrap()
                .child(filter_pill("px-flt-all", "全部线路", count_all, ProxyFilter::All))
                .child(filter_pill(
                    "px-flt-healthy",
                    "可用健康",
                    count_healthy,
                    ProxyFilter::Healthy,
                ))
                .child(filter_pill("px-flt-bound", "已绑定", count_bound, ProxyFilter::Bound))
                .child(filter_pill("px-flt-free", "空闲可绑", count_free, ProxyFilter::Free))
                .child(filter_pill(
                    "px-flt-risky",
                    "已拦截 / 停用",
                    count_risky,
                    ProxyFilter::Risky,
                )),
        )
        .child(ws.render_search_box(this, palette));

    let mut list = v_flex().w_full().gap(px(10.)).pb(px(12.));
    if filtered_proxies.is_empty() {
        let this_empty_sync = this.clone();
        list = list.child(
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
                        .child("暂无代理节点"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(palette.text_muted)
                        .child("点击「新增节点」或「批量导入」添加代理"),
                )
                .when(ws.browser_registry.exists, |el| {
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
                }),
        );
    } else {
        for p in filtered_proxies {
            list = list.child(render_bridge_card(ws, p, this, palette));
        }
    }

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
                .child(list),
        )
}

/// 单条桥接可视化卡片：顶部身份与绑定 -> 四跳可视化链路拓扑 -> 实时连接/流量/命中域名自证与操作栏。
fn render_bridge_card(
    ws: &Workspace,
    p: &ProxyNode,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let snap = ws.bridge_snapshot(&p.id);
    let listening = snap.map(|s| s.listening).unwrap_or(false);
    let probing = ws.probing_proxies.contains(&p.id);
    let occupants: Vec<String> = ws
        .occupants_for_proxy(&p.id)
        .into_iter()
        .map(|a| a.email.clone())
        .collect();
    let occupant_label = match occupants.len() {
        0 => None,
        1 => Some(format!("已绑: {}", occupants[0])),
        n => Some(format!("已绑 {n} 号: {} 等", occupants[0])),
    };
    let hk_bad = p.hk_redirected == Some(true);
    let eff_port = p.effective_port();

    let dot_color = if !p.enabled || hk_bad {
        palette.status_err
    } else if listening {
        palette.status_ok
    } else {
        palette.status_warn
    };

    let pid_probe = p.id.clone();
    let pid_toggle = p.id.clone();
    let pid_del = p.id.clone();
    let p_edit = p.clone();
    let p_toggle = p.clone();
    let http_url = p.local_http_url();
    let socks_url = p.local_socks5h_url();
    let del_armed = ws.is_delete_proxy_armed(&p.id);

    let this_probe = this.clone();
    let this_edit = this.clone();
    let this_toggle = this.clone();
    let this_del = this.clone();
    let this_copy_http = this.clone();
    let this_copy_socks = this.clone();

    let ip_disp = p.last_egress_ip.as_deref().unwrap_or("未探测公网出口");
    let latency_disp = p
        .last_latency_ms
        .map(|ms| format!("{ms}ms"))
        .unwrap_or_else(|| "-".into());
    let hop_disp = p
        .local_hop
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("直连");
    let upstream_masked = p.masked_upstream();

    let egress_meta = {
        let mut segs = Vec::new();
        if let Some(ref cc) = p.country_code {
            segs.push(cc.clone());
        }
        if let Some(ref isp) = p.isp {
            if !isp.is_empty() {
                segs.push(isp.clone());
            }
        }
        if p.last_latency_ms.is_some() {
            segs.push(latency_disp);
        }
        if segs.is_empty() {
            p.nature.clone()
        } else {
            segs.join(" · ")
        }
    };

    // 实时遥测信息
    let active_c = snap.map(|s| s.active_conns).unwrap_or(0);
    let total_c = snap.map(|s| s.total_conns).unwrap_or(0);
    let total_b = snap.map(|s| s.bytes_tx + s.bytes_rx).unwrap_or(0);
    let recent_hosts: Vec<(String, String, bool)> = snap
        .map(|s| {
            s.recent_hosts
                .iter()
                .take(3)
                .map(|h| (h.proto.clone(), h.target.clone(), h.ok))
                .collect()
        })
        .unwrap_or_default();

    // 紧凑单行链路胶囊（本地监听 -> 前置跳板 -> 上游入口 -> 公网出口）
    let hop_box = h_flex()
        .w_full()
        .px(px(10.))
        .py(px(7.))
        .gap(px(8.))
        .rounded_xl()
        .bg(palette.muted_surface_bg)
        .border_1()
        .border_color(palette.border)
        .items_center()
        .child(
            div()
                .flex_shrink_0()
                .px(px(7.))
                .py(px(2.))
                .rounded_md()
                .bg(palette.card_solid_bg)
                .border_1()
                .border_color(palette.border)
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.text_primary)
                .child(format!(":{eff_port}")),
        )
        .child(lucide_icon(CatalogIcon::ArrowRight, 11., palette.text_faint))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(11.))
                .text_color(if p.local_hop.is_none() || ws.hop_status.online {
                    palette.text_secondary
                } else {
                    palette.status_err
                })
                .child(hop_disp.to_string()),
        )
        .child(lucide_icon(CatalogIcon::ArrowRight, 11., palette.text_faint))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(11.))
                .text_color(palette.text_muted)
                .truncate()
                .child(if p.prefer_ipv6_local_dns {
                    format!("{upstream_masked} ({})", p.dns_mode_label())
                } else {
                    upstream_masked
                }),
        )
        .child(lucide_icon(CatalogIcon::ArrowRight, 11., palette.text_faint))
        .child(
            h_flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(5.))
                .px(px(8.))
                .py(px(2.))
                .rounded_md()
                .bg(if hk_bad {
                    palette.err_tint
                } else if p.last_egress_ip.is_some() {
                    palette.ok_tint
                } else {
                    palette.card_solid_bg
                })
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if hk_bad {
                            palette.status_err
                        } else if p.last_egress_ip.is_some() {
                            palette.status_ok
                        } else {
                            palette.text_faint
                        })
                        .child(ip_disp.to_string()),
                )
                .when(!egress_meta.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(palette.text_muted)
                            .child(egress_meta),
                    )
                }),
        );

    // 底部实时遥测条
    let mut telemetry_row = h_flex().items_center().gap(px(6.)).flex_wrap().min_w_0().flex_1();
    telemetry_row = telemetry_row.child(
        div()
            .text_size(px(11.))
            .text_color(palette.text_muted)
            .child(if p.bridge_mode == BridgeMode::External {
                if listening {
                    format!("外部端口 :{} 在线", eff_port)
                } else {
                    format!("外部端口 :{} 未监听", eff_port)
                }
            } else if listening {
                format!(
                    "活跃 {active_c} · 累计 {total_c} · {}",
                    format_bytes(total_b)
                )
            } else {
                "端口未监听".into()
            }),
    );
    for (proto, target, ok) in recent_hosts {
        telemetry_row = telemetry_row.child(
            h_flex()
                .items_center()
                .gap(px(4.))
                .px(px(6.))
                .py(px(1.5))
                .rounded_md()
                .bg(if ok { palette.ok_tint } else { palette.err_tint })
                .text_size(px(10.))
                .text_color(if ok {
                    palette.status_ok
                } else {
                    palette.status_err
                })
                .child(format!("{proto} {target}")),
        );
    }

    v_flex()
        .id(SharedString::from(format!("proxy-card-{}", p.id)))
        .w_full()
        .p(px(14.))
        .gap(px(10.))
        .rounded_2xl()
        .bg(palette.card_bg)
        .border_1()
        .border_color(if hk_bad {
            palette.status_err.opacity(0.6)
        } else if occupant_label.is_some() {
            palette.border_strong
        } else {
            palette.border
        })
        .shadow(palette.card_shadow(occupant_label.is_some()))
        // 第一行：状态灯 + 名称 + 性质 + 模式/送中/独占徽章 + 操作按钮
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(7.))
                        .flex_wrap()
                        .min_w_0()
                        .child(status_dot(dot_color, listening && p.enabled && !hk_bad, 8.5))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.text_primary)
                                .child(p.name.clone()),
                        )
                        .when(!p.nature.is_empty(), |el| {
                            el.child(
                                div()
                                    .px(px(7.))
                                    .py(px(2.))
                                    .rounded_full()
                                    .bg(palette.subtle_bg)
                                    .text_size(px(10.5))
                                    .text_color(palette.text_secondary)
                                    .child(p.nature.clone()),
                            )
                        })
                        .when_some(p.hk_redirected, |el, hk| {
                            el.child(
                                div()
                                    .px(px(7.))
                                    .py(px(2.))
                                    .rounded_full()
                                    .bg(if hk { palette.err_tint } else { palette.ok_tint })
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if hk {
                                        palette.status_err
                                    } else {
                                        palette.status_ok
                                    })
                                    .child(if hk { "已送中 (.hk)" } else { "正常" }),
                            )
                        })
                        .when_some(occupant_label, |el, label| {
                            el.child(
                                h_flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .px(px(8.))
                                    .py(px(2.))
                                    .rounded_full()
                                    .bg(palette.subtle_bg)
                                    .child(lucide_icon(CatalogIcon::Users, 10., palette.text_secondary))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.text_secondary)
                                            .child(label),
                                    ),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .gap(px(5.))
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("proxy-probe-{}", p.id)))
                                .items_center()
                                .gap(px(4.))
                                .px(px(9.))
                                .py(px(5.))
                                .rounded_lg()
                                .bg(palette.indigo_tint)
                                .border_1()
                                .border_color(palette.accent_indigo.opacity(0.24))
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.blue_tint))
                                .text_size(px(11.5))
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
                                .child(lucide_icon(CatalogIcon::Zap, 12., palette.accent_indigo))
                                .child(if probing { "实测中..." } else { "实测" }),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("proxy-edit-{}", p.id)))
                                .items_center()
                                .px(px(7.))
                                .py(px(5.))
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
                                .child(lucide_icon(CatalogIcon::Pencil, 12., palette.text_secondary)),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("proxy-toggle-{}", pid_toggle)))
                                .items_center()
                                .gap(px(3.))
                                .px(px(8.))
                                .py(px(5.))
                                .rounded_lg()
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.card_solid_bg)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .text_size(px(11.))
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
                                    11.5,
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
                                .gap(px(3.))
                                .px(px(if del_armed { 8. } else { 7. }))
                                .py(px(5.))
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
                                .text_size(px(11.))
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
                                    12.,
                                    if del_armed {
                                        Hsla::from(rgb(0xffffff))
                                    } else {
                                        palette.status_err
                                    },
                                ))
                                .when(del_armed, |el| el.child("确认删?")),
                        ),
                ),
        )
        // 第二行：四跳可视化链路拓扑盒
        .child(hop_box)
        // 第三行：实时连接/流量/最近命中域名 + 一键复制本机代理地址
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(telemetry_row)
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .gap(px(5.))
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("copy-http-{}", p.id)))
                                .items_center()
                                .gap(px(3.))
                                .px(px(7.))
                                .py(px(3.))
                                .rounded_md()
                                .bg(palette.subtle_bg)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.indigo_tint))
                                .text_size(px(10.5))
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(http_url.clone()));
                                    let _ = this_copy_http.update(cx, |w, cx| {
                                        w.set_toast(ToastKind::Ok, format!("已复制 {http_url}"));
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(CatalogIcon::Copy, 10., palette.text_muted))
                                .child("http://"),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("copy-socks-{}", p.id)))
                                .items_center()
                                .gap(px(3.))
                                .px(px(7.))
                                .py(px(3.))
                                .rounded_md()
                                .bg(palette.subtle_bg)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.indigo_tint))
                                .text_size(px(10.5))
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(socks_url.clone()));
                                    let _ = this_copy_socks.update(cx, |w, cx| {
                                        w.set_toast(ToastKind::Ok, format!("已复制 {socks_url}"));
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(CatalogIcon::Copy, 10., palette.text_muted))
                                .child("socks5h://"),
                        ),
                ),
        )
        .when(!p.notes.is_empty(), |el| {
            el.child(
                h_flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(9.))
                    .py(px(5.))
                    .rounded_lg()
                    .bg(if hk_bad || !p.enabled {
                        palette.err_tint
                    } else {
                        palette.subtle_bg
                    })
                    .child(lucide_icon(
                        CatalogIcon::CircleAlert,
                        12.,
                        if hk_bad || !p.enabled {
                            palette.status_err
                        } else {
                            palette.text_muted
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(if hk_bad || !p.enabled {
                                palette.status_err
                            } else {
                                palette.text_muted
                            })
                            .child(p.notes.clone()),
                    ),
            )
        })
}
