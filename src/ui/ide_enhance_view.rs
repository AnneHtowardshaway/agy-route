use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::powertools_bundle::PLUGIN_VERSION;
use crate::daemon::BackendCmd;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{status_dot, toggle_switch};
use crate::ui::workspace::Workspace;

pub fn render(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let this_save = this.clone();
    let this_launch = this.clone();
    let this_takeover = this.clone();
    let this_detect_top = this.clone();
    let this_detect_ag = this.clone();
    let this_pick_ag = this.clone();
    let this_enhance = this.clone();
    let this_i18n = this.clone();
    let this_compact = this.clone();
    let this_auto_sw = this.clone();
    let this_fallback_pool = this.clone();
    let this_open_order = this.clone();
    let this_shortcut = this.clone();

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

    let unmanaged_running = ws.ide_runtime.running && !ws.ide_runtime.managed;
    let host_active = ws.settings.ide_enhance_enabled && ws.ide_runtime.cdp_ready;

    let ide_state_label = if ws.ide_runtime.running {
        if ws.ide_runtime.managed {
            format!(
                "Antigravity 已托管 · :{}",
                ws.ide_runtime.managed_port.unwrap_or(ws.ide_router.port)
            )
        } else {
            format!("未接管实例（{} 进程）", ws.ide_runtime.running_pids.len())
        }
    } else {
        "Antigravity 未运行".into()
    };
    let ide_state_color = if ws.ide_runtime.running && ws.ide_runtime.managed {
        palette.status_ok
    } else if unmanaged_running {
        palette.status_warn
    } else {
        palette.text_faint
    };

    let cdp_label = if !ws.settings.ide_enhance_enabled {
        "原生注入已关闭".to_string()
    } else if ws.ide_runtime.cdp_ready {
        format!("CDP 宿主在线 · v{PLUGIN_VERSION}")
    } else {
        format!("CDP 宿主待命 · v{PLUGIN_VERSION}")
    };
    let cdp_color = if host_active {
        palette.status_ok
    } else if ws.settings.ide_enhance_enabled {
        palette.accent_indigo
    } else {
        palette.text_faint
    };

    let quota_group_options: [(&str, &str); 4] = [
        ("any", "任意分组"),
        ("active", "当前模型"),
        ("gemini", "仅 Gemini"),
        ("claude", "仅 Claude/GPT"),
    ];
    let mut group_pills = h_flex()
        .p(px(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(px(2.));
    for (idx, (val, label)) in quota_group_options.iter().enumerate() {
        let active = ws.settings.auto_switch_quota_group == *val;
        let this_pick = this.clone();
        let next_val = (*val).to_string();
        group_pills = group_pills.child(
            div()
                .id(("auto-switch-group-pill", idx))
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
                        w.settings.auto_switch_quota_group = v;
                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                        cx.notify();
                    });
                })
                .child(*label),
        );
    }

    // 执行模式分段胶囊：全自动倒计时 | 仅提醒不重启
    let mode_options = [("auto", "自动倒计时"), ("notify", "仅提醒不重启")];
    let mut mode_pills = h_flex()
        .p(px(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(px(2.));
    for (idx, (val, label)) in mode_options.iter().enumerate() {
        let active = ws.settings.auto_switch_mode.eq_ignore_ascii_case(val);
        let this_pick = this.clone();
        let next_val = (*val).to_string();
        mode_pills = mode_pills.child(
            div()
                .id(("auto-switch-mode-pill", idx))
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
                        w.settings.auto_switch_mode = v;
                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                        cx.notify();
                    });
                })
                .child(*label),
        );
    }

    // 触发阈值分段胶囊：0% 耗尽 / 5% / 10% / 15% / 20%
    let trigger_options: &[(i32, &str)] = &[
        (0, "0% 耗尽"),
        (5, "≤ 5%"),
        (10, "≤ 10%"),
        (15, "≤ 15%"),
        (20, "≤ 20%"),
    ];
    let mut trigger_pills = h_flex()
        .p(px(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(px(2.));
    for (idx, (val, label)) in trigger_options.iter().enumerate() {
        let active = ws.settings.auto_switch_trigger_pct == *val;
        let this_pick = this.clone();
        let next_val = *val;
        trigger_pills = trigger_pills.child(
            div()
                .id(("auto-switch-trigger-pill", idx))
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
                        w.settings.auto_switch_trigger_pct = next_val;
                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                        cx.notify();
                    });
                })
                .child(*label),
        );
    }

    // 全部 Agent 结束后的连续空闲缓冲秒数
    let grace_options: &[(u64, &str)] = &[(3, "3s"), (5, "5s"), (10, "10s"), (15, "15s")];
    let mut grace_pills = h_flex()
        .p(px(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(px(2.));
    for (idx, (val, label)) in grace_options.iter().enumerate() {
        let active = ws.settings.auto_switch_idle_grace_secs == *val;
        let this_pick = this.clone();
        let next_val = *val;
        grace_pills = grace_pills.child(
            div()
                .id(("auto-switch-grace-pill", idx))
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
                        w.settings.auto_switch_idle_grace_secs = next_val;
                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                        cx.notify();
                    });
                })
                .child(*label),
        );
    }

    // 当前已编排顺位摘要（完整编排统一在「编排顺位」双层点选弹窗中完成）
    let ordered_ids: Vec<String> = ws
        .settings
        .auto_switch_order
        .iter()
        .filter(|id| ws.accounts.iter().any(|a| &a.id == *id))
        .cloned()
        .collect();
    let ordered_len = ordered_ids.len();
    let order_preview = if ordered_ids.is_empty() {
        "未自定义编排，当前按智能评分挑选健康账号".to_string()
    } else {
        let head: Vec<String> = ordered_ids
            .iter()
            .take(3)
            .enumerate()
            .filter_map(|(i, id)| {
                ws.accounts
                    .iter()
                    .find(|a| &a.id == id)
                    .map(|a| format!("#{} {}", i + 1, ws.display_short_label(&a.cli_alias, &a.email)))
            })
            .collect();
        if ordered_len > 3 {
            format!("{} … 等 {ordered_len} 个", head.join(" → "))
        } else {
            head.join(" → ")
        }
    };

    v_flex()
        .id("ide-enhance-scroll")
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
                .justify_between()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.text_primary)
                        .child("前端注入"),
                )
                .child(
                    h_flex()
                        .id("btn-ide-enhance-save")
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
                        .child("保存配置"),
                ),
        )
        // 顶部实时状态条
        .child(
            h_flex()
                .w_full()
                .px(px(16.))
                .py(px(11.))
                .gap(px(14.))
                .rounded_2xl()
                .bg(palette.card_bg)
                .border_1()
                .border_color(if unmanaged_running {
                    palette.status_warn
                } else {
                    palette.border
                })
                .shadow(palette.card_shadow(false))
                .items_center()
                .justify_between()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .items_center()
                        .gap(px(18.))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(7.))
                                .child(status_dot(cdp_color, host_active, 7.5))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.text_primary)
                                        .child(cdp_label),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(7.))
                                .child(status_dot(
                                    ide_state_color,
                                    ws.ide_runtime.running,
                                    7.5,
                                ))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(palette.text_secondary)
                                        .child(ide_state_label),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .id("btn-ide-enhance-redetect")
                                .px(px(10.))
                                .py(px(6.))
                                .rounded_lg()
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.card_solid_bg))
                                .text_size(px(11.5))
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    let _ = this_detect_top.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::DetectEnvironment);
                                    });
                                })
                                .child("刷新"),
                        )
                        .when(unmanaged_running, |el| {
                            el.child(
                                div()
                                    .id("btn-ide-enhance-takeover")
                                    .px(px(11.))
                                    .py(px(6.))
                                    .rounded_lg()
                                    .bg(palette.warn_tint)
                                    .border_1()
                                    .border_color(palette.status_warn)
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.status_warn)
                                    .on_click(move |_, _, cx| {
                                        let _ = this_takeover.update(cx, |w, _| {
                                            w.send_cmd(BackendCmd::TakeoverRunningIde);
                                        });
                                    })
                                    .child("接管运行中 Antigravity"),
                            )
                        })
                        .when(!unmanaged_running, |el| {
                            el.child(
                                h_flex()
                                    .id("btn-ide-enhance-launch")
                                    .items_center()
                                    .gap(px(5.))
                                    .px(px(11.))
                                    .py(px(6.))
                                    .rounded_lg()
                                    .bg(palette.indigo_tint)
                                    .border_1()
                                    .border_color(palette.border)
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.accent_indigo)
                                    .on_click(move |_, _, cx| {
                                        let _ = this_launch.update(cx, |w, _| {
                                            w.send_cmd(BackendCmd::LaunchIdeWithActiveRoute);
                                        });
                                    })
                                    .child(lucide_icon(
                                        CatalogIcon::Rocket,
                                        12.,
                                        palette.accent_indigo,
                                    ))
                                    .child("独立路由启动 Antigravity"),
                            )
                        }),
                ),
        )
        // 卡片 1：原生界面注入
        .child(
            card_shell()
                .child(section_header(CatalogIcon::Sparkles, "原生界面"))
                .child(
                    setting_row_base("toggle-ide-enhance")
                        .on_click(move |_, _, cx| {
                            let _ = this_enhance.update(cx, |w, cx| {
                                w.settings.ide_enhance_enabled = !w.settings.ide_enhance_enabled;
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
                                        .child("启用原生增强"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.text_muted)
                                        .child("自动附着 Antigravity 窗口，关闭即卸载"),
                                ),
                        )
                        .child(toggle_switch(ws.settings.ide_enhance_enabled, palette)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(10.))
                        .child(
                            div().flex_1().child(
                                setting_row_base("toggle-ide-i18n")
                                    .on_click(move |_, _, cx| {
                                        let _ = this_i18n.update(cx, |w, cx| {
                                            w.settings.ide_i18n_enabled =
                                                !w.settings.ide_i18n_enabled;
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
                                                    .child("中文汉化"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(palette.text_muted)
                                                    .child("保护代码区与输入框"),
                                            ),
                                    )
                                    .child(toggle_switch(ws.settings.ide_i18n_enabled, palette)),
                            ),
                        )
                        .child(
                            div().flex_1().child(
                                setting_row_base("toggle-ide-compact")
                                    .on_click(move |_, _, cx| {
                                        let _ = this_compact.update(cx, |w, cx| {
                                            w.settings.ide_compact_enabled =
                                                !w.settings.ide_compact_enabled;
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
                                                    .child("紧凑排版"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(palette.text_muted)
                                                    .child("优化布局密度与字体渲染"),
                                            ),
                                    )
                                    .child(toggle_switch(ws.settings.ide_compact_enabled, palette)),
                            ),
                        ),
                ),
        )
        // 卡片 2：自动接力与常用账号编排
        .child(
            card_shell()
                .child(section_header(CatalogIcon::RefreshCw, "自动接力与常用账号编排"))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(12.))
                        .items_center()
                        .child(
                            div().flex_1().child(
                                setting_row_base("toggle-auto-switch")
                                    .on_click(move |_, _, cx| {
                                        let _ = this_auto_sw.update(cx, |w, cx| {
                                            w.settings.auto_switch_enabled =
                                                !w.settings.auto_switch_enabled;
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
                                                    .child("低余量自动接力（Agent 工作中严禁打断）"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(palette.text_muted)
                                                    .child("前端 + SQLite 双重判忙，仅在全部对话与子 Agent 空闲后切换"),
                                            ),
                                    )
                                    .child(toggle_switch(ws.settings.auto_switch_enabled, palette)),
                            ),
                        )
                        .child(
                            h_flex()
                                .px(px(12.))
                                .py(px(8.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .items_center()
                                .gap(px(10.))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .child("执行模式"),
                                )
                                .child(mode_pills),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .px(px(12.))
                        .py(px(9.))
                        .rounded_xl()
                        .bg(palette.muted_surface_bg)
                        .border_1()
                        .border_color(palette.border)
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            v_flex()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_primary)
                                        .child("触发阈值"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.text_muted)
                                        .child("当前账号任一受监控桶低于等于此百分比时触发"),
                                ),
                        )
                        .child(trigger_pills),
                )
                .child(
                    h_flex()
                        .w_full()
                        .px(px(12.))
                        .py(px(9.))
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
                                .child("监控分组"),
                        )
                        .child(group_pills),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(12.))
                        .items_end()
                        .child(
                            h_flex()
                                .flex_1()
                                .px(px(12.))
                                .py(px(9.))
                                .rounded_xl()
                                .bg(palette.muted_surface_bg)
                                .border_1()
                                .border_color(palette.border)
                                .items_center()
                                .justify_between()
                                .gap(px(10.))
                                .child(
                                    v_flex()
                                        .gap(px(1.))
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child("空闲缓冲"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(palette.text_muted)
                                                .child("防工具调用间隙误判"),
                                        ),
                                )
                                .child(grace_pills),
                        )
                        .child(
                            div().flex_1().child(
                                setting_row_base("toggle-auto-fallback-pool")
                                    .on_click(move |_, _, cx| {
                                        let _ = this_fallback_pool.update(cx, |w, cx| {
                                            w.settings.auto_switch_fallback_pool =
                                                !w.settings.auto_switch_fallback_pool;
                                            w.send_cmd(BackendCmd::SaveSettings(
                                                w.settings.clone(),
                                            ));
                                            cx.notify();
                                        });
                                    })
                                    .child(
                                        v_flex()
                                            .gap(px(1.))
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(palette.text_primary)
                                                    .child("队列耗尽回退池内号"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(palette.text_muted)
                                                    .child("关闭则严格仅限下方编排队列"),
                                            ),
                                    )
                                    .child(toggle_switch(
                                        ws.settings.auto_switch_fallback_pool,
                                        palette,
                                    )),
                            ),
                        )
                        .child(div().w(px(150.)).child(field(
                            "换号冷却（秒）",
                            Input::new(&ws.settings_form.auto_switch_cooldown_secs),
                        ))),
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
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .gap(px(2.))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_primary)
                                                .child("常用账号顺位编排"),
                                        )
                                        .child(
                                            div()
                                                .px(px(7.))
                                                .py(px(1.5))
                                                .rounded_full()
                                                .bg(if ordered_len > 0 {
                                                    palette.indigo_tint
                                                } else {
                                                    palette.subtle_bg
                                                })
                                                .text_size(px(10.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(if ordered_len > 0 {
                                                    palette.accent_indigo
                                                } else {
                                                    palette.text_muted
                                                })
                                                .child(if ordered_len > 0 {
                                                    format!("已排 {ordered_len} 个")
                                                } else {
                                                    "智能评分".to_string()
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.text_muted)
                                        .truncate()
                                        .child(order_preview),
                                ),
                        )
                        .child(
                            h_flex()
                                .id("enhance-open-relay-order")
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(5.))
                                .px(px(12.))
                                .py(px(6.5))
                                .rounded_xl()
                                .bg(palette.indigo_tint)
                                .border_1()
                                .border_color(palette.accent_indigo.opacity(0.38))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.88))
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.accent_indigo)
                                .on_click(move |_, window, cx| {
                                    let _ = this_open_order.update(cx, |w, cx| {
                                        w.open_relay_order_modal(window, cx);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::ListOrdered,
                                    13.,
                                    palette.accent_indigo,
                                ))
                                .child("编辑顺位编排"),
                        ),
                ),
        )
        // 卡片 3：客户端与启动器
        .child(
            card_shell()
                .child(section_header(CatalogIcon::Monitor, "客户端与启动器"))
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
                                            if ws.detected_antigravity.path.is_some() {
                                                palette.status_ok
                                            } else {
                                                palette.status_err
                                            },
                                            ws.detected_antigravity.path.is_some(),
                                            7.,
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child(if ws.detected_antigravity.path.is_some() {
                                                    format!(
                                                        "Antigravity{}{}",
                                                        ws.detected_antigravity
                                                            .version
                                                            .as_deref()
                                                            .map(|v| format!(" v{v}"))
                                                            .unwrap_or_default(),
                                                        ws.detected_antigravity
                                                            .source
                                                            .as_deref()
                                                            .map(|s| format!(" · {s}"))
                                                            .unwrap_or_default(),
                                                    )
                                                } else {
                                                    "未检测到 Antigravity".into()
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.text_muted)
                                        .truncate()
                                        .child(
                                            ws.detected_antigravity
                                                .path
                                                .as_ref()
                                                .map(|p| p.display().to_string())
                                                .unwrap_or_else(|| "点击右侧「浏览…」手动指定".into()),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .id("btn-redetect-antigravity")
                                        .px(px(10.))
                                        .py(px(6.))
                                        .rounded_lg()
                                        .bg(palette.subtle_bg)
                                        .border_1()
                                        .border_color(palette.border)
                                        .cursor_pointer()
                                        .text_size(px(11.5))
                                        .text_color(palette.text_secondary)
                                        .on_click(move |_, _, cx| {
                                            let _ = this_detect_ag.update(cx, |w, _| {
                                                w.send_cmd(BackendCmd::DetectEnvironment);
                                            });
                                        })
                                        .child("探测"),
                                )
                                .child(
                                    div()
                                        .id("btn-browse-antigravity")
                                        .px(px(10.))
                                        .py(px(6.))
                                        .rounded_lg()
                                        .bg(palette.brand_gradient())
                                        .cursor_pointer()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.primary_fg)
                                        .on_click(move |_, _, cx| {
                                            let _ = this_pick_ag.update(cx, |w, _| {
                                                w.send_cmd(BackendCmd::PickExecutablePath {
                                                    target: "antigravity".into(),
                                                });
                                            });
                                        })
                                        .child("浏览…"),
                                ),
                        ),
                )
                .child(
                    setting_row_base("btn-ide-shortcut")
                        .on_click(move |_, _, cx| {
                            let _ = this_shortcut.update(cx, |w, _| {
                                if w.ide_shortcut_installed {
                                    w.send_cmd(BackendCmd::RemoveIdeShortcut);
                                } else {
                                    w.send_cmd(BackendCmd::InstallIdeShortcut);
                                }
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
                                        .child("Antigravity 启动器"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.text_muted)
                                        .child(if cfg!(target_os = "macos") {
                                            "桌面与 ~/Applications 直启入口"
                                        } else {
                                            "桌面与开始菜单直启入口"
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px(px(10.))
                                .py(px(4.))
                                .rounded_lg()
                                .bg(if ws.ide_shortcut_installed {
                                    palette.ok_tint
                                } else {
                                    palette.indigo_tint
                                })
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if ws.ide_shortcut_installed {
                                    palette.status_ok
                                } else {
                                    palette.accent_indigo
                                })
                                .child(if ws.ide_shortcut_installed {
                                    "已安装 · 移除"
                                } else {
                                    "安装快捷方式"
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(12.))
                        .child(div().flex_1().child(field(
                            "Antigravity 桌面端路径",
                            Input::new(&ws.settings_form.antigravity_classic_executable),
                        )))
                        .child(div().flex_1().child(field(
                            "Antigravity IDE 路径（可选）",
                            Input::new(&ws.settings_form.antigravity_ide_executable),
                        ))),
                ),
        )
}
