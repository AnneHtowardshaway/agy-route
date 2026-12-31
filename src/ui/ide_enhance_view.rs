//! 独立主板块「客户端」（内置 `IDE | CLI` 二级切换，与 `网络`、`协议接入` 保持完全一致的极简视觉风格）：
//! - `IDE` 子页：原生界面增强（3 个即时开关）+ Antigravity 客户端探测/路径与桌面托管启动器；
//! - `CLI` 子页：终端启动器（`agyr`）+ CLI 遥测状态栏（`statusLine`）+ `agy.exe` 路径与凭据同步。

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::daemon::BackendCmd;
use crate::ui::layout::zpx;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{section_card, section_title, status_dot, toggle_switch};
use crate::ui::workspace::Workspace;

fn path_field(label: &'static str, input: Input, palette: &Palette) -> impl IntoElement {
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
}

fn action_btn(id: &'static str, label: &'static str, palette: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .px(zpx(10.))
        .py(zpx(5.))
        .rounded_lg()
        .bg(palette.card_solid_bg)
        .border_1()
        .border_color(palette.border)
        .cursor_pointer()
        .hover(|s| s.bg(palette.subtle_bg).border_color(palette.border_strong))
        .text_size(zpx(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.text_primary)
        .child(label)
}

fn save_paths_btn(
    id: &'static str,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let this_save = this.clone();
    h_flex()
        .id(id)
        .items_center()
        .gap(zpx(5.))
        .px(zpx(12.))
        .py(zpx(6.))
        .rounded_xl()
        .bg(palette.primary_bg)
        .shadow(palette.button_shadow())
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .text_size(zpx(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.primary_fg)
        .on_click(move |_, _, cx| {
            let _ = this_save.update(cx, |w, cx| w.submit_settings(cx));
        })
        .child(lucide_icon(CatalogIcon::Check, 12.5, palette.primary_fg))
        .child("保存路径")
}

/// 「客户端 → IDE」子页
pub fn render_ide(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let ag_detected = ws.detected_antigravity.path.as_ref();
    let ag_ok = ag_detected.is_some();
    let ag_path_hint = ag_detected
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "未自动探测到，请手动指定".into());

    let this_enhance = this.clone();
    let this_i18n = this.clone();
    let this_compact = this.clone();
    let this_detect = this.clone();
    let this_browse = this.clone();
    let this_install_shortcut = this.clone();
    let this_remove_shortcut = this.clone();

    v_flex()
        .id("client-ide-scroll")
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .gap(zpx(14.))
        .pr(zpx(4.))
        .pb(zpx(16.))
        // 页头：标题 + 探测状态 + 保存路径按钮
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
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
                                .child("Antigravity IDE"),
                        )
                        .child(
                            div()
                                .px(zpx(8.))
                                .py(zpx(2.))
                                .rounded_full()
                                .bg(if ag_ok {
                                    palette.ok_tint
                                } else {
                                    palette.warn_tint
                                })
                                .text_size(zpx(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if ag_ok {
                                    palette.status_ok
                                } else {
                                    palette.status_warn
                                })
                                .child(if ag_ok { "已就绪" } else { "未探测" }),
                        ),
                )
                .child(save_paths_btn("btn-save-ide-paths", this, palette)),
        )
        // 卡片 1：原生界面增强（3 个即时开关）
        .child(
            section_card(palette)
                .child(section_title(CatalogIcon::Sparkles, "原生界面增强", palette))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(zpx(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child("启用原生界面增强"),
                        )
                        .child(
                            div()
                                .id("toggle-ide-enhance")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_enhance.update(cx, |w, cx| {
                                        w.settings.ide_enhance_enabled =
                                            !w.settings.ide_enhance_enabled;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(ws.settings.ide_enhance_enabled, palette)),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(zpx(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child("中文汉化"),
                        )
                        .child(
                            div()
                                .id("toggle-ide-i18n")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_i18n.update(cx, |w, cx| {
                                        w.settings.ide_i18n_enabled = !w.settings.ide_i18n_enabled;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(ws.settings.ide_i18n_enabled, palette)),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(zpx(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child("紧凑排版"),
                        )
                        .child(
                            div()
                                .id("toggle-ide-compact")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_compact.update(cx, |w, cx| {
                                        w.settings.ide_compact_enabled =
                                            !w.settings.ide_compact_enabled;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(ws.settings.ide_compact_enabled, palette)),
                        ),
                ),
        )
        // 卡片 2：客户端路径与启动器
        .child(
            section_card(palette)
                .child(section_title(CatalogIcon::Monitor, "客户端与启动器", palette))
                .child(
                    h_flex()
                        .w_full()
                        .px(zpx(12.))
                        .py(zpx(9.))
                        .rounded_xl()
                        .bg(palette.subtle_bg)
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
                                            if ag_ok {
                                                palette.status_ok
                                            } else {
                                                palette.status_warn
                                            },
                                            ag_ok,
                                            7.,
                                        ))
                                        .child(
                                            div()
                                                .text_size(zpx(12.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child(if ag_ok {
                                                    "Antigravity 已探测"
                                                } else {
                                                    "未找到 Antigravity"
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(zpx(10.5))
                                        .text_color(palette.text_muted)
                                        .truncate()
                                        .child(ag_path_hint),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(zpx(6.))
                                .child(action_btn("btn-detect-ag-ide", "重新探测", palette).on_click(
                                    move |_, _, cx| {
                                        let _ = this_detect.update(cx, |w, _| {
                                            w.send_cmd(BackendCmd::DetectEnvironment);
                                        });
                                    },
                                ))
                                .child(action_btn("btn-browse-ag-ide", "浏览…", palette).on_click(
                                    move |_, _, cx| {
                                        let _ = this_browse.update(cx, |w, _| {
                                            w.send_cmd(BackendCmd::PickExecutablePath {
                                                target: "antigravity".into(),
                                            });
                                        });
                                    },
                                )),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .px(zpx(12.))
                        .py(zpx(9.))
                        .rounded_xl()
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.border)
                        .items_center()
                        .justify_between()
                        .gap(zpx(10.))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(zpx(7.))
                                .child(status_dot(
                                    if ws.ide_shortcut_installed {
                                        palette.status_ok
                                    } else {
                                        palette.text_faint
                                    },
                                    ws.ide_shortcut_installed,
                                    7.,
                                ))
                                .child(
                                    div()
                                        .text_size(zpx(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.text_primary)
                                        .child(if ws.ide_shortcut_installed {
                                            if cfg!(target_os = "macos") {
                                                "桌面 / 应用程序启动器 · 已安装"
                                            } else {
                                                "桌面托管启动器 · 已安装"
                                            }
                                        } else if cfg!(target_os = "macos") {
                                            "桌面 / 应用程序启动器 · 未安装"
                                        } else {
                                            "桌面托管启动器 · 未安装"
                                        }),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(zpx(6.))
                                .child(
                                    div()
                                        .id("btn-install-ide-shortcut")
                                        .px(zpx(10.))
                                        .py(zpx(5.))
                                        .rounded_lg()
                                        .bg(if ws.ide_shortcut_installed {
                                            palette.card_solid_bg
                                        } else {
                                            palette.primary_bg
                                        })
                                        .border_1()
                                        .border_color(if ws.ide_shortcut_installed {
                                            palette.border
                                        } else {
                                            palette.primary_bg
                                        })
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.9))
                                        .text_size(zpx(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if ws.ide_shortcut_installed {
                                            palette.text_primary
                                        } else {
                                            palette.primary_fg
                                        })
                                        .on_click(move |_, _, cx| {
                                            let _ = this_install_shortcut.update(cx, |w, _| {
                                                w.send_cmd(BackendCmd::InstallIdeShortcut);
                                            });
                                        })
                                        .child(if ws.ide_shortcut_installed {
                                            "刷新"
                                        } else {
                                            "安装"
                                        }),
                                )
                                .when(ws.ide_shortcut_installed, |el| {
                                    el.child(
                                        div()
                                            .id("btn-remove-ide-shortcut")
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
                                                let _ = this_remove_shortcut.update(cx, |w, _| {
                                                    w.send_cmd(BackendCmd::RemoveIdeShortcut);
                                                });
                                            })
                                            .child("移除"),
                                    )
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(zpx(12.))
                        .child(div().flex_1().child(path_field(
                            "Antigravity 桌面端路径",
                            Input::new(&ws.settings_form.antigravity_classic_executable),
                            palette,
                        )))
                        .child(div().flex_1().child(path_field(
                            "Antigravity IDE 路径（可选）",
                            Input::new(&ws.settings_form.antigravity_ide_executable),
                            palette,
                        ))),
                ),
        )
}

/// 「客户端 → CLI」子页
pub fn render_cli(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let cli_ok = ws.detected_agy_cli.is_some();
    let cli_path_hint = ws
        .detected_agy_cli
        .clone()
        .unwrap_or_else(|| "未检测到 agy.exe，可一键安装或手动浏览指定".into());
    let shims_installed = ws.cli_shims.installed;
    let sl_enabled = ws.cli_statusline.enabled && ws.cli_statusline.points_to_current_cli;
    let sl_stale = ws.cli_statusline.enabled && !ws.cli_statusline.points_to_current_cli;

    let this_install_shims = this.clone();
    let this_override_agy = this.clone();
    let this_clean_legacy = this.clone();
    let this_toggle_statusline = this.clone();
    let this_detect_cli = this.clone();
    let this_browse_cli = this.clone();
    let this_install_cli = this.clone();
    let this_sync_file = this.clone();

    let mut cmd_chips = h_flex().w_full().flex_wrap().gap(zpx(5.));
    for cmd in &ws.cli_shims.generated_commands {
        cmd_chips = cmd_chips.child(
            div()
                .px(zpx(8.))
                .py(zpx(2.5))
                .rounded_md()
                .bg(palette.subtle_bg)
                .border_1()
                .border_color(palette.border)
                .text_size(zpx(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.text_primary)
                .child(cmd.clone()),
        );
    }

    v_flex()
        .id("client-cli-scroll")
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .gap(zpx(14.))
        .pr(zpx(4.))
        .pb(zpx(16.))
        // 页头：标题 + 状态 + 保存路径按钮
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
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
                                .child("Antigravity CLI"),
                        )
                        .child(
                            div()
                                .px(zpx(8.))
                                .py(zpx(2.))
                                .rounded_full()
                                .bg(if cli_ok {
                                    palette.ok_tint
                                } else {
                                    palette.warn_tint
                                })
                                .text_size(zpx(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if cli_ok {
                                    palette.status_ok
                                } else {
                                    palette.status_warn
                                })
                                .child(if cli_ok { "已就绪" } else { "未探测" }),
                        ),
                )
                .child(save_paths_btn("btn-save-cli-paths", this, palette)),
        )
        // 卡片 1：终端启动器（agyr）
        .child(
            section_card(palette)
                .child(section_title(CatalogIcon::Terminal, "终端启动器（agyr）", palette))
                .child(
                    h_flex()
                        .w_full()
                        .px(zpx(12.))
                        .py(zpx(9.))
                        .rounded_xl()
                        .bg(palette.subtle_bg)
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
                                                .text_size(zpx(12.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child(if shims_installed {
                                                    "agyr 终端命令 · 已安装"
                                                } else {
                                                    "agyr 终端命令 · 未安装"
                                                }),
                                        ),
                                )
                                .when(!ws.cli_shims.shims_dir.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_size(zpx(10.5))
                                            .text_color(palette.text_muted)
                                            .truncate()
                                            .child(ws.cli_shims.shims_dir.clone()),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("btn-toggle-cli-shims")
                                .flex_shrink_0()
                                .px(zpx(11.))
                                .py(zpx(5.5))
                                .rounded_lg()
                                .bg(if shims_installed {
                                    palette.card_solid_bg
                                } else {
                                    palette.primary_bg
                                })
                                .border_1()
                                .border_color(if shims_installed {
                                    palette.border
                                } else {
                                    palette.primary_bg
                                })
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .text_size(zpx(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if shims_installed {
                                    palette.text_primary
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
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(zpx(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child("将原命令 agy 托管指向 agyr"),
                        )
                        .child(
                            div()
                                .id("toggle-cli-override-agy")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_override_agy.update(cx, |w, cx| {
                                        w.settings.cli_override_agy = !w.settings.cli_override_agy;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(ws.settings.cli_override_agy, palette)),
                        ),
                )
                .when(!ws.cli_shims.generated_commands.is_empty(), |el| {
                    el.child(cmd_chips)
                })
                .when_some(
                    ws.cli_shims.legacy_ps_profile_conflict.clone(),
                    |el, conflict_path| {
                        el.child(
                            h_flex()
                                .w_full()
                                .px(zpx(12.))
                                .py(zpx(9.))
                                .rounded_xl()
                                .bg(palette.warn_tint)
                                .border_1()
                                .border_color(palette.status_warn)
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
                                                .text_size(zpx(12.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.status_warn)
                                                .child("检测到旧版 PowerShell 包装函数冲突"),
                                        )
                                        .child(
                                            div()
                                                .text_size(zpx(10.5))
                                                .text_color(palette.text_secondary)
                                                .truncate()
                                                .child(conflict_path),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("btn-clean-legacy-ps-profile")
                                        .flex_shrink_0()
                                        .px(zpx(10.))
                                        .py(zpx(5.))
                                        .rounded_lg()
                                        .bg(palette.card_solid_bg)
                                        .border_1()
                                        .border_color(palette.status_warn)
                                        .cursor_pointer()
                                        .text_size(zpx(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.status_warn)
                                        .on_click(move |_, _, cx| {
                                            let _ = this_clean_legacy.update(cx, |w, _| {
                                                w.send_cmd(BackendCmd::CleanLegacyPsProfile);
                                            });
                                        })
                                        .child("备份并清理"),
                                ),
                        )
                    },
                ),
        )
        // 卡片 2：CLI 底部遥测状态栏（statusLine）
        .child(
            section_card(palette)
                .child(section_title(
                    CatalogIcon::Activity,
                    "底部遥测状态栏（statusLine）",
                    palette,
                ))
                .child(
                    h_flex()
                        .w_full()
                        .px(zpx(12.))
                        .py(zpx(9.))
                        .rounded_xl()
                        .bg(palette.subtle_bg)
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
                                                .text_size(zpx(12.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child(if sl_enabled {
                                                    "statusLine · 已启用"
                                                } else if sl_stale {
                                                    "statusLine · 指向旧路径"
                                                } else {
                                                    "statusLine · 未启用"
                                                }),
                                        ),
                                )
                                .when(!ws.cli_statusline.settings_path.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_size(zpx(10.5))
                                            .text_color(palette.text_muted)
                                            .truncate()
                                            .child(ws.cli_statusline.settings_path.clone()),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("btn-toggle-cli-statusline")
                                .flex_shrink_0()
                                .px(zpx(11.))
                                .py(zpx(5.5))
                                .rounded_lg()
                                .bg(if sl_enabled {
                                    palette.card_solid_bg
                                } else {
                                    palette.primary_bg
                                })
                                .border_1()
                                .border_color(if sl_enabled {
                                    palette.border
                                } else {
                                    palette.primary_bg
                                })
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .text_size(zpx(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if sl_enabled {
                                    palette.text_primary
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
                ),
        )
        // 卡片 3：CLI 路径与凭据同步
        .child(
            section_card(palette)
                .child(section_title(CatalogIcon::SlidersHorizontal, "路径与凭据同步", palette))
                .child(
                    h_flex()
                        .w_full()
                        .px(zpx(12.))
                        .py(zpx(9.))
                        .rounded_xl()
                        .bg(palette.subtle_bg)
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
                                            if cli_ok {
                                                palette.status_ok
                                            } else {
                                                palette.status_warn
                                            },
                                            cli_ok,
                                            7.,
                                        ))
                                        .child(
                                            div()
                                                .text_size(zpx(12.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child(if cli_ok {
                                                    "agy.exe 已探测"
                                                } else {
                                                    "未找到 agy.exe"
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(zpx(10.5))
                                        .text_color(palette.text_muted)
                                        .truncate()
                                        .child(cli_path_hint),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(zpx(6.))
                                .when(!cli_ok, |el| {
                                    el.child(
                                        div()
                                            .id("btn-install-agy-cli")
                                            .px(zpx(10.))
                                            .py(zpx(5.))
                                            .rounded_lg()
                                            .bg(palette.primary_bg)
                                            .cursor_pointer()
                                            .hover(|s| s.opacity(0.9))
                                            .text_size(zpx(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.primary_fg)
                                            .on_click(move |_, _, cx| {
                                                let _ = this_install_cli.update(cx, |w, _| {
                                                    w.send_cmd(BackendCmd::InstallAgyCli {
                                                        proxy_addr: None,
                                                    });
                                                });
                                            })
                                            .child("一键安装"),
                                    )
                                })
                                .child(action_btn("btn-detect-agy-cli", "重新探测", palette).on_click(
                                    move |_, _, cx| {
                                        let _ = this_detect_cli.update(cx, |w, _| {
                                            w.send_cmd(BackendCmd::DetectEnvironment);
                                        });
                                    },
                                ))
                                .child(action_btn("btn-browse-agy-cli", "浏览…", palette).on_click(
                                    move |_, _, cx| {
                                        let _ = this_browse_cli.update(cx, |w, _| {
                                            w.send_cmd(BackendCmd::PickExecutablePath {
                                                target: "agy".into(),
                                            });
                                        });
                                    },
                                )),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(zpx(12.))
                        .child(div().flex_1().child(path_field(
                            "agy.exe 路径",
                            Input::new(&ws.settings_form.agy_executable),
                            palette,
                        )))
                        .child(div().flex_1().child(path_field(
                            "默认工作目录",
                            Input::new(&ws.settings_form.default_workspace_dir),
                            palette,
                        ))),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .pt(zpx(4.))
                        .child(
                            div()
                                .text_size(zpx(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child("同步写入 CLI 凭据回退文件"),
                        )
                        .child(
                            div()
                                .id("toggle-agy-file-sync")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_sync_file.update(cx, |w, cx| {
                                        w.settings.sync_agy_file_fallback =
                                            !w.settings.sync_agy_file_fallback;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(ws.settings.sync_agy_file_fallback, palette)),
                        ),
                ),
        )
}
