//! 独立一级页面「Web 桥接」（Gemini Bridge + Camoufox 单号物理隔离控制台）：
//! - **防封号安全护栏**：固定单号 `:109XX` 出口 + 固定 macOS 指纹 + 禁开 DOM 自动跳过确认；
//! - **四大隔离组件状态与一键自愈**：Camoufox 内核、Gemini Bridge 服务、Firefox 隔离扩展 + NativeHost、Cloudflared；
//! - **受管隧道与网页配对闭环**：一键启停 Quick / Named Tunnel、一键复制 `/mcp` 连接地址、网页配对码直填批准；
//! - **单号同出口隔离启动台**：按账号专属代理（带 Google TLS 连通预检）一键拉起预挂载扩展的 Camoufox 打开 `gemini.google.com/app`；
//! - **受控本地项目工作区**：支持在线零停机（不断 Quick Tunnel 网址）添加/选择文件夹或移除项目授权。

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::browser::normalize_profile_dir_key;
use crate::daemon::BackendCmd;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{
    account_avatar_masked, pill_btn_base, status_dot, tier_badge, toggle_switch,
};
use crate::ui::workspace::{ToastKind, Workspace};

pub fn render(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let gb = &ws.gemini_bridge;
    let cfx_ok = ws.camoufox.available;
    let ext_ok = gb.addon_available && gb.native_manifest_installed;
    let all_ready = cfx_ok && gb.cli_available && ext_ok && gb.cloudflared_available;

    let card_shell = || {
        v_flex()
            .w_full()
            .p(px(16.))
            .gap(px(12.))
            .rounded_2xl()
            .bg(palette.card_bg)
            .border_1()
            .border_color(palette.border)
            .shadow(palette.card_shadow(false))
    };

    let section_header = |icon: CatalogIcon, title: &'static str| {
        h_flex()
            .items_center()
            .gap(px(7.))
            .child(lucide_icon(icon, 14., palette.accent_indigo))
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text_primary)
                    .child(title),
            )
    };

    // 1. 四大隔离组件状态胶囊网格
    let comp_pill = |label: &'static str, ok: bool, detail: String| {
        h_flex()
            .flex_1()
            .min_w_0()
            .px(px(11.))
            .py(px(8.5))
            .gap(px(8.))
            .rounded_xl()
            .bg(if ok {
                palette.card_solid_bg
            } else {
                palette.warn_tint
            })
            .border_1()
            .border_color(if ok {
                palette.border
            } else {
                palette.status_warn.opacity(0.5)
            })
            .items_center()
            .child(status_dot(
                if ok {
                    palette.status_ok
                } else {
                    palette.status_warn
                },
                ok,
                7.5,
            ))
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(label),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(10.5))
                            .text_color(palette.text_muted)
                            .child(detail),
                    ),
            )
    };

    let components_row = h_flex()
        .w_full()
        .gap(px(8.))
        .child(comp_pill(
            "Camoufox 隔离内核",
            cfx_ok,
            if cfx_ok {
                format!(
                    "已就绪 ({})",
                    ws.camoufox.version.as_deref().unwrap_or("便携版")
                )
            } else {
                "未检测到，请先在设置或向导安装".into()
            },
        ))
        .child(comp_pill(
            "Gemini Bridge 服务",
            gb.cli_available,
            gb.cli_path
                .clone()
                .unwrap_or_else(|| "未安装本机助手".into()),
        ))
        .child(comp_pill(
            "Firefox 扩展 & NativeHost",
            ext_ok,
            if ext_ok {
                "已构建并注册 macOS/Win 宿主".into()
            } else {
                "缺失扩展或 NativeMessaging 清单".into()
            },
        ))
        .child(comp_pill(
            "Cloudflared 隧道",
            gb.cloudflared_available,
            gb.cloudflared_path
                .clone()
                .unwrap_or_else(|| "未安装 cloudflared".into()),
        ));

    // 2. 审批同轮等待秒数分段胶囊
    let wait_opts: &[(u32, &str)] = &[(0, "不等待"), (15, "15s"), (30, "30s (推荐)"), (45, "45s")];
    let cur_wait = ws.settings.gemini_bridge_approval_wait_secs;
    let mut wait_pills = h_flex()
        .p(px(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(px(2.));
    for (idx, (secs, label)) in wait_opts.iter().enumerate() {
        let active = cur_wait == *secs;
        let this_w = this.clone();
        let next_s = *secs;
        wait_pills = wait_pills.child(
            div()
                .id(("gb-wait-pill", idx))
                .px(px(8.5))
                .py(px(3.5))
                .rounded_md()
                .bg(if active {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
                })
                .when(active, |el| el.shadow(palette.button_shadow()))
                .cursor_pointer()
                .text_size(px(11.))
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
                    let _ = this_w.update(cx, |w, cx| {
                        w.settings.gemini_bridge_approval_wait_secs = next_s;
                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                        cx.notify();
                    });
                })
                .child(*label),
        );
    }

    // 3. 隧道与配对控制区事件闭包准备
    let this_start = this.clone();
    let this_stop = this.clone();
    let this_repair = this.clone();
    let this_refresh = this.clone();
    let this_copy_mcp = this.clone();
    let this_approve = this.clone();
    let this_toggle_tun_proxy = this.clone();
    let this_toggle_auto_addon = this.clone();
    let mcp_url_opt = gb.mcp_endpoint.clone();
    let service_running = gb.service_running;
    let gb_refreshing = ws.gb_refreshing;
    let waiting_continue = gb.pending_pairing_waiting_continue;
    let waiting_approve = gb.pending_pairing_waiting_approve;
    let tun_use_proxy = ws.settings.gemini_bridge_use_proxy_for_tunnel;
    let auto_inject_addon = ws.settings.gemini_bridge_auto_inject_addon;

    // 4. 筛选健康且已绑定出口的账号列表供一键隔离打开 Gemini Web
    let mut ready_accounts: Vec<&crate::core::models::AccountRecord> = ws
        .accounts
        .iter()
        .filter(|a| !a.disabled && a.bound_proxy_id.is_some())
        .collect();
    ready_accounts.sort_by(|a, b| {
        let rank = |acc: &crate::core::models::AccountRecord| {
            let healthy = ws.is_account_healthy(acc);
            let tier_r: u8 = match acc.tier_label() {
                "ULTRA" => 0,
                "PRO" => 1,
                "FREE" => 2,
                _ => 3,
            };
            (!healthy, tier_r, acc.email.to_ascii_lowercase())
        };
        rank(a).cmp(&rank(b))
    });

    let mut account_rows = v_flex().w_full().gap(px(8.));
    if ready_accounts.is_empty() {
        account_rows = account_rows.child(
            div()
                .w_full()
                .px(px(12.))
                .py(px(14.))
                .rounded_xl()
                .bg(palette.muted_surface_bg)
                .border_1()
                .border_dashed()
                .border_color(palette.border)
                .text_size(px(12.))
                .text_color(palette.text_muted)
                .child("暂无已绑定专属出口代理的可用账号。请先在「账号」页为用于 Gemini Web 的账号绑定独立代理节点。"),
        );
    } else {
        for chunk in ready_accounts.chunks(2) {
            let mut row = h_flex().w_full().gap(px(8.)).items_stretch();
            for acc in chunk {
                let proxy = ws.proxy_for(acc.bound_proxy_id.as_deref());
                let proxy_desc = proxy
                    .map(|p| {
                        let ip = p.last_egress_ip.as_deref().unwrap_or("待探测");
                        format!("{} · :{} ({ip})", p.name, p.effective_port())
                    })
                    .unwrap_or_else(|| "未绑出口".into());
                let profile_running = acc
                    .browser_profile_dir
                    .as_deref()
                    .map(normalize_profile_dir_key)
                    .is_some_and(|k| !k.is_empty() && ws.running_browser_profiles.contains(&k));
                let issue_badge = acc.quota.as_ref().and_then(|q| q.short_issue_badge());
                let aid = acc.id.clone();
                let this_open = this.clone();

                row = row.child(
                    h_flex()
                        .id(SharedString::from(format!("gb-open-acc-{}", acc.id)))
                        .flex_1()
                        .min_w_0()
                        .px(px(12.))
                        .py(px(10.))
                        .gap(px(10.))
                        .rounded_xl()
                        .bg(palette.card_solid_bg)
                        .border_1()
                        .border_color(if profile_running {
                            palette.status_ok.opacity(0.55)
                        } else {
                            palette.border
                        })
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .min_w_0()
                                .flex_1()
                                .items_center()
                                .gap(px(9.))
                                .child(account_avatar_masked(
                                    &acc.email,
                                    acc.tier_label(),
                                    ws.is_privacy_masked(),
                                    30.,
                                    palette,
                                ))
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .flex_1()
                                        .gap(px(2.))
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .items_center()
                                                .gap(px(6.))
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(px(12.))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(palette.text_primary)
                                                        .child(ws.display_email(&acc.email)),
                                                )
                                                .child(tier_badge(acc.tier_label(), palette))
                                                .when_some(issue_badge, |el, b| {
                                                    el.child(
                                                        div()
                                                            .px(px(5.))
                                                            .py(px(1.))
                                                            .rounded_sm()
                                                            .bg(palette.warn_tint)
                                                            .text_size(px(10.))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(palette.status_warn)
                                                            .child(b),
                                                    )
                                                }),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .truncate()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .child(proxy_desc),
                                        ),
                                ),
                        )
                        .child(
                            pill_btn_base(false, palette)
                                .id(SharedString::from(format!("gb-btn-launch-{}", acc.id)))
                                .on_click(move |_, _, cx| {
                                    let id = aid.clone();
                                    let _ = this_open.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::OpenAccountGeminiBridgeWeb(id));
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Globe,
                                    13.,
                                    if profile_running {
                                        palette.status_ok
                                    } else {
                                        palette.accent_indigo
                                    },
                                ))
                                .child(if profile_running {
                                    "新开 Gemini 标签"
                                } else {
                                    "隔离打开 Gemini"
                                }),
                        ),
                );
            }
            if chunk.len() == 1 {
                row = row.child(div().flex_1());
            }
            account_rows = account_rows.child(row);
        }
    }

    // 5. 已授权本地项目工作区列表
    let this_pick_folder = this.clone();
    let this_add_typed = this.clone();
    let mut workspace_list = v_flex().w_full().gap(px(6.));
    if gb.workspaces.is_empty() {
        workspace_list = workspace_list.child(
            div()
                .w_full()
                .px(px(12.))
                .py(px(12.))
                .rounded_xl()
                .bg(palette.muted_surface_bg)
                .border_1()
                .border_dashed()
                .border_color(palette.border)
                .text_size(px(12.))
                .text_color(palette.text_muted)
                .child("尚未登记任何本机受控目录。点击右上角「选择文件夹登记」添加允许 Gemini 访问的本地项目（最小权限隔离）。"),
        );
    } else {
        for (idx, item) in gb.workspaces.iter().enumerate() {
            let pid = item.id.clone();
            let this_rm = this.clone();
            workspace_list = workspace_list.child(
                h_flex()
                    .id(("gb-ws-row", idx))
                    .w_full()
                    .px(px(12.))
                    .py(px(8.5))
                    .gap(px(10.))
                    .rounded_xl()
                    .bg(palette.card_solid_bg)
                    .border_1()
                    .border_color(palette.border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .min_w_0()
                            .flex_1()
                            .items_center()
                            .gap(px(8.))
                            .child(lucide_icon(
                                CatalogIcon::FolderInput,
                                14.,
                                palette.accent_indigo,
                            ))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_primary)
                                    .child(item.id.clone()),
                            )
                            .when(item.is_default, |el| {
                                el.child(
                                    div()
                                        .px(px(6.))
                                        .py(px(1.))
                                        .rounded_full()
                                        .bg(palette.indigo_tint)
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(palette.accent_indigo)
                                        .child("默认工作区"),
                                )
                            })
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .text_color(palette.text_muted)
                                    .child(item.path.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .id(("gb-ws-rm", idx))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded_lg()
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.subtle_bg))
                            .text_size(px(11.))
                            .text_color(palette.status_err)
                            .on_click(move |_, _, cx| {
                                let id = pid.clone();
                                let _ = this_rm.update(cx, |w, _| {
                                    w.send_cmd(BackendCmd::RemoveGeminiBridgeWorkspace(id));
                                });
                            })
                            .child("移除"),
                    ),
            );
        }
    }

    // 最近隧道日志摘要（取末尾 12 行，经统一脱敏处理）
    let has_recent_logs = !gb.recent_logs.is_empty();
    let tail_logs: String = if !has_recent_logs {
        "（隧道尚未启动，点击上方「启动隧道与 MCP 服务」即可自动分配免费 Cloudflare HTTPS /mcp 接入地址）"
            .to_string()
    } else {
        let len = gb.recent_logs.len();
        let start = len.saturating_sub(12);
        ws.display_text_redacted(&gb.recent_logs[start..].join("\n"))
    };
    let tunnel_last_error: Option<String> = if service_running {
        None
    } else {
        gb.last_error
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| ws.display_text_redacted(s))
    };
    let this_copy_err = this.clone();
    let this_copy_logs = this.clone();

    v_flex()
        .id("gemini-bridge-page-scroll")
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .gap(px(14.))
        .pr(px(4.))
        .pb(px(16.))
        // 页头
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.text_primary)
                                .child("Gemini Bridge · Camoufox 物理隔离工作台"),
                        )
                        .child(
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(if service_running && waiting_continue > 0 {
                                    palette.warn_tint
                                } else if service_running {
                                    palette.indigo_tint
                                } else if all_ready {
                                    palette.subtle_bg
                                } else {
                                    palette.warn_tint
                                })
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if service_running && waiting_continue > 0 {
                                    palette.status_warn
                                } else if service_running {
                                    palette.status_ok
                                } else if all_ready {
                                    palette.text_secondary
                                } else {
                                    palette.status_warn
                                })
                                .child(if service_running {
                                    let p = gb.active_port.unwrap_or(ws.settings.gemini_bridge_port);
                                    if waiting_continue > 0 {
                                        format!(
                                            "隧道在线 :{p} · 待网页点 Continue ({waiting_continue}) · 已配对 {} · 待审批 {}",
                                            gb.paired_connections, gb.pending_approvals
                                        )
                                    } else if waiting_approve > 0 {
                                        format!(
                                            "隧道在线 :{p} · 待批准配对码 ({waiting_approve}) · 已配对 {} · 待审批 {}",
                                            gb.paired_connections, gb.pending_approvals
                                        )
                                    } else {
                                        format!(
                                            "隧道在线 :{p} · 已配对 {} · 待审批 {}",
                                            gb.paired_connections, gb.pending_approvals
                                        )
                                    }
                                } else if all_ready {
                                    "四大组件已就绪 · 隧道待启动".to_string()
                                } else {
                                    "部分组件待安装".to_string()
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            pill_btn_base(false, palette)
                                .id("gb-btn-refresh")
                                .on_click(move |_, _, cx| {
                                    let _ = this_refresh.update(cx, |w, cx| {
                                        if w.gb_refreshing {
                                            return;
                                        }
                                        w.gb_refreshing = true;
                                        w.send_cmd(BackendCmd::RefreshGeminiBridgeStatus);
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::RefreshCw,
                                    13.,
                                    if gb_refreshing {
                                        palette.accent_indigo
                                    } else {
                                        palette.text_secondary
                                    },
                                ))
                                .child(if gb_refreshing {
                                    "刷新中…"
                                } else {
                                    "刷新状态"
                                }),
                        )
                        .child(
                            pill_btn_base(!all_ready, palette)
                                .id("gb-btn-repair")
                                .on_click(move |_, _, cx| {
                                    let _ = this_repair.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::InstallOrRepairGeminiBridge);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Download,
                                    13.,
                                    if !all_ready {
                                        palette.primary_fg
                                    } else {
                                        palette.text_secondary
                                    },
                                ))
                                .child(if all_ready {
                                    "校验 / 修复组件"
                                } else {
                                    "一键安装 / 修复组件"
                                }),
                        ),
                ),
        )
        // 防封号硬核护栏提示卡 + 四大组件状态
        .child(
            card_shell()
                .child(section_header(
                    CatalogIcon::ShieldCheck,
                    "三重防封号隔离护栏 & 本机组件状态",
                ))
                .child(
                    div()
                        .w_full()
                        .px(px(12.))
                        .py(px(9.))
                        .rounded_xl()
                        .bg(palette.indigo_tint)
                        .border_1()
                        .border_color(palette.accent_indigo.opacity(0.28))
                        .text_size(px(11.5))
                        .text_color(palette.text_primary)
                        .child("安全准则：① 每个账号强制走专属 :109XX 出口 + 持久化固定 macOS 指纹（杜绝随机换指纹与跨 OS Canvas 噪点触发盗号风控）；② 严禁开启扩展内「自动跳过网页权限确认」（改在 Gemini 网页「更多 → 自定义」将你的连接器设为官方「始终允许」）；③ 建议使用独立 Google 账号，写入与执行命令保持「每次询问」。"),
                )
                .child(components_row),
        )
        // 卡片 2：隧道服务启停、/mcp 地址复制与配对码批准
        .child(
            card_shell()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(section_header(
                            CatalogIcon::Plug,
                            "1. 本机 MCP 服务 & Cloudflare HTTPS 隧道控制",
                        ))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(palette.text_muted)
                                                .child("审批同轮等待"),
                                        )
                                        .child(wait_pills),
                                )
                                .when(!service_running, |el| {
                                    el.child(
                                        pill_btn_base(true, palette)
                                            .id("gb-btn-start-tunnel")
                                            .on_click(move |_, _, cx| {
                                                let _ = this_start.update(cx, |w, _| {
                                                    w.send_cmd(
                                                        BackendCmd::StartGeminiBridgeTunnel,
                                                    );
                                                });
                                            })
                                            .child(lucide_icon(
                                                CatalogIcon::Power,
                                                13.,
                                                palette.primary_fg,
                                            ))
                                            .child("启动隧道与 MCP 服务"),
                                    )
                                })
                                .when(service_running, |el| {
                                    let this_restart = this.clone();
                                    el.child(
                                        pill_btn_base(false, palette)
                                            .id("gb-btn-restart-tunnel")
                                            .on_click(move |_, _, cx| {
                                                let _ = this_restart.update(cx, |w, _| {
                                                    w.send_cmd(
                                                        BackendCmd::StartGeminiBridgeTunnel,
                                                    );
                                                });
                                            })
                                            .child(lucide_icon(
                                                CatalogIcon::RotateCcw,
                                                13.,
                                                palette.text_secondary,
                                            ))
                                            .child("重启隧道"),
                                    )
                                    .child(
                                        pill_btn_base(false, palette)
                                            .id("gb-btn-stop-tunnel")
                                            .on_click(move |_, _, cx| {
                                                let _ = this_stop.update(cx, |w, _| {
                                                    w.send_cmd(BackendCmd::StopGeminiBridgeTunnel);
                                                });
                                            })
                                            .child(lucide_icon(
                                                CatalogIcon::X,
                                                13.,
                                                palette.status_err,
                                            ))
                                            .child("停止服务"),
                                    )
                                }),
                        ),
                )
                // /mcp 接入网址栏
                .child(
                    h_flex()
                        .w_full()
                        .px(px(12.))
                        .py(px(9.))
                        .gap(px(10.))
                        .rounded_xl()
                        .bg(palette.muted_surface_bg)
                        .border_1()
                        .border_color(palette.border)
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .min_w_0()
                                .flex_1()
                                .items_center()
                                .gap(px(8.))
                                .child(status_dot(
                                    if mcp_url_opt.is_some() {
                                        palette.status_ok
                                    } else if service_running {
                                        palette.status_warn
                                    } else {
                                        palette.status_idle
                                    },
                                    mcp_url_opt.is_some(),
                                    7.5,
                                ))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .truncate()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if mcp_url_opt.is_some() {
                                            palette.accent_indigo
                                        } else {
                                            palette.text_muted
                                        })
                                        .child(mcp_url_opt.clone().unwrap_or_else(|| {
                                            if service_running {
                                                "正在等待 cloudflared 分配公网 HTTPS /mcp 地址…".into()
                                            } else {
                                                "启动隧道后将在此自动生成 https://xxxx.trycloudflare.com/mcp 连接地址".into()
                                            }
                                        })),
                                ),
                        )
                        .when_some(mcp_url_opt, |el, mcp_url| {
                            el.child(
                                pill_btn_base(false, palette)
                                    .id("gb-btn-copy-mcp")
                                    .on_click(move |_, _, cx| {
                                        let u = mcp_url.clone();
                                        let _ = this_copy_mcp.update(cx, |w, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                u.clone(),
                                            ));
                                            w.set_toast(
                                                ToastKind::Ok,
                                                format!("已复制 MCP 接入地址: {u}"),
                                            );
                                            cx.notify();
                                        });
                                    })
                                    .child(lucide_icon(
                                        CatalogIcon::Copy,
                                        12.5,
                                        palette.accent_indigo,
                                    ))
                                    .child("复制 /mcp 地址"),
                            )
                        }),
                )
                // 隧道启动失败完整报错提示栏（保留现场、完整折行、支持一键复制与针对性排查提示）
                .when_some(tunnel_last_error, |el, err_text| {
                    let lower = err_text.to_ascii_lowercase();
                    let rate_limit_hint = if lower.contains("rate-limited")
                        || lower.contains("http 429")
                        || lower.contains("too many requests")
                    {
                        Some(
                            "排查建议：Cloudflare 免费 Quick Tunnel 当前触发了请求限流（HTTP 429）。可稍候数分钟后重试、切换下方「Cloudflared 隧道经本机代理出站」更换出口 IP，或在设置中配置固定 Named Tunnel。",
                        )
                    } else {
                        None
                    };
                    let copy_err = err_text.clone();
                    el.child(
                        v_flex()
                            .id("gb-last-error-banner")
                            .w_full()
                            .min_w_0()
                            .px(px(12.))
                            .py(px(10.))
                            .gap(px(6.))
                            .rounded_xl()
                            .bg(palette.err_tint)
                            .border_1()
                            .border_color(palette.status_err.opacity(0.45))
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
                                            .child(lucide_icon(
                                                CatalogIcon::CircleAlert,
                                                13.5,
                                                palette.status_err,
                                            ))
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.status_err)
                                                    .child("最近一次隧道启动失败"),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .id("gb-btn-copy-last-error")
                                            .flex_shrink_0()
                                            .px(px(7.))
                                            .py(px(2.5))
                                            .gap(px(4.))
                                            .items_center()
                                            .rounded_md()
                                            .bg(palette.card_solid_bg)
                                            .border_1()
                                            .border_color(palette.status_err.opacity(0.35))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(palette.subtle_bg))
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.status_err)
                                            .on_click(move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    copy_err.clone(),
                                                ));
                                                let _ = this_copy_err.update(cx, |w, cx| {
                                                    w.set_toast(
                                                        ToastKind::Ok,
                                                        "已复制完整隧道报错信息",
                                                    );
                                                    cx.notify();
                                                });
                                            })
                                            .child(lucide_icon(
                                                CatalogIcon::Copy,
                                                11.,
                                                palette.status_err,
                                            ))
                                            .child("复制报错"),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_size(px(11.5))
                                    .line_height(px(17.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.status_err)
                                    .child(err_text),
                            )
                            .when_some(rate_limit_hint, |inner, hint| {
                                inner.child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .text_size(px(11.))
                                        .line_height(px(16.5))
                                        .text_color(palette.text_secondary)
                                        .child(hint),
                                )
                            }),
                    )
                })
                // 网页配对码快捷审批输入行 + 开关选项
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&ws.gb_pairing_code_input)),
                        )
                        .child(
                            pill_btn_base(false, palette)
                                .id("gb-btn-approve-code")
                                .on_click(move |_, window, cx| {
                                    let _ = this_approve.update(cx, |w, cx| {
                                        let code = w
                                            .gb_pairing_code_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_string();
                                        w.send_cmd(BackendCmd::ApproveGeminiBridgeCode(code));
                                        w.gb_pairing_code_input.update(cx, |st, cx| {
                                            st.set_value(String::new(), window, cx);
                                        });
                                    });
                                })
                                .child(lucide_icon(CatalogIcon::Check, 13., palette.status_ok))
                                .child("批准网页配对码"),
                        ),
                )
                .when(waiting_continue > 0 || waiting_approve > 0, |el| {
                    let banner_text = if waiting_continue > 0 {
                        format!(
                            "已在本机放行 {waiting_continue} 个配对码！请在 3 分钟内切回隔离浏览器的「Approved on this computer」标签页，点击「Continue to application」完成最终绑定（完成后此处自动更新为已配对）。"
                        )
                    } else {
                        format!(
                            "检测到隔离浏览器已生成 {waiting_approve} 个待批准配对码，请复制网页中的「One-time request code」粘贴到上方输入框并点击「批准网页配对码」。"
                        )
                    };
                    el.child(
                        div()
                            .w_full()
                            .px(px(12.))
                            .py(px(8.5))
                            .rounded_xl()
                            .bg(palette.warn_tint)
                            .border_1()
                            .border_color(palette.status_warn.opacity(0.45))
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.status_warn)
                            .child(banner_text),
                    )
                })
                // 两个实用开关：自动注入扩展 + 隧道走本地代理
                .child(
                    h_flex()
                        .w_full()
                        .pt(px(4.))
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            h_flex()
                                .id("gb-toggle-auto-addon")
                                .items_center()
                                .gap(px(8.))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_toggle_auto_addon.update(cx, |w, cx| {
                                        w.settings.gemini_bridge_auto_inject_addon =
                                            !w.settings.gemini_bridge_auto_inject_addon;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(auto_inject_addon, palette))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(palette.text_secondary)
                                        .child("启动任意隔离 Camoufox 窗口时默认挂载 Bridge 扩展"),
                                ),
                        )
                        .child(
                            h_flex()
                                .id("gb-toggle-tunnel-proxy")
                                .items_center()
                                .gap(px(8.))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_toggle_tun_proxy.update(cx, |w, cx| {
                                        w.settings.gemini_bridge_use_proxy_for_tunnel =
                                            !w.settings.gemini_bridge_use_proxy_for_tunnel;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(tun_use_proxy, palette))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(palette.text_secondary)
                                        .child("Cloudflared 隧道经本机代理出站（直连 Cloudflare 受阻时开启）"),
                                ),
                        ),
                )
                // 紧凑实时日志框（支持纵向滚动与一键脱敏复制）
                .child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .p(px(10.))
                        .gap(px(6.))
                        .rounded_xl()
                        .bg(palette.muted_surface_bg)
                        .border_1()
                        .border_color(palette.border)
                        .when(has_recent_logs, |el| {
                            let copy_logs = tail_logs.clone();
                            el.child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.text_faint)
                                            .child("最近隧道日志"),
                                    )
                                    .child(
                                        h_flex()
                                            .id("gb-btn-copy-tail-logs")
                                            .px(px(6.5))
                                            .py(px(2.))
                                            .gap(px(4.))
                                            .items_center()
                                            .rounded_md()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(palette.subtle_bg))
                                            .text_size(px(10.5))
                                            .text_color(palette.text_muted)
                                            .on_click(move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    copy_logs.clone(),
                                                ));
                                                let _ = this_copy_logs.update(cx, |w, cx| {
                                                    w.set_toast(ToastKind::Ok, "已复制隧道日志");
                                                    cx.notify();
                                                });
                                            })
                                            .child(lucide_icon(
                                                CatalogIcon::Copy,
                                                11.,
                                                palette.text_muted,
                                            ))
                                            .child("复制日志"),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .id("gb-tail-logs-scroll")
                                .w_full()
                                .min_w_0()
                                .max_h(px(180.))
                                .overflow_y_scroll()
                                .text_size(px(11.))
                                .line_height(px(16.5))
                                .text_color(palette.text_muted)
                                .child(tail_logs),
                        ),
                ),
        )
        // 卡片 3：单号同出口隔离 Camoufox 启动台
        .child(
            card_shell()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(section_header(
                            CatalogIcon::Globe,
                            "2. 单号同出口 Camoufox 隔离浏览器启动台（直达 gemini.google.com/app）",
                        ))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(palette.text_muted)
                                .child("启动前自动执行出口 Google TLS 预检 · Fail-Closed 零串号"),
                        ),
                )
                .child(account_rows),
        )
        // 卡片 4：受控本地项目工作区管理
        .child(
            card_shell()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(section_header(
                            CatalogIcon::FolderInput,
                            "3. 已授权本机受控项目目录（隧道在线也可零停机热增删）",
                        ))
                        .child(
                            pill_btn_base(false, palette)
                                .id("gb-btn-pick-folder")
                                .on_click(move |_, _, cx| {
                                    let _ = this_pick_folder.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::AddGeminiBridgeWorkspace {
                                            path: None,
                                            make_default: false,
                                        });
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Plus,
                                    13.,
                                    palette.accent_indigo,
                                ))
                                .child("选择文件夹登记…"),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&ws.gb_workspace_path_input)),
                        )
                        .child(
                            pill_btn_base(false, palette)
                                .id("gb-btn-add-typed-folder")
                                .on_click(move |_, window, cx| {
                                    let _ = this_add_typed.update(cx, |w, cx| {
                                        let p = w
                                            .gb_workspace_path_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_string();
                                        if p.is_empty() {
                                            w.set_toast(
                                                ToastKind::Err,
                                                "请输入本地目录路径，或点击右上角「选择文件夹登记…」",
                                            );
                                            return;
                                        }
                                        w.send_cmd(BackendCmd::AddGeminiBridgeWorkspace {
                                            path: Some(p),
                                            make_default: false,
                                        });
                                        w.gb_workspace_path_input.update(cx, |st, cx| {
                                            st.set_value(String::new(), window, cx);
                                        });
                                    });
                                })
                                .child("按路径登记"),
                        ),
                )
                .child(workspace_list),
        )
        // 卡片 5：多账号接力持棒（Plan 006）
        .child(crate::ui::gemini_bridge_relay_card::render(ws, this, palette))
}
