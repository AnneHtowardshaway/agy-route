//! 独立一级页面「MCP」：
//! - 安全护栏：额度保护止损线（达到设定百分比自动停止派发）+ 全局只读锁；
//! - 账号暴露选择：全部健康账号 / 仅勾选白名单，支持一键同步编排主力号；
//! - 统一接入配置：Antigravity / Claude Code / Codex CLI 一键写入 + 通用 JSON / Codex TOML /「复制给 AI 自动配置」提示词。

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::mcp_runner::{account_min_effective_quota_pct, is_account_exposed_to_mcp};
use crate::daemon::BackendCmd;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{status_dot, tier_badge, toggle_switch};
use crate::ui::workspace::{ToastKind, Workspace};

pub fn render(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let now = chrono::Utc::now().timestamp();
    let floor_pct = ws.settings.mcp_quota_floor_pct.clamp(0, 80);
    let is_selected_mode = ws.settings.mcp_expose_mode.eq_ignore_ascii_case("selected");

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

    // 1. 统计健康账号与当前暴露/受保护数量
    let mut healthy_accounts: Vec<&crate::core::models::AccountRecord> = ws
        .accounts
        .iter()
        .filter(|a| ws.is_account_healthy(a))
        .collect();
    // 排序：编排顺位靠前 -> 已在白名单 -> ULTRA > PRO > FREE -> 邮箱
    healthy_accounts.sort_by(|a, b| {
        let key = |acc: &crate::core::models::AccountRecord| {
            let qpos = ws
                .settings
                .auto_switch_order
                .iter()
                .position(|id| id == &acc.id)
                .unwrap_or(usize::MAX);
            let allowed = ws.settings.mcp_allowed_accounts.iter().any(|id| id == &acc.id);
            let tier_r: u8 = match acc.tier_label() {
                "ULTRA" => 0,
                "PRO" => 1,
                "FREE" => 2,
                _ => 3,
            };
            (qpos, !allowed, tier_r, acc.email.to_ascii_lowercase())
        };
        key(a).cmp(&key(b))
    });

    let total_healthy = healthy_accounts.len();
    let exposed_count = healthy_accounts
        .iter()
        .filter(|a| is_account_exposed_to_mcp(a, &ws.settings))
        .count();
    let protected_count = healthy_accounts
        .iter()
        .filter(|a| {
            is_account_exposed_to_mcp(a, &ws.settings)
                && floor_pct > 0
                && account_min_effective_quota_pct(a, now).is_some_and(|p| p <= floor_pct)
        })
        .count();

    // 2. 顶部快捷复制按钮
    let this_copy_ai = this.clone();
    let this_copy_json = this.clone();
    let this_copy_toml = this.clone();
    let ai_prompt = ws.mcp_config.ai_setup_prompt.clone();
    let json_snip = ws.mcp_config.snippet_json.clone();
    let toml_snip = ws.mcp_config.codex_toml_snippet.clone();

    // 3. 额度保护止损线分段胶囊
    let floor_opts: &[(i32, &str)] = &[
        (0, "关闭"),
        (10, "≤ 10%"),
        (15, "≤ 15%"),
        (20, "≤ 20%"),
        (30, "≤ 30%"),
        (40, "≤ 40%"),
    ];
    let mut floor_pills = h_flex()
        .p(px(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(px(2.));
    for (idx, (val, label)) in floor_opts.iter().enumerate() {
        let active = floor_pct == *val;
        let this_f = this.clone();
        let next_v = *val;
        floor_pills = floor_pills.child(
            div()
                .id(("mcp-floor-pill", idx))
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
                    let _ = this_f.update(cx, |w, cx| {
                        w.settings.mcp_quota_floor_pct = next_v;
                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                        cx.notify();
                    });
                })
                .child(*label),
        );
    }

    // 4. 暴露模式分段胶囊（全部健康号 | 仅勾选白名单）
    let mode_opts = [("all", "全部健康号"), ("selected", "仅勾选白名单")];
    let mut expose_mode_pills = h_flex()
        .p(px(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(px(2.));
    for (idx, (val, label)) in mode_opts.iter().enumerate() {
        let active = ws.settings.mcp_expose_mode.eq_ignore_ascii_case(val);
        let this_m = this.clone();
        let next_m = (*val).to_string();
        expose_mode_pills = expose_mode_pills.child(
            div()
                .id(("mcp-expose-mode", idx))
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
                    let m = next_m.clone();
                    let _ = this_m.update(cx, |w, cx| {
                        w.settings.mcp_expose_mode = m;
                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                        cx.notify();
                    });
                })
                .child(*label),
        );
    }

    // 5. 账号暴露选择网格（2 列紧凑卡片，点击即勾选/取消）
    let mut account_grid = v_flex().w_full().gap(px(8.));
    if healthy_accounts.is_empty() {
        account_grid = account_grid.child(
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
                .child("当前暂无可用健康账号（需启用、已绑未送中出口且非封禁/待验证）。"),
        );
    } else {
        for chunk in healthy_accounts.chunks(2) {
            let mut row = h_flex().w_full().gap(px(8.)).items_stretch();
            for acc in chunk {
                let checked = is_account_exposed_to_mcp(acc, &ws.settings);
                let min_pct = account_min_effective_quota_pct(acc, now);
                let hit_floor = floor_pct > 0 && min_pct.is_some_and(|p| p <= floor_pct);
                let proxy = ws.proxy_for(acc.bound_proxy_id.as_deref());
                let proxy_label = proxy
                    .map(|p| format!("{} · :{}", p.name, p.effective_port()))
                    .unwrap_or_else(|| "未绑出口".into());
                let qpos = ws
                    .settings
                    .auto_switch_order
                    .iter()
                    .position(|id| id == &acc.id)
                    .map(|i| i + 1);
                let alias_clean = acc.cli_alias.trim().to_string();
                let aid_toggle = acc.id.clone();
                let this_toggle = this.clone();

                row = row.child(
                    h_flex()
                        .id(SharedString::from(format!("mcp-acc-pick-{}", acc.id)))
                        .flex_1()
                        .min_w_0()
                        .px(px(11.))
                        .py(px(9.))
                        .gap(px(10.))
                        .rounded_xl()
                        .bg(if checked {
                            if hit_floor {
                                palette.warn_tint
                            } else {
                                palette.indigo_tint
                            }
                        } else {
                            palette.card_solid_bg
                        })
                        .border_1()
                        .border_color(if checked {
                            if hit_floor {
                                palette.status_warn.opacity(0.6)
                            } else {
                                palette.accent_indigo.opacity(0.55)
                            }
                        } else {
                            palette.border
                        })
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.accent_indigo))
                        .on_click(move |_, _, cx| {
                            let id = aid_toggle.clone();
                            let _ = this_toggle.update(cx, |w, cx| {
                                // 若原本处于「全部健康号」模式，点击单号自动切到白名单模式并从当前健康集剔除该号
                                if !w.settings.mcp_expose_mode.eq_ignore_ascii_case("selected") {
                                    let all_healthy_ids: Vec<String> = w
                                        .accounts
                                        .iter()
                                        .filter(|a| w.is_account_healthy(a) && a.id != id)
                                        .map(|a| a.id.clone())
                                        .collect();
                                    w.settings.mcp_expose_mode = "selected".into();
                                    w.settings.mcp_allowed_accounts = all_healthy_ids;
                                } else if let Some(pos) = w
                                    .settings
                                    .mcp_allowed_accounts
                                    .iter()
                                    .position(|x| x == &id)
                                {
                                    w.settings.mcp_allowed_accounts.remove(pos);
                                } else {
                                    w.settings.mcp_allowed_accounts.push(id);
                                }
                                w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                cx.notify();
                            });
                        })
                        // 左侧勾选圆框
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .w(px(22.))
                                .h(px(22.))
                                .rounded_full()
                                .bg(if checked {
                                    if hit_floor {
                                        palette.status_warn
                                    } else {
                                        palette.accent_indigo
                                    }
                                } else {
                                    palette.subtle_bg
                                })
                                .border_1()
                                .border_color(if checked {
                                    if hit_floor {
                                        palette.status_warn
                                    } else {
                                        palette.accent_indigo
                                    }
                                } else {
                                    palette.border_strong
                                })
                                .items_center()
                                .justify_center()
                                .child(if checked {
                                    lucide_icon(CatalogIcon::Check, 12.5, palette.primary_fg)
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                }),
                        )
                        // 右侧账号信息
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .gap(px(3.))
                                .child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .gap(px(5.))
                                        .min_w_0()
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex_1()
                                                .truncate()
                                                .text_size(px(12.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child(ws.display_email(&acc.email)),
                                        )
                                        .when_some(qpos, |el, p| {
                                            el.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px(px(5.))
                                                    .py(px(1.))
                                                    .rounded_sm()
                                                    .bg(palette.card_solid_bg)
                                                    .border_1()
                                                    .border_color(palette.accent_indigo.opacity(0.35))
                                                    .text_size(px(10.))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(palette.accent_indigo)
                                                    .child(format!("#{p}")),
                                            )
                                        })
                                        .when(!alias_clean.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px(px(5.))
                                                    .py(px(1.))
                                                    .rounded_sm()
                                                    .bg(palette.primary_bg)
                                                    .text_size(px(10.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.primary_fg)
                                                    .child(alias_clean),
                                            )
                                        })
                                        .child(tier_badge(acc.tier_label(), palette)),
                                )
                                .child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(px(11.))
                                                .text_color(palette.text_muted)
                                                .child(proxy_label),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(px(10.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(if hit_floor {
                                                    palette.status_warn
                                                } else {
                                                    palette.status_ok
                                                })
                                                .child(match (min_pct, hit_floor) {
                                                    (Some(p), true) => {
                                                        format!("余 {p}% · 已保护停派")
                                                    }
                                                    (Some(p), false) => format!("最低余 {p}%"),
                                                    (None, _) => "待刷额度".to_string(),
                                                }),
                                        ),
                                ),
                        ),
                );
            }
            if chunk.len() == 1 {
                row = row.child(div().flex_1());
            }
            account_grid = account_grid.child(row);
        }
    }

    // 6. 统一接入配置预览切换（通用 JSON | Codex TOML | 发给 AI 自动配置）
    let preview_tabs = [
        (0usize, "通用 JSON（Antigravity / CC / Cursor）"),
        (1usize, "Codex TOML（~/.codex/config.toml）"),
        (2usize, "发给 AI 一键配置提示词"),
    ];
    let mut preview_pills = h_flex()
        .p(px(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(px(2.));
    for (idx, label) in preview_tabs {
        let active = ws.mcp_snippet_tab == idx;
        let this_tab = this.clone();
        preview_pills = preview_pills.child(
            div()
                .id(("mcp-snippet-tab", idx))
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
                    let _ = this_tab.update(cx, |w, cx| {
                        w.mcp_snippet_tab = idx;
                        cx.notify();
                    });
                })
                .child(label),
        );
    }

    let active_preview_text = match ws.mcp_snippet_tab {
        1 => ws.mcp_config.codex_toml_snippet.clone(),
        2 => ws.mcp_config.ai_setup_prompt.clone(),
        _ => ws.mcp_config.snippet_json.clone(),
    };
    let active_preview_copy = active_preview_text.clone();
    let this_copy_active = this.clone();
    let active_preview_copy_label = match ws.mcp_snippet_tab {
        1 => "复制 Codex TOML",
        2 => "复制 AI 配置提示词",
        _ => "复制通用 JSON",
    };

    // 工具徽章
    let mcp_tools = [
        ("agy_list_accounts", "查看可用账号"),
        ("agy_run", "同步派发"),
        ("agy_spawn", "并发异步拉起"),
        ("agy_status", "查任务状态"),
        ("agy_wait", "等任务汇总"),
        ("agy_kill", "终止任务"),
    ];
    let mut tool_chips = h_flex().w_full().flex_wrap().gap(px(6.));
    for (name, desc) in mcp_tools {
        tool_chips = tool_chips.child(
            h_flex()
                .items_center()
                .gap(px(5.))
                .px(px(8.))
                .py(px(3.5))
                .rounded_lg()
                .bg(palette.muted_surface_bg)
                .border_1()
                .border_color(palette.border)
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.accent_indigo)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(palette.text_muted)
                        .child(desc),
                ),
        );
    }

    // 客户端一键接入行构造器
    let client_row = |id_prefix: &'static str,
                      target_key: &'static str,
                      title: &'static str,
                      path_str: String,
                      installed: bool| {
        let this_in = this.clone();
        let this_rm = this.clone();
        h_flex()
            .w_full()
            .px(px(12.))
            .py(px(9.))
            .rounded_xl()
            .bg(palette.muted_surface_bg)
            .border_1()
            .border_color(if installed {
                palette.status_ok.opacity(0.35)
            } else {
                palette.border
            })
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
                                if installed {
                                    palette.status_ok
                                } else {
                                    palette.text_faint
                                },
                                installed,
                                7.,
                            ))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_primary)
                                    .child(if installed {
                                        format!("{title} · 已接入")
                                    } else {
                                        format!("{title} · 未接入")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(palette.text_muted)
                            .truncate()
                            .child(path_str),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(6.))
                    .child(
                        div()
                            .id(SharedString::from(format!("mcp-install-{id_prefix}")))
                            .px(px(10.))
                            .py(px(5.5))
                            .rounded_lg()
                            .bg(palette.indigo_tint)
                            .border_1()
                            .border_color(palette.accent_indigo.opacity(0.38))
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.88))
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.accent_indigo)
                            .on_click(move |_, _, cx| {
                                let _ = this_in.update(cx, |w, _| {
                                    w.send_cmd(BackendCmd::InstallMcpClient(
                                        target_key.to_string(),
                                    ));
                                });
                            })
                            .child(if installed { "更新路径" } else { "一键写入" }),
                    )
                    .when(installed, |el| {
                        el.child(
                            div()
                                .id(SharedString::from(format!("mcp-remove-{id_prefix}")))
                                .px(px(9.))
                                .py(px(5.5))
                                .rounded_lg()
                                .bg(palette.card_solid_bg)
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.status_err))
                                .text_size(px(11.5))
                                .text_color(palette.text_muted)
                                .on_click(move |_, _, cx| {
                                    let _ = this_rm.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::UninstallMcpClient(
                                            target_key.to_string(),
                                        ));
                                    });
                                })
                                .child("移除"),
                        )
                    }),
            )
    };

    let this_write_toggle = this.clone();
    let this_pick_queue = this.clone();
    let this_pick_all = this.clone();
    let this_pick_clear = this.clone();

    v_flex()
        .id("mcp-page-scroll")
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
                                .child("MCP Server"),
                        )
                        .child(
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(palette.indigo_tint)
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.accent_indigo)
                                .child(format!(
                                    "已暴露 {exposed_count}/{total_healthy} 个健康号{}",
                                    if floor_pct > 0 {
                                        format!(" · 保护线 ≤{floor_pct}%")
                                    } else {
                                        " · 保护线关闭".to_string()
                                    }
                                )),
                        )
                        .when(protected_count > 0, |el| {
                            el.child(
                                div()
                                    .px(px(8.))
                                    .py(px(2.))
                                    .rounded_full()
                                    .bg(palette.warn_tint)
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.status_warn)
                                    .child(format!("{protected_count} 个已触发额度保护停派")),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            h_flex()
                                .id("mcp-hdr-copy-json")
                                .items_center()
                                .gap(px(5.))
                                .px(px(10.))
                                .py(px(6.))
                                .rounded_xl()
                                .bg(palette.card_solid_bg)
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    let s = json_snip.clone();
                                    let _ = this_copy_json.update(cx, |w, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(s));
                                        w.set_toast(ToastKind::Ok, "已复制通用 MCP JSON 配置");
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(CatalogIcon::Copy, 12., palette.text_muted))
                                .child("复制 JSON"),
                        )
                        .child(
                            h_flex()
                                .id("mcp-hdr-copy-toml")
                                .items_center()
                                .gap(px(5.))
                                .px(px(10.))
                                .py(px(6.))
                                .rounded_xl()
                                .bg(palette.card_solid_bg)
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    let s = toml_snip.clone();
                                    let _ = this_copy_toml.update(cx, |w, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(s));
                                        w.set_toast(ToastKind::Ok, "已复制 Codex TOML 配置");
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(CatalogIcon::Terminal, 12., palette.text_muted))
                                .child("复制 Codex"),
                        )
                        .child(
                            h_flex()
                                .id("mcp-hdr-copy-ai-prompt")
                                .items_center()
                                .gap(px(5.))
                                .px(px(12.))
                                .py(px(6.5))
                                .rounded_xl()
                                .bg(palette.primary_bg)
                                .shadow(palette.button_shadow())
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.primary_fg)
                                .on_click(move |_, _, cx| {
                                    let s = ai_prompt.clone();
                                    let _ = this_copy_ai.update(cx, |w, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(s));
                                        w.set_toast(
                                            ToastKind::Ok,
                                            "已复制统一接入提示词：直接粘贴发给 Codex / Claude / Cursor 等 AI 即可自动配置",
                                        );
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(CatalogIcon::Sparkles, 13., palette.primary_fg))
                                .child("复制给 AI 自动配置"),
                        ),
                ),
        )
        // 卡片 1：安全护栏与额度保护
        .child(
            card_shell()
                .child(section_header(CatalogIcon::ShieldCheck, "额度保护与安全护栏"))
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
                            v_flex()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_primary)
                                        .child("MCP 额度保护止损线"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.text_muted)
                                        .child("任一配额桶剩余低于等于此值时自动停止 MCP 派发，保留主力号余量"),
                                ),
                        )
                        .child(floor_pills),
                )
                .child(
                    h_flex()
                        .id("mcp-toggle-write-mode")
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
                        .on_click(move |_, _, cx| {
                            let _ = this_write_toggle.update(cx, |w, cx| {
                                w.settings.mcp_allow_write_mode = !w.settings.mcp_allow_write_mode;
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
                                        .child("允许 MCP 申请写入/自动执行模式"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.text_muted)
                                        .child("默认每次派发均走只读 plan；关闭此开关将全局锁死只读，拒绝 accept-edits / auto 请求"),
                                ),
                        )
                        .child(toggle_switch(ws.settings.mcp_allow_write_mode, palette)),
                )
                .child(tool_chips),
        )
        // 卡片 2：暴露给 MCP 的账号选择
        .child(
            card_shell()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(section_header(CatalogIcon::Users, "暴露给 MCP 的账号池"))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(8.))
                                .child(expose_mode_pills)
                                .child(
                                    div()
                                        .id("mcp-pick-from-queue")
                                        .px(px(9.))
                                        .py(px(4.5))
                                        .rounded_lg()
                                        .bg(palette.indigo_tint)
                                        .border_1()
                                        .border_color(palette.accent_indigo.opacity(0.35))
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.88))
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.accent_indigo)
                                        .on_click(move |_, _, cx| {
                                            let _ = this_pick_queue.update(cx, |w, cx| {
                                                let q_ids: Vec<String> = w
                                                    .settings
                                                    .auto_switch_order
                                                    .iter()
                                                    .filter(|id| {
                                                        w.accounts.iter().any(|a| {
                                                            &a.id == *id && w.is_account_healthy(a)
                                                        })
                                                    })
                                                    .cloned()
                                                    .collect();
                                                if q_ids.is_empty() {
                                                    w.set_toast(
                                                        ToastKind::Err,
                                                        "当前编排队列为空，请先在「账号 → 编排顺位」中编排主力号",
                                                    );
                                                } else {
                                                    let cnt = q_ids.len();
                                                    w.settings.mcp_expose_mode = "selected".into();
                                                    w.settings.mcp_allowed_accounts = q_ids;
                                                    w.send_cmd(BackendCmd::SaveSettings(
                                                        w.settings.clone(),
                                                    ));
                                                    w.set_toast(
                                                        ToastKind::Ok,
                                                        format!(
                                                            "已同步仅暴露编排队列中的 {cnt} 个主力号给 MCP"
                                                        ),
                                                    );
                                                }
                                                cx.notify();
                                            });
                                        })
                                        .child("仅选编排主力"),
                                )
                                .child(
                                    div()
                                        .id("mcp-pick-all")
                                        .px(px(8.))
                                        .py(px(4.5))
                                        .rounded_lg()
                                        .bg(palette.card_solid_bg)
                                        .border_1()
                                        .border_color(palette.border)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(palette.subtle_bg))
                                        .text_size(px(11.))
                                        .text_color(palette.text_secondary)
                                        .on_click(move |_, _, cx| {
                                            let _ = this_pick_all.update(cx, |w, cx| {
                                                let all_ids: Vec<String> = w
                                                    .accounts
                                                    .iter()
                                                    .filter(|a| w.is_account_healthy(a))
                                                    .map(|a| a.id.clone())
                                                    .collect();
                                                if all_ids.is_empty() {
                                                    w.set_toast(
                                                        crate::ui::workspace::ToastKind::Err,
                                                        "当前暂无健康可用账号可供勾选",
                                                    );
                                                    cx.notify();
                                                    return;
                                                }
                                                w.settings.mcp_expose_mode = "selected".into();
                                                w.settings.mcp_allowed_accounts = all_ids;
                                                w.send_cmd(BackendCmd::SaveSettings(
                                                    w.settings.clone(),
                                                ));
                                                cx.notify();
                                            });
                                        })
                                        .child("全选"),
                                )
                                .when(is_selected_mode, |el| {
                                    let clear_armed = ws.is_confirm_armed("mcp-clear-whitelist");
                                    el.child(
                                        div()
                                            .id("mcp-pick-clear")
                                            .px(px(8.))
                                            .py(px(4.5))
                                            .rounded_lg()
                                            .bg(if clear_armed {
                                                palette.err_tint
                                            } else {
                                                palette.card_solid_bg
                                            })
                                            .border_1()
                                            .border_color(if clear_armed {
                                                palette.status_err
                                            } else {
                                                palette.border
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(palette.status_err))
                                            .text_size(px(11.))
                                            .text_color(if clear_armed {
                                                palette.status_err
                                            } else {
                                                palette.text_muted
                                            })
                                            .on_click(move |_, _, cx| {
                                                let _ = this_pick_clear.update(cx, |w, cx| {
                                                    if w.arm_or_confirm(
                                                        "mcp-clear-whitelist",
                                                        "5 秒内再次点击确认清空 MCP 暴露白名单",
                                                        cx,
                                                    ) {
                                                        w.settings.mcp_expose_mode =
                                                            "selected".into();
                                                        w.settings.mcp_allowed_accounts.clear();
                                                        w.send_cmd(BackendCmd::SaveSettings(
                                                            w.settings.clone(),
                                                        ));
                                                        cx.notify();
                                                    }
                                                });
                                            })
                                            .child(if clear_armed { "确认清空?" } else { "清空" }),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(palette.text_muted)
                        .child("点击下方任意账号卡片即可精细勾选/取消暴露给 MCP（未勾选的账号将被 MCP 引擎硬拦截，绝不被第三方 Agent 调用）。"),
                )
                .child(account_grid),
        )
        // 卡片 3：统一接入配置（内置一键写入 + 通用片段 / AI 自动配置）
        .child(
            card_shell()
                .child(section_header(CatalogIcon::Cpu, "统一接入配置（支持任意 MCP 客户端）"))
                .child(client_row(
                    "ag",
                    "antigravity",
                    "Antigravity IDE / CLI",
                    ws.mcp_config.antigravity_config_path.clone(),
                    ws.mcp_config.antigravity_installed,
                ))
                .child(client_row(
                    "cc",
                    "claude",
                    "Claude Code",
                    ws.mcp_config.claude_config_path.clone(),
                    ws.mcp_config.claude_installed,
                ))
                .child(client_row(
                    "codex",
                    "codex",
                    "OpenAI Codex CLI",
                    ws.mcp_config.codex_config_path.clone(),
                    ws.mcp_config.codex_installed,
                ))
                .child(
                    v_flex()
                        .w_full()
                        .pt(px(6.))
                        .gap(px(8.))
                        .border_t_1()
                        .border_color(palette.divider)
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .child(preview_pills)
                                .child(
                                    h_flex()
                                        .id("mcp-copy-active-snippet")
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap(px(5.))
                                        .px(px(10.))
                                        .py(px(5.))
                                        .rounded_lg()
                                        .bg(palette.indigo_tint)
                                        .border_1()
                                        .border_color(palette.accent_indigo.opacity(0.38))
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.88))
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.accent_indigo)
                                        .on_click(move |_, _, cx| {
                                            let txt = active_preview_copy.clone();
                                            let _ = this_copy_active.update(cx, |w, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    txt,
                                                ));
                                                w.set_toast(
                                                    ToastKind::Ok,
                                                    format!("已{active_preview_copy_label}"),
                                                );
                                                cx.notify();
                                            });
                                        })
                                        .child(lucide_icon(
                                            CatalogIcon::Copy,
                                            12.,
                                            palette.accent_indigo,
                                        ))
                                        .child(active_preview_copy_label),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .p(px(12.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .text_size(px(11.))
                                .text_color(palette.text_secondary)
                                .child(active_preview_text),
                        ),
                ),
        )
}
