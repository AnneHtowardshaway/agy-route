use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::models::{AccountRecord, BridgeMode, SwitchTarget};
use crate::daemon::BackendCmd;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{
    account_avatar, account_avatar_styled, extract_key_quotas, extract_w_5h_summary,
    format_last_used, quota_summary_badge, status_dot, tier_badge,
};
use crate::ui::workspace::{AccountFilter, AccountViewMode, Workspace};

pub fn render(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let filtered = ws.filtered_accounts();
    let this_capture = this.clone();
    let this_grid = this.clone();
    let this_table = this.clone();
    let this_import = this.clone();
    let this_relay_order = this.clone();
    let this_best_next = this.clone();
    let this_refresh_all = this.clone();
    let ordered_count = ws
        .settings
        .auto_switch_order
        .iter()
        .filter(|id| ws.accounts.iter().any(|a| &a.id == *id))
        .count();

    let count_all = ws.accounts.len();
    let count_healthy = ws.healthy_account_count();
    let count_ultra = ws.accounts.iter().filter(|a| a.tier_label() == "ULTRA").count();
    let count_pro = ws.accounts.iter().filter(|a| a.tier_label() == "PRO").count();
    let count_free = ws.accounts.iter().filter(|a| a.tier_label() == "FREE").count();
    let count_unbound = ws.accounts.iter().filter(|a| a.bound_proxy_id.is_none()).count();
    let count_disabled = ws.accounts.iter().filter(|a| a.disabled).count();
    let count_issue = ws
        .accounts
        .iter()
        .filter(|a| {
            !a.disabled
                && a.quota
                    .as_ref()
                    .map(|q| q.has_ide_issue())
                    .unwrap_or(false)
        })
        .count();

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
                        .child("账号"),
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
                        .child(format!("{} / {}", filtered.len(), count_all)),
                ),
        )
        .child(
            h_flex()
                .items_center()
                .gap(px(8.))
                .child(
                    // 网格 / 表格 视图切换分段胶囊
                    h_flex()
                        .p(px(3.))
                        .rounded_lg()
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.border)
                        .gap(px(2.))
                        .child(
                            h_flex()
                                .id("btn-view-grid")
                                .items_center()
                                .gap(px(4.))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if ws.account_view_mode == AccountViewMode::Grid {
                                    palette.card_solid_bg
                                } else {
                                    Hsla::transparent_black()
                                })
                                .text_size(px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if ws.account_view_mode == AccountViewMode::Grid {
                                    palette.text_primary
                                } else {
                                    palette.text_muted
                                })
                                .on_click(move |_, _, cx| {
                                    let _ = this_grid.update(cx, |w, cx| {
                                        w.account_view_mode = AccountViewMode::Grid;
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::LayoutGrid,
                                    12.,
                                    if ws.account_view_mode == AccountViewMode::Grid {
                                        palette.accent_indigo
                                    } else {
                                        palette.text_muted
                                    },
                                ))
                                .child("卡片"),
                        )
                        .child(
                            h_flex()
                                .id("btn-view-table")
                                .items_center()
                                .gap(px(4.))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if ws.account_view_mode == AccountViewMode::Table {
                                    palette.card_solid_bg
                                } else {
                                    Hsla::transparent_black()
                                })
                                .text_size(px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if ws.account_view_mode == AccountViewMode::Table {
                                    palette.text_primary
                                } else {
                                    palette.text_muted
                                })
                                .on_click(move |_, _, cx| {
                                    let _ = this_table.update(cx, |w, cx| {
                                        w.account_view_mode = AccountViewMode::Table;
                                        cx.notify();
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::List,
                                    12.,
                                    if ws.account_view_mode == AccountViewMode::Table {
                                        palette.accent_indigo
                                    } else {
                                        palette.text_muted
                                    },
                                ))
                                .child("列表"),
                        ),
                )
                .child(
                    h_flex()
                        .id("btn-relay-order-modal")
                        .items_center()
                        .gap(px(5.))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded_lg()
                        .border_1()
                        .border_color(if ordered_count > 0 {
                            palette.accent_indigo.opacity(0.45)
                        } else {
                            palette.border
                        })
                        .bg(if ordered_count > 0 {
                            palette.indigo_tint
                        } else {
                            palette.card_solid_bg
                        })
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.accent_indigo).bg(palette.indigo_tint))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if ordered_count > 0 {
                            palette.accent_indigo
                        } else {
                            palette.text_primary
                        })
                        .on_click(move |_, window, cx| {
                            let _ = this_relay_order.update(cx, |w, cx| {
                                w.open_relay_order_modal(window, cx);
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::ListOrdered,
                            13.,
                            palette.accent_indigo,
                        ))
                        .child(if ordered_count > 0 {
                            format!("编排顺位 ({ordered_count})")
                        } else {
                            "编排顺位".to_string()
                        }),
                )
                .child(
                    h_flex()
                        .id("btn-best-next-ide")
                        .items_center()
                        .gap(px(5.))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded_lg()
                        .border_1()
                        .border_color(palette.accent_indigo.opacity(0.4))
                        .bg(palette.indigo_tint)
                        .cursor_pointer()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.accent_indigo)
                        .on_click(move |_, _, cx| {
                            let _ = this_best_next.update(cx, |w, _| {
                                w.send_cmd(BackendCmd::SwitchToBestNextIde);
                            });
                        })
                        .child(lucide_icon(CatalogIcon::Zap, 13., palette.accent_indigo))
                        .child("最佳接力"),
                )
                .child(
                    h_flex()
                        .id("btn-refresh-all-quotas")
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
                            let _ = this_refresh_all.update(cx, |w, _| {
                                w.send_cmd(BackendCmd::RefreshAllDueQuotas { force_all: true });
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::RefreshCw,
                            12.5,
                            palette.text_secondary,
                        ))
                        .child("巡检刷新"),
                )
                .child(
                    h_flex()
                        .id("btn-capture-keyring")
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
                            let _ = this_capture.update(cx, |w, _| {
                                w.send_cmd(BackendCmd::CaptureSystemKeyring);
                            });
                        })
                        .child(lucide_icon(CatalogIcon::KeyRound, 13., palette.accent_indigo))
                        .child("捕获当前"),
                )
                .child(
                    h_flex()
                        .id("btn-acc-import")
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
                        .on_click(move |_, window, cx| {
                            let _ = this_import.update(cx, |w, cx| w.open_import_modal(window, cx));
                        })
                        .child(lucide_icon(CatalogIcon::FolderInput, 13., palette.text_secondary))
                        .child("批量导入"),
                ),
        );

    // 胶囊筛选栏（对齐 Antigravity Tools 账号筛选条）
    let filter_pill = |id: &'static str, label: &'static str, cnt: usize, f: AccountFilter| {
        let active = ws.filter == f;
        let this_f = this.clone();
        h_flex()
            .id(id)
            .test_support()
            .items_center()
            .gap(px(5.))
            .px(px(11.))
            .py(px(5.))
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
            .text_size(px(12.))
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
                    w.filter = f;
                    cx.notify();
                });
            })
            .child(label)
            .child(
                div()
                    .px(px(6.))
                    .py(px(1.))
                    .rounded_full()
                    .bg(if active {
                        palette.accent_indigo.opacity(0.16)
                    } else {
                        palette.subtle_bg
                    })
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
        .mb(px(12.))
        .items_center()
        .justify_between()
        .gap(px(10.))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(7.))
                .flex_wrap()
                .child(filter_pill("acc-flt-all", "全部", count_all, AccountFilter::All))
                .child(filter_pill(
                    "acc-flt-healthy",
                    "可用健康",
                    count_healthy,
                    AccountFilter::Healthy,
                ))
                .child(filter_pill("acc-flt-ultra", "Ultra", count_ultra, AccountFilter::Ultra))
                .child(filter_pill("acc-flt-pro", "Pro", count_pro, AccountFilter::Pro))
                .child(filter_pill("acc-flt-free", "Free", count_free, AccountFilter::Free))
                .child(filter_pill(
                    "acc-flt-unbound",
                    "待绑桥接",
                    count_unbound,
                    AccountFilter::Unbound,
                ))
                .child(filter_pill(
                    "acc-flt-issue",
                    "异常 / 受限",
                    count_issue,
                    AccountFilter::Issue,
                ))
                .child(filter_pill(
                    "acc-flt-disabled",
                    "已停用",
                    count_disabled,
                    AccountFilter::Disabled,
                )),
        )
        .child(ws.render_search_box(this, palette));

    let body: AnyElement = if filtered.is_empty() {
        v_flex()
            .id("accounts-empty-state")
            .test_support()
            .w_full()
            .p(px(42.))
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
                    .child(lucide_icon(CatalogIcon::Users, 22., palette.accent_indigo)),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.text_primary)
                    .child("暂无匹配账号"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(palette.text_muted)
                    .child("点击右上角「+」授权或点击「批量导入」"),
            )
            .into_any_element()
    } else if ws.account_view_mode == AccountViewMode::Table {
        render_table_view(ws, &filtered, this, palette).into_any_element()
    } else {
        // 稳定双列白玻璃网格（详情改居中弹窗，不再挤压重排）
        let mut grid = v_flex().w_full().gap(px(12.)).pb(px(10.));
        for chunk in filtered.chunks(2) {
            let mut row = h_flex().w_full().gap(px(12.)).items_stretch();
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(render_account_card(ws, chunk[0], this, palette)),
            );
            if chunk.len() == 2 {
                row = row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(render_account_card(ws, chunk[1], this, palette)),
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
        .child(filter_bar)
        .child(
            div()
                .id("accounts-scroll")
                .test_support()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pr(px(4.))
                .child(body),
        )
}

fn render_account_card(
    ws: &Workspace,
    acc: &AccountRecord,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let is_active = ws
        .active_keyring_email
        .as_deref()
        .map(|e| e.eq_ignore_ascii_case(&acc.email))
        .unwrap_or(false);
    let is_selected = ws
        .account_manage_modal
        .as_ref()
        .is_some_and(|m| m.account_id == acc.id);
    let proxy = ws.proxy_for(acc.bound_proxy_id.as_deref());
    let has_issue = acc.quota.as_ref().is_some_and(|q| q.has_ide_issue());
    let is_banned = acc.quota.as_ref().is_some_and(|q| q.is_banned());
    let is_validation = acc
        .quota
        .as_ref()
        .is_some_and(|q| q.validation_required || q.short_issue_badge() == Some("需验证"));
    let has_bound_browser = ws.has_bound_browser_dir(acc);
    let is_muted = acc.disabled || is_banned;
    let can_refresh =
        proxy.is_some_and(|p| p.enabled && p.hk_redirected != Some(true)) && !acc.disabled;
    let can_open_browser = proxy.is_some_and(|p| p.enabled && p.hk_redirected != Some(true));
    let can_switch = can_refresh && !has_issue;
    let can_switch_ide = can_switch && !is_active;
    let ide_armed = ws.is_ide_switch_armed(&acc.id);
    let is_refreshing = ws.refreshing_accounts.contains(&acc.id);
    let is_switching = ws.switching_account.as_deref() == Some(&acc.id);

    let (w_pct, h_pct) = extract_w_5h_summary(acc);
    let quota_bars = extract_key_quotas(acc);
    let cooldown = format_last_used(acc.last_used_at, ws.settings.switch_cooldown_minutes);

    let aid_detail = acc.id.clone();
    let aid_detail2 = acc.id.clone();
    let aid_refresh = acc.id.clone();
    let aid_agy = acc.id.clone();
    let aid_classic = acc.id.clone();
    let aid_browser = acc.id.clone();
    let aid_verify = acc.id.clone();
    let aid_appeal = acc.id.clone();
    let aid_toggle_disable = acc.id.clone();
    let currently_disabled = acc.disabled;
    let this_detail = this.clone();
    let this_detail2 = this.clone();
    let this_refresh = this.clone();
    let this_agy = this.clone();
    let this_classic = this.clone();
    let this_browser = this.clone();
    let this_verify = this.clone();
    let this_appeal = this.clone();
    let this_toggle_disable = this.clone();

    let mut card = v_flex()
        .id(SharedString::from(format!("acc-card-{}", acc.id)))
        .size_full()
        .p(px(15.))
        .gap(px(10.))
        .rounded_2xl()
        .bg(if is_active {
            palette.card_active_bg
        } else if is_muted {
            palette.muted_surface_bg
        } else {
            palette.card_bg
        })
        .border_1()
        .border_color(if is_selected || is_active {
            palette.border_strong
        } else {
            palette.border
        })
        .when(is_muted && !is_selected, |el| el.opacity(0.76))
        .shadow(palette.card_shadow(is_active || is_selected));

    // 1. 顶部身份行：头像 + 邮箱 + 等级/状态徽章 + W/5H 汇总胶囊
    let mut badges = h_flex().items_center().gap(px(5.)).flex_wrap();
    badges = badges.child(tier_badge(acc.tier_label(), palette));
    if is_active {
        badges = badges.child(
            h_flex()
                .items_center()
                .gap(px(4.))
                .px(px(7.))
                .py(px(1.5))
                .rounded_full()
                .bg(palette.ok_tint)
                .child(status_dot(palette.status_ok, true, 5.5))
                .child(
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.status_ok)
                        .child("生效中"),
                ),
        );
    }
    if acc.disabled {
        badges = badges.child(
            div()
                .px(px(6.))
                .py(px(1.5))
                .rounded_full()
                .bg(palette.err_tint)
                .text_size(px(10.))
                .text_color(palette.status_err)
                .child("已禁用"),
        );
    } else if let Some(ref q) = acc.quota {
        if let Some(badge_label) = q.short_issue_badge() {
            let is_warn = badge_label == "需验证" || badge_label == "地区受限";
            badges = badges.child(
                div()
                    .px(px(6.))
                    .py(px(1.5))
                    .rounded_full()
                    .bg(if is_warn {
                        palette.warn_tint
                    } else {
                        palette.err_tint
                    })
                    .text_size(px(10.))
                    .text_color(if is_warn {
                        palette.status_warn
                    } else {
                        palette.status_err
                    })
                    .child(badge_label),
            );
        }
    }
    if let Some(qpos) = ws
        .settings
        .auto_switch_order
        .iter()
        .position(|id| id == &acc.id)
        .map(|i| i + 1)
    {
        badges = badges.child(
            div()
                .px(px(6.))
                .py(px(1.5))
                .rounded_md()
                .bg(palette.indigo_tint)
                .border_1()
                .border_color(palette.accent_indigo.opacity(0.32))
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.accent_indigo)
                .child(format!("编排 #{qpos}")),
        );
    }
    if !acc.cli_alias.trim().is_empty() {
        let cmd_tag = if ws.settings.cli_override_agy {
            format!("agy-{}", acc.cli_alias.trim())
        } else {
            format!("agyr-{}", acc.cli_alias.trim())
        };
        badges = badges.child(
            div()
                .px(px(6.))
                .py(px(1.5))
                .rounded_full()
                .bg(palette.indigo_tint)
                .border_1()
                .border_color(palette.accent_indigo.opacity(0.25))
                .text_size(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.accent_indigo)
                .child(cmd_tag),
        );
    }
    if !acc.notes.trim().is_empty() {
        badges = badges.child(
            div()
                .px(px(6.))
                .py(px(1.5))
                .rounded_full()
                .bg(palette.subtle_bg)
                .border_1()
                .border_color(palette.border)
                .text_size(px(10.))
                .text_color(palette.text_secondary)
                .child(acc.notes.trim().to_string()),
        );
    }

    card = card.child(
        h_flex()
            .w_full()
            .items_start()
            .justify_between()
            .gap(px(8.))
            .child(
                h_flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .flex_1()
                    .child(account_avatar_styled(
                        &acc.email,
                        acc.tier_label(),
                        is_muted,
                        36.,
                        palette,
                    ))
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if is_muted {
                                        palette.text_muted
                                    } else {
                                        palette.text_primary
                                    })
                                    .truncate()
                                    .child(acc.email.clone()),
                            )
                            .child(badges),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(6.))
                    .when(!is_muted, |el| {
                        el.child(quota_summary_badge(w_pct, h_pct, palette))
                    })
                    .child(
                        h_flex()
                            .id(SharedString::from(format!("acc-toggle-dis-{}", acc.id)))
                            .items_center()
                            .gap(px(3.))
                            .px(px(7.))
                            .py(px(4.))
                            .rounded_lg()
                            .border_1()
                            .border_color(if currently_disabled {
                                palette.status_ok.opacity(0.45)
                            } else {
                                palette.border
                            })
                            .bg(if currently_disabled {
                                palette.ok_tint
                            } else {
                                palette.card_solid_bg
                            })
                            .cursor_pointer()
                            .hover(|s| {
                                s.bg(if currently_disabled {
                                    palette.ok_tint
                                } else {
                                    palette.subtle_bg
                                })
                            })
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if currently_disabled {
                                palette.status_ok
                            } else {
                                palette.text_muted
                            })
                            .on_click(move |_, _, cx| {
                                let a = aid_toggle_disable.clone();
                                let _ = this_toggle_disable.update(cx, |w, _| {
                                    w.send_cmd(BackendCmd::ToggleAccountDisabled {
                                        account_id: a,
                                        disabled: !currently_disabled,
                                    });
                                });
                            })
                            .child(lucide_icon(
                                CatalogIcon::Power,
                                11.,
                                if currently_disabled {
                                    palette.status_ok
                                } else {
                                    palette.text_muted
                                },
                            ))
                            .child(if currently_disabled { "启用" } else { "停用" }),
                    ),
            ),
    );

    // 2. 专属 1:1 桥接状态条
    let proxy_strip: AnyElement = match proxy {
        Some(p) => {
            let up = ws.is_bridge_listening(&p.id);
            let hk_bad = p.hk_redirected == Some(true);
            let dot_color = if hk_bad || !p.enabled {
                palette.status_err
            } else if up {
                palette.status_ok
            } else {
                palette.status_warn
            };
            let mode_tag = if p.bridge_mode == BridgeMode::External {
                format!("复用 :{}", p.effective_port())
            } else {
                format!("托管 :{}", p.effective_port())
            };
            let cc = p
                .country_code
                .as_deref()
                .map(|c| format!(" [{c}]"))
                .unwrap_or_default();
            let ip_txt = p.last_egress_ip.as_deref().unwrap_or("待探测出口");
            let hk_txt = match p.hk_redirected {
                Some(true) => " · 送中拦截",
                _ => "",
            };
            h_flex()
                .w_full()
                .px(px(10.))
                .py(px(7.))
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
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(7.))
                        .min_w_0()
                        .flex_1()
                        .child(status_dot(dot_color, up && !hk_bad, 7.))
                        .child(
                            div()
                                .flex_shrink_0()
                                .px(px(6.))
                                .py(px(1.5))
                                .rounded_md()
                                .bg(if p.bridge_mode == BridgeMode::External {
                                    palette.cyan_tint
                                } else {
                                    palette.indigo_tint
                                })
                                .text_size(px(10.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if p.bridge_mode == BridgeMode::External {
                                    palette.accent_cyan
                                } else {
                                    palette.accent_indigo
                                })
                                .child(mode_tag),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(if hk_bad {
                                    palette.status_err
                                } else {
                                    palette.text_secondary
                                })
                                .truncate()
                                .child(format!("{}{cc} · {ip_txt}{hk_txt}", p.name)),
                        ),
                )
                .into_any_element()
        }
        None => h_flex()
            .id(SharedString::from(format!("acc-quick-bind-{}", acc.id)))
            .w_full()
            .px(px(10.))
            .py(px(7.))
            .rounded_xl()
            .bg(palette.err_tint)
            .border_1()
            .border_color(palette.status_err.opacity(0.25))
            .items_center()
            .justify_between()
            .cursor_pointer()
            .on_click(move |_, window, cx| {
                let id_c = aid_detail2.clone();
                let _ = this_detail2.update(cx, |w, cx| {
                    w.open_account_manage_modal(id_c, window, cx);
                });
            })
            .child(
                h_flex()
                    .items_center()
                    .gap(px(6.))
                    .child(lucide_icon(CatalogIcon::ShieldAlert, 13., palette.status_err))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(palette.status_err)
                            .child("未绑出口"),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.status_err)
                    .child("去绑定 →"),
            )
            .into_any_element(),
    };
    card = card.child(proxy_strip);

    // 3. 配额区（已禁用/TOS封禁降噪展示真实状态，不再误导性展示绿色 100%）
    if is_muted {
        let note = if acc.disabled {
            acc.disabled_reason
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("已禁用")
                .to_string()
        } else {
            "TOS 封禁 · 已拦截切换".to_string()
        };
        card = card.child(
            h_flex()
                .w_full()
                .px(px(10.))
                .py(px(7.))
                .rounded_xl()
                .bg(palette.subtle_bg)
                .items_center()
                .gap(px(6.))
                .child(lucide_icon(
                    CatalogIcon::Ban,
                    12.,
                    if is_banned {
                        palette.status_err
                    } else {
                        palette.text_faint
                    },
                ))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(palette.text_muted)
                        .truncate()
                        .child(note),
                ),
        );
    } else if !quota_bars.is_empty() {
        let mut q_grid = v_flex().w_full().gap(px(6.));
        for pair in quota_bars.chunks(2) {
            let mut row = h_flex().w_full().gap(px(6.));
            for (label, pct, reset) in pair {
                let c = palette.quota_color(*pct);
                row = row.child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .px(px(10.))
                        .py(px(7.))
                        .gap(px(4.))
                        .rounded_xl()
                        .bg(palette.subtle_bg)
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .truncate()
                                        .child(label.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(c)
                                        .child(format!("{pct}%")),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(4.5))
                                .rounded_full()
                                .bg(palette.border)
                                .child(
                                    div()
                                        .w(relative((*pct).clamp(0, 100) as f32 / 100.0))
                                        .h_full()
                                        .rounded_full()
                                        .bg(c),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(palette.text_faint)
                                .child(if reset.is_empty() {
                                    "已就绪".to_string()
                                } else {
                                    format!("重置 {reset}")
                                }),
                        ),
                );
            }
            q_grid = q_grid.child(row);
        }
        card = card.child(q_grid);
    } else {
        card = card.child(
            h_flex()
                .w_full()
                .px(px(10.))
                .py(px(7.))
                .rounded_xl()
                .bg(palette.subtle_bg)
                .items_center()
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(palette.text_faint)
                        .child("未刷新配额"),
                ),
        );
    }

    // 4. 底部操作栏（带图标 + 冷却状态）
    let footer = h_flex()
        .mt_auto()
        .w_full()
        .pt(px(4.))
        .border_t_1()
        .border_color(palette.divider)
        .items_center()
        .justify_between()
        .gap(px(6.))
        .child(
            h_flex()
                .items_center()
                .gap(px(4.))
                .child(lucide_icon(
                    CatalogIcon::Clock,
                    11.,
                    if cooldown.1 {
                        palette.status_warn
                    } else {
                        palette.text_faint
                    },
                ))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(if cooldown.1 {
                            palette.status_warn
                        } else {
                            palette.text_faint
                        })
                        .child(cooldown.0),
                ),
        )
        .child(
            h_flex()
                .items_center()
                .gap(px(5.))
                .child({
                    let is_browser_running = ws.is_account_browser_running(acc);
                    h_flex()
                        .id(SharedString::from(format!("acc-browser-{}", acc.id)))
                        .items_center()
                        .justify_center()
                        .gap(px(4.))
                        .h(px(26.))
                        .px(if is_browser_running { px(7.) } else { px(6.5) })
                        .rounded_lg()
                        .border_1()
                        .border_color(if is_browser_running {
                            palette.status_ok
                        } else if has_bound_browser && can_open_browser {
                            palette.status_ok.opacity(0.45)
                        } else {
                            palette.border
                        })
                        .bg(if is_browser_running || (has_bound_browser && can_open_browser) {
                            palette.ok_tint
                        } else {
                            palette.card_solid_bg
                        })
                        .cursor(if can_open_browser {
                            CursorStyle::PointingHand
                        } else {
                            CursorStyle::Arrow
                        })
                        .opacity(if can_open_browser { 1.0 } else { 0.4 })
                        .hover(|s| s.bg(palette.subtle_bg))
                        .on_click(move |_, _, cx| {
                            if !can_open_browser {
                                return;
                            }
                            let id_c = aid_browser.clone();
                            let _ = this_browser.update(cx, |w, cx| {
                                w.trigger_open_account_browser(id_c, None, cx);
                            });
                        })
                        .when(is_browser_running, |el| {
                            el.child(status_dot(palette.status_ok, true, 5.5))
                        })
                        .child(lucide_icon(
                            CatalogIcon::Globe,
                            12.5,
                            if is_browser_running || (has_bound_browser && can_open_browser) {
                                palette.status_ok
                            } else {
                                palette.text_secondary
                            },
                        ))
                        .when(is_browser_running, |el| {
                            el.child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.status_ok)
                                    .child("运行中"),
                            )
                        })
                })
                .child(
                    h_flex()
                        .id(SharedString::from(format!("acc-refresh-{}", acc.id)))
                        .items_center()
                        .gap(px(4.))
                        .px(px(8.))
                        .py(px(5.))
                        .rounded_lg()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.card_solid_bg)
                        .cursor(if can_refresh && !is_refreshing {
                            CursorStyle::PointingHand
                        } else {
                            CursorStyle::Arrow
                        })
                        .opacity(if can_refresh { 1.0 } else { 0.42 })
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(px(11.5))
                        .text_color(palette.text_secondary)
                        .on_click(move |_, _, cx| {
                            if !can_refresh || is_refreshing {
                                return;
                            }
                            let id_c = aid_refresh.clone();
                            let _ = this_refresh.update(cx, |w, cx| w.trigger_refresh_quota(id_c, cx));
                        })
                        .child(lucide_icon(CatalogIcon::RefreshCw, 12., palette.text_secondary))
                        .child(if is_refreshing { "刷新中" } else { "刷额度" }),
                )
                .child(if is_validation && can_open_browser {
                    h_flex()
                        .id(SharedString::from(format!("acc-verify-{}", acc.id)))
                        .items_center()
                        .gap(px(4.))
                        .px(px(10.))
                        .py(px(5.))
                        .rounded_lg()
                        .bg(palette.brand_gradient())
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.primary_fg)
                        .on_click(move |_, _, cx| {
                            let id_c = aid_verify.clone();
                            let _ = this_verify.update(cx, |w, cx| {
                                w.trigger_verify_account_in_browser(id_c, cx);
                            });
                        })
                        .child(lucide_icon(CatalogIcon::Globe, 12., palette.primary_fg))
                        .child("过验证")
                        .into_any_element()
                } else if is_banned && can_open_browser {
                    h_flex()
                        .id(SharedString::from(format!("acc-appeal-{}", acc.id)))
                        .items_center()
                        .gap(px(4.))
                        .px(px(10.))
                        .py(px(5.))
                        .rounded_lg()
                        .border_1()
                        .border_color(palette.status_err.opacity(0.45))
                        .bg(palette.err_tint)
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.status_err)
                        .on_click(move |_, _, cx| {
                            let id_c = aid_appeal.clone();
                            let _ = this_appeal.update(cx, |w, cx| {
                                w.trigger_open_account_browser(
                                    id_c,
                                    Some(crate::core::browser::APPEAL_URL.into()),
                                    cx,
                                );
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::ExternalLink,
                            12.,
                            palette.status_err,
                        ))
                        .child("去申诉")
                        .into_any_element()
                } else {
                    h_flex()
                        .id(SharedString::from(format!("acc-switch-agy-{}", acc.id)))
                        .items_center()
                        .gap(px(4.))
                        .px(px(10.))
                        .py(px(5.))
                        .rounded_lg()
                        .bg(if can_switch {
                            palette.brand_gradient()
                        } else {
                            palette.subtle_bg.into()
                        })
                        .cursor(if can_switch && !is_switching {
                            CursorStyle::PointingHand
                        } else {
                            CursorStyle::Arrow
                        })
                        .opacity(if can_switch { 1.0 } else { 0.48 })
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if can_switch {
                            palette.primary_fg
                        } else {
                            palette.text_muted
                        })
                        .on_click(move |_, _, cx| {
                            if !can_switch || is_switching {
                                return;
                            }
                            let id_c = aid_agy.clone();
                            let _ = this_agy.update(cx, |w, cx| {
                                w.trigger_switch(id_c, SwitchTarget::Agy, false, false, cx);
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::Zap,
                            12.,
                            if can_switch {
                                palette.primary_fg
                            } else {
                                palette.text_muted
                            },
                        ))
                        .child(if is_switching { "切换中" } else { "切换" })
                        .into_any_element()
                })
                .child(
                    h_flex()
                        .id(SharedString::from(format!("acc-switch-desktop-{}", acc.id)))
                        .items_center()
                        .gap(px(4.))
                        .px(px(8.))
                        .py(px(5.))
                        .rounded_lg()
                        .border_1()
                        .border_color(if ide_armed {
                            palette.status_warn
                        } else {
                            palette.border
                        })
                        .bg(if ide_armed {
                            palette.warn_tint
                        } else {
                            palette.card_solid_bg
                        })
                        .cursor(if can_switch_ide && !is_switching {
                            CursorStyle::PointingHand
                        } else {
                            CursorStyle::Arrow
                        })
                        .opacity(if can_switch_ide { 1.0 } else { 0.42 })
                        .hover(|s| s.bg(if ide_armed { palette.warn_tint } else { palette.subtle_bg }))
                        .text_size(px(11.5))
                        .font_weight(if ide_armed {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if ide_armed {
                            palette.status_warn
                        } else {
                            palette.text_primary
                        })
                        .on_click(move |_, _, cx| {
                            if !can_switch_ide || is_switching {
                                return;
                            }
                            let id_c = aid_classic.clone();
                            let _ = this_classic.update(cx, |w, cx| {
                                w.request_ide_switch_with_confirm(id_c, cx);
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::Monitor,
                            12.,
                            if ide_armed {
                                palette.status_warn
                            } else {
                                palette.text_secondary
                            },
                        ))
                        .child(if is_active {
                            "当前IDE"
                        } else if ide_armed {
                            "确认切IDE?"
                        } else {
                            "切IDE"
                        }),
                )
                .child(
                    h_flex()
                        .id(SharedString::from(format!("acc-detail-{}", acc.id)))
                        .items_center()
                        .justify_center()
                        .px(px(7.))
                        .py(px(5.))
                        .rounded_lg()
                        .border_1()
                        .border_color(if is_selected {
                            palette.border_strong
                        } else {
                            palette.border
                        })
                        .bg(if is_selected {
                            palette.indigo_tint
                        } else {
                            palette.card_solid_bg
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .on_click(move |_, window, cx| {
                            let id_c = aid_detail.clone();
                            let _ = this_detail.update(cx, |w, cx| {
                                w.open_account_manage_modal(id_c, window, cx);
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::SlidersHorizontal,
                            12.5,
                            if is_selected {
                                palette.accent_indigo
                            } else {
                                palette.text_secondary
                            },
                        )),
                ),
        );

    card.child(footer)
}

/// 紧凑表格视图（适合管理数十个账号时一屏横向对比）。
fn render_table_view(
    ws: &Workspace,
    accounts: &[&AccountRecord],
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let mut table = v_flex()
        .w_full()
        .rounded_2xl()
        .bg(palette.card_bg)
        .border_1()
        .border_color(palette.border)
        .shadow(palette.card_shadow(false))
        .overflow_hidden();

    // 表头
    table = table.child(
        h_flex()
            .w_full()
            .px(px(14.))
            .py(px(9.))
            .bg(palette.muted_surface_bg)
            .border_b_1()
            .border_color(palette.border)
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.text_muted)
            .child(div().w(px(260.)).child("账号 / 等级"))
            .child(div().w(px(150.)).child("配额 (W / 5H)"))
            .child(div().flex_1().child("绑定出口"))
            .child(div().w(px(280.)).text_right().child("操作")),
    );

    for acc in accounts {
        let is_active = ws
            .active_keyring_email
            .as_deref()
            .map(|e| e.eq_ignore_ascii_case(&acc.email))
            .unwrap_or(false);
        let proxy = ws.proxy_for(acc.bound_proxy_id.as_deref());
        let has_issue = acc.quota.as_ref().is_some_and(|q| q.has_ide_issue());
        let is_banned = acc.quota.as_ref().is_some_and(|q| q.is_banned());
        let is_validation = acc
            .quota
            .as_ref()
            .is_some_and(|q| q.validation_required || q.short_issue_badge() == Some("需验证"));
        let has_bound_browser = ws.has_bound_browser_dir(acc);
        let can_open_browser = proxy.is_some_and(|p| p.enabled && p.hk_redirected != Some(true));
        let can_refresh = can_open_browser && !acc.disabled;
        let can_switch = can_refresh && !has_issue;
        let (w_pct, h_pct) = extract_w_5h_summary(acc);

        let aid_ref = acc.id.clone();
        let aid_agy = acc.id.clone();
        let aid_det = acc.id.clone();
        let aid_br = acc.id.clone();
        let aid_ver = acc.id.clone();
        let aid_app = acc.id.clone();
        let aid_dis = acc.id.clone();
        let tbl_disabled = acc.disabled;
        let this_ref = this.clone();
        let this_agy = this.clone();
        let this_det = this.clone();
        let this_br = this.clone();
        let this_ver = this.clone();
        let this_app = this.clone();
        let this_dis = this.clone();

        let proxy_desc = match proxy {
            Some(p) => format!(
                ":{} {} · {}",
                p.effective_port(),
                p.name,
                p.last_egress_ip.as_deref().unwrap_or("待实测")
            ),
            None => "未绑定出口（已锁定）".into(),
        };

        table = table.child(
            h_flex()
                .id(SharedString::from(format!("acc-tbl-{}", acc.id)))
                .w_full()
                .px(px(14.))
                .py(px(10.))
                .border_b_1()
                .border_color(palette.divider)
                .bg(if is_active {
                    palette.card_active_bg
                } else {
                    Hsla::transparent_black()
                })
                .hover(|s| s.bg(palette.subtle_bg))
                .items_center()
                .gap(px(8.))
                .child(
                    h_flex()
                        .w(px(260.))
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(account_avatar(&acc.email, acc.tier_label(), 28., palette))
                        .child(
                            v_flex()
                                .min_w_0()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.text_primary)
                                        .truncate()
                                        .child(acc.email.clone()),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .child(tier_badge(acc.tier_label(), palette))
                                        .when_some(
                                            acc.quota.as_ref().and_then(|q| q.short_issue_badge()),
                                            |el, badge_label| {
                                                let is_warn =
                                                    badge_label == "需验证" || badge_label == "地区受限";
                                                el.child(
                                                    div()
                                                        .px(px(5.))
                                                        .py(px(1.))
                                                        .rounded_full()
                                                        .bg(if is_warn {
                                                            palette.warn_tint
                                                        } else {
                                                            palette.err_tint
                                                        })
                                                        .text_size(px(9.5))
                                                        .text_color(if is_warn {
                                                            palette.status_warn
                                                        } else {
                                                            palette.status_err
                                                        })
                                                        .child(badge_label),
                                                )
                                            },
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .w(px(150.))
                        .child(quota_summary_badge(w_pct, h_pct, palette)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(11.5))
                        .text_color(if proxy.is_some() {
                            palette.text_secondary
                        } else {
                            palette.status_err
                        })
                        .truncate()
                        .child(proxy_desc),
                )
                .child(
                    h_flex()
                        .w(px(280.))
                        .justify_end()
                        .items_center()
                        .gap(px(5.))
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("tbl-br-{}", acc.id)))
                                .items_center()
                                .justify_center()
                                .size(px(24.))
                                .rounded_md()
                                .border_1()
                                .border_color(if has_bound_browser && can_open_browser {
                                    palette.status_ok.opacity(0.45)
                                } else {
                                    palette.border
                                })
                                .bg(if has_bound_browser && can_open_browser {
                                    palette.ok_tint
                                } else {
                                    palette.card_solid_bg
                                })
                                .cursor(if can_open_browser {
                                    CursorStyle::PointingHand
                                } else {
                                    CursorStyle::Arrow
                                })
                                .opacity(if can_open_browser { 1.0 } else { 0.38 })
                                .on_click(move |_, _, cx| {
                                    if !can_open_browser {
                                        return;
                                    }
                                    let id = aid_br.clone();
                                    let _ = this_br.update(cx, |w, cx| {
                                        w.trigger_open_account_browser(id, None, cx);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Globe,
                                    11.5,
                                    if has_bound_browser && can_open_browser {
                                        palette.status_ok
                                    } else {
                                        palette.text_secondary
                                    },
                                )),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("tbl-ref-{}", acc.id)))
                                .px(px(7.))
                                .py(px(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.border)
                                .cursor(if can_refresh {
                                    CursorStyle::PointingHand
                                } else {
                                    CursorStyle::Arrow
                                })
                                .opacity(if can_refresh { 1.0 } else { 0.4 })
                                .text_size(px(11.))
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    if !can_refresh {
                                        return;
                                    }
                                    let id = aid_ref.clone();
                                    let _ = this_ref
                                        .update(cx, |w, cx| w.trigger_refresh_quota(id, cx));
                                })
                                .child("刷新"),
                        )
                        .child(if is_validation && can_open_browser {
                            div()
                                .id(SharedString::from(format!("tbl-ver-{}", acc.id)))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded_md()
                                .bg(palette.brand_gradient())
                                .cursor_pointer()
                                .text_size(px(11.))
                                .text_color(palette.primary_fg)
                                .on_click(move |_, _, cx| {
                                    let id = aid_ver.clone();
                                    let _ = this_ver.update(cx, |w, cx| {
                                        w.trigger_verify_account_in_browser(id, cx);
                                    });
                                })
                                .child("过验证")
                                .into_any_element()
                        } else if is_banned && can_open_browser {
                            div()
                                .id(SharedString::from(format!("tbl-app-{}", acc.id)))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.status_err.opacity(0.45))
                                .bg(palette.err_tint)
                                .cursor_pointer()
                                .text_size(px(11.))
                                .text_color(palette.status_err)
                                .on_click(move |_, _, cx| {
                                    let id = aid_app.clone();
                                    let _ = this_app.update(cx, |w, cx| {
                                        w.trigger_open_account_browser(
                                            id,
                                            Some(crate::core::browser::APPEAL_URL.into()),
                                            cx,
                                        );
                                    });
                                })
                                .child("去申诉")
                                .into_any_element()
                        } else {
                            div()
                                .id(SharedString::from(format!("tbl-agy-{}", acc.id)))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded_md()
                                .bg(if can_switch {
                                    palette.brand_gradient()
                                } else {
                                    palette.subtle_bg.into()
                                })
                                .cursor(if can_switch {
                                    CursorStyle::PointingHand
                                } else {
                                    CursorStyle::Arrow
                                })
                                .opacity(if can_switch { 1.0 } else { 0.45 })
                                .text_size(px(11.))
                                .text_color(if can_switch {
                                    palette.primary_fg
                                } else {
                                    palette.text_muted
                                })
                                .on_click(move |_, _, cx| {
                                    if !can_switch {
                                        return;
                                    }
                                    let id = aid_agy.clone();
                                    let _ = this_agy.update(cx, |w, cx| {
                                        w.trigger_switch(id, SwitchTarget::Agy, false, false, cx);
                                    });
                                })
                                .child("切换")
                                .into_any_element()
                        })
                        .child(
                            div()
                                .id(SharedString::from(format!("tbl-dis-{}", acc.id)))
                                .px(px(7.))
                                .py(px(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(if tbl_disabled {
                                    palette.status_ok.opacity(0.45)
                                } else {
                                    palette.border
                                })
                                .bg(if tbl_disabled {
                                    palette.ok_tint
                                } else {
                                    palette.card_solid_bg
                                })
                                .cursor_pointer()
                                .text_size(px(11.))
                                .text_color(if tbl_disabled {
                                    palette.status_ok
                                } else {
                                    palette.text_secondary
                                })
                                .on_click(move |_, _, cx| {
                                    let id = aid_dis.clone();
                                    let _ = this_dis.update(cx, |w, _| {
                                        w.send_cmd(BackendCmd::ToggleAccountDisabled {
                                            account_id: id,
                                            disabled: !tbl_disabled,
                                        });
                                    });
                                })
                                .child(if tbl_disabled { "启用" } else { "停用" }),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("tbl-det-{}", acc.id)))
                                .px(px(7.))
                                .py(px(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .text_size(px(11.))
                                .text_color(palette.text_secondary)
                                .on_click(move |_, window, cx| {
                                    let id = aid_det.clone();
                                    let _ = this_det.update(cx, |w, cx| {
                                        w.open_account_manage_modal(id, window, cx);
                                    });
                                })
                                .child("管理"),
                        ),
                ),
        );
    }

    table
}
