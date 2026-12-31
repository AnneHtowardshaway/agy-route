//! 「协议接入 → MCP」子页（与 ACP 保持完全一致的极简 3 卡片无废话设计）：
//! 1. MCP 服务：复用「账号」页健康顺位预览（可直达编排），旧白名单配置提供一键切回统一编排；
//! 2. 安全护栏：额度止损线（与 ACP 档位一致）+ 允许写入模式开关；
//! 3. 客户端接入：Antigravity / Claude Code / OpenAI Codex 一键写入（保留旧版 agy-switch 升级态）+ 底部片段预览。

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::mcp_runner::account_min_effective_quota_pct;
use crate::core::models::AccountRecord;
use crate::daemon::BackendCmd;
use crate::ui::layout::zpx;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{pill_track, section_card, section_title, status_dot, toggle_switch};
use crate::ui::workspace::{NavTab, ToastKind, Workspace};

pub fn render(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let now = chrono::Utc::now().timestamp();
    let floor_pct = ws.settings.mcp_quota_floor_pct.clamp(0, 80);
    let allow_write = ws.settings.mcp_allow_write_mode;
    let is_legacy_whitelist = ws.settings.mcp_expose_mode.eq_ignore_ascii_case("selected");

    // 1. 严格复用「账号」页全局健康状态与 auto_switch_order 顺位
    let mut healthy_accounts: Vec<&AccountRecord> = ws
        .accounts
        .iter()
        .filter(|a| ws.is_account_healthy(a))
        .collect();
    healthy_accounts.sort_by(|a, b| {
        let key = |acc: &AccountRecord| {
            let qpos = ws
                .settings
                .auto_switch_order
                .iter()
                .position(|id| id == &acc.id)
                .unwrap_or(usize::MAX);
            let tier_r: u8 = match acc.tier_label() {
                "ULTRA" => 0,
                "PRO" => 1,
                "FREE" => 2,
                _ => 3,
            };
            (qpos, tier_r, acc.email.to_ascii_lowercase())
        };
        key(a).cmp(&key(b))
    });

    let total_healthy = healthy_accounts.len();
    let exposed_accounts: Vec<&AccountRecord> = if is_legacy_whitelist {
        healthy_accounts
            .iter()
            .copied()
            .filter(|a| ws.settings.mcp_allowed_accounts.iter().any(|id| id == &a.id))
            .collect()
    } else {
        healthy_accounts.clone()
    };
    let exposed_count = exposed_accounts.len();
    let protected_count = exposed_accounts
        .iter()
        .filter(|a| {
            floor_pct > 0
                && account_min_effective_quota_pct(a, now).is_some_and(|p| p <= floor_pct)
        })
        .count();

    let order_expanded = ws.mcp_order_expanded;

    // 2. 当前首选账号（与 ACP 视觉完全一致：仅突出显示当前号 + 完整顺序展开 + 跳转编排）
    let current_pick: Option<(usize, &AccountRecord, Option<i32>, bool)> = exposed_accounts
        .iter()
        .enumerate()
        .map(|(idx, acc)| {
            let min_pct = account_min_effective_quota_pct(acc, now);
            let below_floor = floor_pct > 0 && min_pct.is_some_and(|p| p <= floor_pct);
            (idx, *acc, min_pct, below_floor)
        })
        .find(|(_, _, _, below)| !*below)
        .or_else(|| {
            exposed_accounts.first().map(|acc| {
                let min_pct = account_min_effective_quota_pct(acc, now);
                let below_floor = floor_pct > 0 && min_pct.is_some_and(|p| p <= floor_pct);
                (0, *acc, min_pct, below_floor)
            })
        });

    let current_pick_idx = current_pick.map(|(i, _, _, _)| i);
    let current_account_view = if let Some((idx, acc, min_pct, below_floor)) = current_pick {
        let display_name = if acc.cli_alias.trim().is_empty() {
            ws.display_email(&acc.email)
        } else {
            format!(
                "{} · {}",
                acc.cli_alias.trim(),
                ws.display_email(&acc.email)
            )
        };
        let pct_label = min_pct.map(|p| format!("{p}%")).unwrap_or_else(|| "--".into());
        h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(zpx(8.))
            .child(
                h_flex()
                    .min_w_0()
                    .items_center()
                    .gap(zpx(6.))
                    .px(zpx(9.))
                    .py(zpx(3.5))
                    .rounded_lg()
                    .bg(if below_floor {
                        palette.warn_tint
                    } else {
                        palette.subtle_bg
                    })
                    .border_1()
                    .border_color(if below_floor {
                        palette.status_warn.opacity(0.45)
                    } else {
                        palette.border
                    })
                    .child(status_dot(
                        if below_floor {
                            palette.status_warn
                        } else {
                            palette.status_ok
                        },
                        !below_floor,
                        6.,
                    ))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(zpx(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_muted)
                            .child(format!("#{}", idx + 1)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(zpx(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(display_name),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(zpx(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if below_floor {
                                palette.status_warn
                            } else {
                                palette.text_secondary
                            })
                            .child(pct_label),
                    ),
            )
            .when(exposed_count > 1, |el| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_size(zpx(11.))
                        .text_color(palette.text_muted)
                        .child(format!("共 {exposed_count} 号")),
                )
            })
    } else {
        h_flex().flex_1().min_w_0().items_center().child(
            div()
                .text_size(zpx(11.5))
                .text_color(palette.text_muted)
                .child("暂无可用健康账号"),
        )
    };

    let mut full_order_list = v_flex()
        .id("mcp-full-order-scroll")
        .w_full()
        .max_h(zpx(220.))
        .overflow_y_scroll()
        .gap(zpx(4.))
        .pt(zpx(8.))
        .border_t_1()
        .border_color(palette.divider);
    if order_expanded {
        for (idx, acc) in exposed_accounts.iter().enumerate() {
            let min_pct = account_min_effective_quota_pct(acc, now);
            let below_floor = floor_pct > 0 && min_pct.is_some_and(|p| p <= floor_pct);
            let is_current = current_pick_idx == Some(idx);
            let pct_label = min_pct.map(|p| format!("{p}%")).unwrap_or_else(|| "--".into());
            let label = if acc.cli_alias.trim().is_empty() {
                ws.display_email(&acc.email)
            } else {
                format!(
                    "{} · {}",
                    acc.cli_alias.trim(),
                    ws.display_email(&acc.email)
                )
            };
            full_order_list = full_order_list.child(
                h_flex()
                    .w_full()
                    .px(zpx(10.))
                    .py(zpx(5.5))
                    .rounded_lg()
                    .bg(if is_current {
                        palette.card_solid_bg
                    } else {
                        palette.subtle_bg
                    })
                    .border_1()
                    .border_color(if is_current {
                        palette.border_strong
                    } else {
                        palette.border
                    })
                    .items_center()
                    .justify_between()
                    .gap(zpx(8.))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(zpx(7.))
                            .child(status_dot(
                                if below_floor {
                                    palette.status_warn
                                } else if is_current {
                                    palette.status_ok
                                } else {
                                    palette.text_faint
                                },
                                is_current && !below_floor,
                                5.5,
                            ))
                            .child(
                                div()
                                    .w(zpx(28.))
                                    .flex_shrink_0()
                                    .text_size(zpx(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_muted)
                                    .child(format!("#{}", idx + 1)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(zpx(11.5))
                                    .font_weight(if is_current {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(palette.text_primary)
                                    .child(label),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(zpx(6.))
                            .when(is_current, |el| {
                                el.child(
                                    div()
                                        .px(zpx(6.))
                                        .py(zpx(1.5))
                                        .rounded_md()
                                        .bg(palette.ok_tint)
                                        .text_size(zpx(10.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.status_ok)
                                        .child("当前"),
                                )
                            })
                            .when(below_floor, |el| {
                                el.child(
                                    div()
                                        .px(zpx(6.))
                                        .py(zpx(1.5))
                                        .rounded_md()
                                        .bg(palette.warn_tint)
                                        .text_size(zpx(10.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.status_warn)
                                        .child("触达止损"),
                                )
                            })
                            .child(
                                div()
                                    .px(zpx(5.5))
                                    .py(zpx(1.5))
                                    .rounded_md()
                                    .bg(palette.subtle_bg)
                                    .text_size(zpx(10.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text_muted)
                                    .child(acc.tier_label().to_string()),
                            )
                            .child(
                                div()
                                    .w(zpx(34.))
                                    .text_right()
                                    .text_size(zpx(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if below_floor {
                                        palette.status_warn
                                    } else {
                                        palette.text_secondary
                                    })
                                    .child(pct_label),
                            ),
                    ),
            );
        }
    }

    // 3. 额度止损线分段胶囊（与 ACP 档位与样式完全统一）
    let floor_opts: &[(i32, &str)] = &[
        (0, "关闭"),
        (10, "10%"),
        (15, "15%"),
        (20, "20%"),
        (30, "30%"),
    ];
    let mut floor_pills = pill_track(palette);
    for (idx, (val, label)) in floor_opts.iter().enumerate() {
        let active = floor_pct == *val;
        let this_f = this.clone();
        let next_v = *val;
        floor_pills = floor_pills.child(
            div()
                .id(("mcp-floor-pill", idx))
                .px(zpx(9.))
                .py(zpx(4.))
                .rounded_md()
                .bg(if active {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
                })
                .cursor_pointer()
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
                        let mut next = w.settings.clone();
                        next.mcp_quota_floor_pct = next_v;
                        w.settings = next.clone();
                        w.send_cmd(BackendCmd::SaveSettings(next));
                        cx.notify();
                    });
                })
                .child(*label),
        );
    }

    // 4. 客户端接入行（保留旧版 agy-switch 橙色一键升级态）
    let client_row = |id_prefix: &'static str,
                      target_key: &'static str,
                      title: &'static str,
                      path_str: String,
                      installed: bool,
                      command: Option<String>| {
        let this_in = this.clone();
        let this_rm = this.clone();
        let legacy_upgrade = !installed && command.is_some();
        let subtitle = if legacy_upgrade {
            format!("{}  ·  {}", path_str, command.unwrap_or_default())
        } else {
            path_str
        };
        h_flex()
            .w_full()
            .px(zpx(12.))
            .py(zpx(9.))
            .rounded_xl()
            .bg(if legacy_upgrade {
                palette.warn_tint
            } else {
                palette.subtle_bg
            })
            .border_1()
            .border_color(if installed {
                palette.status_ok.opacity(0.35)
            } else if legacy_upgrade {
                palette.status_warn.opacity(0.55)
            } else {
                palette.border
            })
            .items_center()
            .justify_between()
            .gap(zpx(12.))
            .child(
                h_flex()
                    .min_w_0()
                    .flex_1()
                    .items_center()
                    .gap(zpx(9.))
                    .child(status_dot(
                        if installed {
                            palette.status_ok
                        } else if legacy_upgrade {
                            palette.status_warn
                        } else {
                            palette.text_faint
                        },
                        installed || legacy_upgrade,
                        7.,
                    ))
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap(zpx(1.5))
                            .child(
                                div()
                                    .text_size(zpx(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_primary)
                                    .child(if installed {
                                        format!("{title} · 已接入")
                                    } else if legacy_upgrade {
                                        format!("{title} · 检测到旧版 agy-switch")
                                    } else {
                                        title.to_string()
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(zpx(10.5))
                                    .text_color(if legacy_upgrade {
                                        palette.status_warn
                                    } else {
                                        palette.text_muted
                                    })
                                    .truncate()
                                    .child(subtitle),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(zpx(6.))
                    .child(
                        div()
                            .id(SharedString::from(format!("mcp-install-{id_prefix}")))
                            .px(zpx(10.))
                            .py(zpx(5.))
                            .rounded_lg()
                            .bg(if legacy_upgrade {
                                palette.status_warn.opacity(0.16)
                            } else {
                                palette.indigo_tint
                            })
                            .border_1()
                            .border_color(if legacy_upgrade {
                                palette.status_warn.opacity(0.55)
                            } else {
                                palette.accent_indigo.opacity(0.38)
                            })
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.88))
                            .text_size(zpx(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if legacy_upgrade {
                                palette.status_warn
                            } else {
                                palette.accent_indigo
                            })
                            .on_click(move |_, _, cx| {
                                let _ = this_in.update(cx, |w, _| {
                                    w.send_cmd(BackendCmd::InstallMcpClient(
                                        target_key.to_string(),
                                    ));
                                });
                            })
                            .child(if installed {
                                "更新"
                            } else if legacy_upgrade {
                                "一键升级"
                            } else {
                                "写入"
                            }),
                    )
                    .when(installed, |el| {
                        el.child(
                            div()
                                .id(SharedString::from(format!("mcp-remove-{id_prefix}")))
                                .px(zpx(9.))
                                .py(zpx(5.))
                                .rounded_lg()
                                .bg(palette.card_solid_bg)
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.status_err))
                                .text_size(zpx(11.5))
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

    // 5. 底部配置片段 Tab（唯一复制入口，彻底移除页头 3 个重复复制按钮）
    let snippet_tabs = [
        ("通用 JSON", ws.mcp_config.snippet_json.clone()),
        ("Codex TOML", ws.mcp_config.codex_toml_snippet.clone()),
        ("AI 配置词", ws.mcp_config.ai_setup_prompt.clone()),
    ];
    let active_snip_idx = ws.mcp_snippet_tab.min(snippet_tabs.len() - 1);
    let active_snip_text = snippet_tabs[active_snip_idx].1.clone();
    let this_copy_snip = this.clone();

    let mut snip_tab_bar = h_flex().flex_wrap().items_center().gap(zpx(4.));
    for (idx, (label, _)) in snippet_tabs.iter().enumerate() {
        let active = idx == active_snip_idx;
        let this_t = this.clone();
        snip_tab_bar = snip_tab_bar.child(
            div()
                .id(("mcp-snip-tab", idx))
                .px(zpx(9.))
                .py(zpx(4.))
                .rounded_lg()
                .bg(if active {
                    palette.indigo_tint
                } else {
                    palette.subtle_bg
                })
                .cursor_pointer()
                .text_size(zpx(11.))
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
                    let _ = this_t.update(cx, |w, cx| {
                        w.mcp_snippet_tab = idx;
                        cx.notify();
                    });
                })
                .child(*label),
        );
    }

    let this_toggle_order = this.clone();
    let this_go_accounts = this.clone();
    let this_reset_all = this.clone();
    let this_write_toggle = this.clone();

    v_flex()
        .id("mcp-page-scroll")
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .gap(zpx(14.))
        .pr(zpx(4.))
        .pb(zpx(16.))
        // 页头：标题 + 极简状态
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(zpx(12.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(zpx(10.))
                        .child(
                            div()
                                .text_size(zpx(16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.text_primary)
                                .child("MCP"),
                        )
                        .child(
                            div()
                                .px(zpx(8.))
                                .py(zpx(2.))
                                .rounded_full()
                                .bg(palette.indigo_tint)
                                .text_size(zpx(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.accent_indigo)
                                .child(format!("{exposed_count}/{total_healthy} 可用")),
                        )
                        .when(protected_count > 0, |el| {
                            el.child(
                                div()
                                    .px(zpx(8.))
                                    .py(zpx(2.))
                                    .rounded_full()
                                    .bg(palette.warn_tint)
                                    .text_size(zpx(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.status_warn)
                                    .child(format!("{protected_count} 触发止损")),
                            )
                        }),
                ),
        )
        // 卡片 1：MCP 当前账号 + 「完整顺序」展开 + 「跳转编排」
        .child(
            section_card(palette)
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
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child("当前账号"),
                                )
                                .child(current_account_view),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(zpx(6.))
                                .when(!exposed_accounts.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .id("mcp-toggle-full-order")
                                            .px(zpx(9.))
                                            .py(zpx(4.))
                                            .rounded_lg()
                                            .bg(if order_expanded {
                                                palette.card_solid_bg
                                            } else {
                                                palette.subtle_bg
                                            })
                                            .border_1()
                                            .border_color(if order_expanded {
                                                palette.border_strong
                                            } else {
                                                palette.border
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(palette.border_strong))
                                            .text_size(zpx(11.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(if order_expanded {
                                                palette.text_primary
                                            } else {
                                                palette.text_secondary
                                            })
                                            .on_click(move |_, _, cx| {
                                                let _ = this_toggle_order.update(cx, |w, cx| {
                                                    w.mcp_order_expanded = !w.mcp_order_expanded;
                                                    cx.notify();
                                                });
                                            })
                                            .child(if order_expanded {
                                                "收起顺序 ▴"
                                            } else {
                                                "完整顺序 ▾"
                                            }),
                                    )
                                })
                                .child(
                                    div()
                                        .id("mcp-go-accounts")
                                        .px(zpx(9.))
                                        .py(zpx(4.))
                                        .rounded_lg()
                                        .bg(palette.subtle_bg)
                                        .border_1()
                                        .border_color(palette.border)
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(palette.border_strong))
                                        .text_size(zpx(11.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .on_click(move |_, window, cx| {
                                            let _ = this_go_accounts.update(cx, |w, cx| {
                                                w.switch_tab(NavTab::Accounts, window, cx);
                                                w.open_relay_order_modal(window, cx);
                                            });
                                        })
                                        .child("跳转编排 →"),
                                ),
                        ),
                )
                .when(order_expanded && !exposed_accounts.is_empty(), |el| {
                    el.child(full_order_list)
                })
                .when(is_legacy_whitelist, |el| {
                    el.child(
                        h_flex()
                            .w_full()
                            .pt(zpx(8.))
                            .border_t_1()
                            .border_color(palette.divider)
                            .items_center()
                            .justify_between()
                            .gap(zpx(8.))
                            .child(
                                div()
                                    .text_size(zpx(11.5))
                                    .text_color(palette.status_warn)
                                    .child(format!(
                                        "当前沿用旧版白名单（仅暴露 {exposed_count} 个号）"
                                    )),
                            )
                            .child(
                                div()
                                    .id("mcp-reset-follow-accounts")
                                    .px(zpx(9.))
                                    .py(zpx(4.))
                                    .rounded_lg()
                                    .bg(palette.indigo_tint)
                                    .cursor_pointer()
                                    .text_size(zpx(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.accent_indigo)
                                    .on_click(move |_, _, cx| {
                                        let _ = this_reset_all.update(cx, |w, cx| {
                                            let mut next = w.settings.clone();
                                            next.mcp_expose_mode = "all".into();
                                            w.settings = next.clone();
                                            w.send_cmd(BackendCmd::SaveSettings(next));
                                            w.set_toast(ToastKind::Ok, "已切换为跟随账号页编排");
                                            cx.notify();
                                        });
                                    })
                                    .child("切回跟随账号编排"),
                            ),
                    )
                }),
        )
        // 卡片 2：安全护栏（极简 2 行平铺，无套娃框与废话说明）
        .child(
            section_card(palette)
                .child(section_title(CatalogIcon::ShieldCheck, "安全护栏", palette))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(zpx(12.))
                        .child(
                            div()
                                .text_size(zpx(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child("额度止损线"),
                        )
                        .child(floor_pills),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(zpx(12.))
                        .child(
                            div()
                                .text_size(zpx(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child("允许写入模式"),
                        )
                        .child(
                            div()
                                .id("mcp-write-mode-toggle")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_write_toggle.update(cx, |w, cx| {
                                        let mut next = w.settings.clone();
                                        next.mcp_allow_write_mode = !next.mcp_allow_write_mode;
                                        w.settings = next.clone();
                                        w.send_cmd(BackendCmd::SaveSettings(next));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(allow_write, palette)),
                        ),
                ),
        )
        // 卡片 3：客户端接入
        .child(
            section_card(palette)
                .child(section_title(CatalogIcon::Terminal, "客户端接入", palette))
                .child(
                    v_flex()
                        .w_full()
                        .gap(zpx(8.))
                        .child(client_row(
                            "ag",
                            "antigravity",
                            "Antigravity IDE / CLI",
                            ws.mcp_config.antigravity_config_path.clone(),
                            ws.mcp_config.antigravity_installed,
                            ws.mcp_config.antigravity_command.clone(),
                        ))
                        .child(client_row(
                            "cc",
                            "claude",
                            "Claude Code",
                            ws.mcp_config.claude_config_path.clone(),
                            ws.mcp_config.claude_installed,
                            ws.mcp_config.claude_command.clone(),
                        ))
                        .child(client_row(
                            "codex",
                            "codex",
                            "OpenAI Codex CLI",
                            ws.mcp_config.codex_config_path.clone(),
                            ws.mcp_config.codex_installed,
                            ws.mcp_config.codex_command.clone(),
                        )),
                )
                .child(
                    h_flex()
                        .w_full()
                        .pt(zpx(8.))
                        .border_t_1()
                        .border_color(palette.divider)
                        .items_center()
                        .justify_between()
                        .gap(zpx(8.))
                        .child(snip_tab_bar)
                        .child(
                            h_flex()
                                .id("mcp-copy-active-snip")
                                .flex_shrink_0()
                                .items_center()
                                .gap(zpx(5.))
                                .px(zpx(10.))
                                .py(zpx(4.5))
                                .rounded_lg()
                                .bg(palette.card_solid_bg)
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .text_size(zpx(11.))
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    let s = active_snip_text.clone();
                                    let _ = this_copy_snip.update(cx, |w, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(s));
                                        w.set_toast(ToastKind::Ok, "已复制");
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(CatalogIcon::Copy, 11.5, palette.text_muted))
                                .child("复制"),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .p(zpx(11.))
                        .rounded_xl()
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.border)
                        .text_size(zpx(11.))
                        .text_color(palette.text_primary)
                        .child(snippet_tabs[active_snip_idx].1.clone()),
                ),
        )
}
