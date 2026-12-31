use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::models::{AccountRecord, BridgeMode, SwitchTarget};
use crate::daemon::BackendCmd;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::layout::zpx;
use crate::ui::palette::Palette;
use crate::ui::widgets::{
    account_avatar_masked, account_avatar_styled_masked, card_menu_item, extract_cpa_quota_groups,
    extract_w_5h_reset_info, extract_w_5h_summary, format_last_used, format_reset_compact_by_mode,
    pill_track, quota_summary_badge, render_cpa_quota_panel, render_inline_note_slot,
    section_card, section_title, status_dot, tier_badge, toggle_switch,
};
use crate::ui::workspace::{
    AccountFilterMenu, AccountModelFilter, AccountSortDir, AccountSortMode, AccountStatusFilter,
    AccountTierFilter, AccountViewMode, AccountsSubTab, CardMenuTarget, InlineNoteTarget,
    Workspace,
};

pub fn render(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let this_sub_list = this.clone();
    let this_sub_relay = this.clone();
    let in_auto_relay = ws.accounts_sub_tab == AccountsSubTab::AutoRelay;
    let sub_track = pill_track(palette)
        .child(
            div()
                .id("sub-acc-list")
                .px(zpx(12.))
                .py(zpx(4.5))
                .rounded_md()
                .bg(if !in_auto_relay {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
                })
                .when(!in_auto_relay, |el| el.shadow(palette.nav_active_shadow()))
                .cursor_pointer()
                .text_size(zpx(12.))
                .font_weight(if !in_auto_relay {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if !in_auto_relay {
                    palette.text_primary
                } else {
                    palette.text_muted
                })
                .on_click(move |_, _, cx| {
                    let _ = this_sub_list.update(cx, |w, cx| {
                        w.accounts_sub_tab = AccountsSubTab::List;
                        cx.notify();
                    });
                })
                .child("账号列表"),
        )
        .child(
            div()
                .id("sub-acc-autorelay")
                .px(zpx(12.))
                .py(zpx(4.5))
                .rounded_md()
                .bg(if in_auto_relay {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
                })
                .when(in_auto_relay, |el| el.shadow(palette.nav_active_shadow()))
                .cursor_pointer()
                .text_size(zpx(12.))
                .font_weight(if in_auto_relay {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if in_auto_relay {
                    palette.text_primary
                } else {
                    palette.text_muted
                })
                .on_click(move |_, _, cx| {
                    let _ = this_sub_relay.update(cx, |w, cx| {
                        w.accounts_sub_tab = AccountsSubTab::AutoRelay;
                        cx.notify();
                    });
                })
                .child("自动接力与巡检"),
        );

    if in_auto_relay {
        return v_flex()
            .size_full()
            .min_h_0()
            .gap(zpx(10.))
            .child(h_flex().w_full().flex_shrink_0().items_center().child(sub_track))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(render_auto_relay_view(ws, this, palette)),
            );
    }

    let filtered = ws.filtered_accounts();
    let this_grid = this.clone();
    let this_table = this.clone();
    let this_import = this.clone();
    let this_batch_import = this.clone();
    let this_relay_order = this.clone();
    let this_refresh_all = this.clone();
    let ordered_count = ws
        .settings
        .auto_switch_order
        .iter()
        .filter(|id| ws.accounts.iter().any(|a| &a.id == *id))
        .count();

    let count_all = ws.accounts.len();

    let header = h_flex()
        .w_full()
        .flex_wrap()
        .mb(zpx(palette.scale(12.)))
        .items_center()
        .justify_between()
        .gap(zpx(palette.scale(12.)))
        .child(
            h_flex()
                .flex_wrap()
                .items_center()
                .gap(zpx(10.))
                .child(sub_track)
                .child(
                    div()
                        .px(zpx(8.))
                        .py(zpx(2.5))
                        .rounded_full()
                        .bg(palette.subtle_bg)
                        .text_size(zpx(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_muted)
                        .child(format!("{} / {}", filtered.len(), count_all)),
                )
                .child(
                    // 网格 / 表格 视图切换分段胶囊（紧贴左侧标题旁）
                    h_flex()
                        .p(zpx(3.))
                        .rounded_lg()
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.border)
                        .gap(zpx(2.))
                        .child(
                            h_flex()
                                .id("btn-view-grid")
                                .items_center()
                                .gap(zpx(4.))
                                .px(zpx(8.))
                                .py(zpx(4.))
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if ws.account_view_mode == AccountViewMode::Grid {
                                    palette.card_solid_bg
                                } else {
                                    Hsla::transparent_black()
                                })
                                .text_size(zpx(11.))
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
                                .gap(zpx(4.))
                                .px(zpx(8.))
                                .py(zpx(4.))
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if ws.account_view_mode == AccountViewMode::Table {
                                    palette.card_solid_bg
                                } else {
                                    Hsla::transparent_black()
                                })
                                .text_size(zpx(11.))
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
                ),
        )
        .child(
            h_flex()
                .flex_wrap()
                .items_center()
                .gap(zpx(8.))
                .child(
                    h_flex()
                        .id("btn-relay-order-modal")
                        .items_center()
                        .gap(zpx(5.))
                        .px(zpx(10.))
                        .py(zpx(6.))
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
                        .text_size(zpx(12.))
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
                        .id("btn-refresh-all-quotas")
                        .items_center()
                        .gap(zpx(5.))
                        .px(zpx(10.))
                        .py(zpx(6.))
                        .rounded_lg()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.card_solid_bg)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_primary)
                        .on_click(move |_, _, cx| {
                            let _ = this_refresh_all.update(cx, |w, cx| {
                                w.set_toast(
                                    crate::ui::workspace::ToastKind::Ok,
                                    "正在一键刷新所有已绑出口账号的配额…",
                                );
                                w.send_cmd(BackendCmd::RefreshAllDueQuotas { force_all: true });
                                cx.notify();
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::RefreshCw,
                            12.5,
                            palette.text_secondary,
                        ))
                        .child("一键刷新"),
                )
                .child(
                    h_flex()
                        .id("btn-acc-batch-export")
                        .items_center()
                        .gap(zpx(5.))
                        .px(zpx(10.))
                        .py(zpx(6.))
                        .rounded_lg()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.card_solid_bg)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_primary)
                        .on_click({
                            let this_export_all = this.clone();
                            move |_, _, cx| {
                                let _ = this_export_all.update(cx, |w, cx| {
                                    w.open_export_filtered_modal(cx);
                                });
                            }
                        })
                        .child(lucide_icon(
                            CatalogIcon::Download,
                            13.,
                            palette.accent_indigo,
                        ))
                        .child("导出"),
                )
                .child(
                    h_flex()
                        .id("btn-acc-batch-import")
                        .items_center()
                        .gap(zpx(5.))
                        .px(zpx(10.))
                        .py(zpx(6.))
                        .rounded_lg()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.card_solid_bg)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .text_size(zpx(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_primary)
                        .on_click(move |_, window, cx| {
                            let _ = this_batch_import.update(cx, |w, cx| {
                                w.open_import_modal(window, cx);
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::FolderInput,
                            13.,
                            palette.accent_indigo,
                        ))
                        .child("批量导入"),
                )
                .child(
                    h_flex()
                        .id("btn-acc-import")
                        .items_center()
                        .gap(zpx(5.))
                        .px(zpx(11.))
                        .py(zpx(6.))
                        .rounded_lg()
                        .bg(palette.primary_bg)
                        .cursor_pointer()
                        .shadow(palette.button_shadow())
                        .text_size(zpx(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.primary_fg)
                        .on_click(move |_, window, cx| {
                            let _ = this_import.update(cx, |w, cx| w.open_oauth_modal(window, cx));
                        })
                        .child(lucide_icon(CatalogIcon::Plus, 13., palette.primary_fg))
                        .child("添加账号"),
                ),
        );

    let filter_bar = render_account_filter_bar(ws, this, palette);
    let sort_mode = ws.account_sort_mode();
    let is_custom_sort = sort_mode == AccountSortMode::Custom;
    let total_filtered = filtered.len();
    let this_banner_reset = this.clone();
    let custom_sort_banner = (is_custom_sort && !filtered.is_empty()).then(|| {
        h_flex()
            .id("acc-custom-sort-banner")
            .w_full()
            .mb(zpx(10.))
            .px(zpx(12.))
            .py(zpx(7.))
            .rounded_xl()
            .bg(palette.indigo_tint)
            .border_1()
            .border_color(palette.accent_indigo.opacity(0.28))
            .items_center()
            .justify_between()
            .gap(zpx(10.))
            .flex_wrap()
            .child(
                h_flex()
                    .items_center()
                    .gap(zpx(6.))
                    .min_w_0()
                    .child(lucide_icon(
                        CatalogIcon::ListOrdered,
                        12.5,
                        palette.accent_indigo,
                    ))
                    .child(
                        div()
                            .text_size(zpx(11.5))
                            .text_color(palette.text_secondary)
                            .child("自定义排序已开启 · 点击卡片或列表行的「置顶 / 上移 / 下移」调整顺位并自动保存（新导入账号默认排在末尾，筛选与隐私遮蔽同步生效）"),
                    ),
            )
            .child(
                h_flex()
                    .id("acc-custom-sort-banner-reset")
                    .flex_shrink_0()
                    .h(zpx(24.))
                    .px(zpx(8.))
                    .gap(zpx(4.))
                    .items_center()
                    .rounded_lg()
                    .border_1()
                    .border_color(palette.accent_indigo.opacity(0.35))
                    .bg(palette.card_solid_bg)
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.subtle_bg))
                    .text_size(zpx(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.accent_indigo)
                    .on_click(move |_, _, cx| {
                        let _ = this_banner_reset.update(cx, |w, cx| {
                            w.reset_account_custom_order(cx);
                        });
                    })
                    .child(lucide_icon(
                        CatalogIcon::RotateCcw,
                        11.,
                        palette.accent_indigo,
                    ))
                    .child("恢复默认排序"),
            )
    });

    let body: AnyElement = if filtered.is_empty() {
        let has_filter = ws.has_active_account_filters();
        let this_reset_flt = this.clone();
        v_flex()
            .id("accounts-empty-state")
            .test_support()
            .w_full()
            .p(zpx(42.))
            .gap(zpx(10.))
            .rounded_2xl()
            .border_1()
            .border_dashed()
            .border_color(palette.border)
            .bg(palette.card_bg)
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(zpx(46.))
                    .rounded_2xl()
                    .bg(palette.subtle_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(lucide_icon(CatalogIcon::Users, 22., palette.text_muted)),
            )
            .child(
                div()
                    .text_size(zpx(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.text_primary)
                    .child(if has_filter {
                        "当前筛选无匹配账号"
                    } else {
                        "暂无账号"
                    }),
            )
            .child(if has_filter {
                div()
                    .id("btn-acc-reset-filter")
                    .px(zpx(12.))
                    .py(zpx(5.5))
                    .rounded_lg()
                    .bg(palette.subtle_bg)
                    .border_1()
                    .border_color(palette.border_strong)
                    .cursor_pointer()
                    .text_size(zpx(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.text_primary)
                    .on_click(move |_, window, cx| {
                        let _ = this_reset_flt.update(cx, |w, cx| {
                            w.account_status_filter = AccountStatusFilter::All;
                            w.account_model_filter = AccountModelFilter::All;
                            w.account_tier_filter = AccountTierFilter::All;
                            w.account_filter_menu = None;
                            w.search_query.clear();
                            w.search_input
                                .update(cx, |s, cx| s.set_value("", window, cx));
                            cx.notify();
                        });
                    })
                    .child("清空筛选")
                    .into_any_element()
            } else {
                div()
                    .text_size(zpx(12.))
                    .text_color(palette.text_muted)
                    .child("点击右上角「添加账号」通过 OAuth 或 Refresh Token 添加")
                    .into_any_element()
            })
            .into_any_element()
    } else if ws.account_view_mode == AccountViewMode::Table {
        render_table_view(ws, &filtered, this, palette).into_any_element()
    } else {
        // 响应式多列白玻璃网格（1 / 2 / 3 / 4 列，详情居中弹窗不挤压重排）
        let cols = ws.layout.account_cols();
        let mut grid = v_flex().w_full().gap(zpx(palette.scale(12.))).pb(zpx(10.));
        for (row_idx, chunk) in filtered.chunks(cols).enumerate() {
            let mut row = h_flex()
                .w_full()
                .gap(zpx(palette.scale(12.)))
                .items_stretch();
            for (col_idx, acc) in chunk.iter().enumerate() {
                let global_idx = row_idx * cols + col_idx;
                let custom_pos = is_custom_sort.then_some((global_idx, total_filtered));
                row = row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(render_account_card(ws, acc, custom_pos, this, palette)),
                );
            }
            for _ in chunk.len()..cols {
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
        .when_some(custom_sort_banner, |el, b| el.child(b))
        .child(
            div()
                .id("accounts-scroll")
                .test_support()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pr(zpx(4.))
                .child(body),
        )
}

/// 紧凑多维组合筛选栏：「高配可用」一键预设 + 模型 / 状态 / 等级三个下拉菜单 + 搜索框。
fn render_account_filter_bar(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let flagship_active = ws.is_flagship_preset_active();
    let flagship_count = ws.count_accounts_for(
        false,
        AccountStatusFilter::Healthy,
        AccountModelFilter::Advanced,
        AccountTierFilter::All,
    );
    let starred_active = ws.account_starred_only;
    let starred_count = ws.accounts.iter().filter(|a| a.starred).count();
    let this_preset = this.clone();
    let this_starred = this.clone();

    let starred_btn = h_flex()
        .id("acc-flt-starred")
        .test_support()
        .h(zpx(30.))
        .px(zpx(10.))
        .gap(zpx(5.))
        .items_center()
        .rounded_lg()
        .border_1()
        .border_color(if starred_active {
            palette.status_warn.opacity(0.5)
        } else {
            palette.border
        })
        .bg(if starred_active {
            palette.warn_tint
        } else {
            palette.card_solid_bg
        })
        .cursor_pointer()
        .hover(|s| {
            s.bg(if starred_active {
                palette.warn_tint
            } else {
                palette.subtle_bg
            })
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_click(move |_, _, cx| {
            let _ = this_starred.update(cx, |w, cx| {
                w.account_filter_menu = None;
                w.account_starred_only = !w.account_starred_only;
                cx.notify();
            });
        })
        .child(lucide_icon(
            CatalogIcon::Star,
            12.,
            if starred_active {
                palette.status_warn
            } else {
                palette.text_secondary
            },
        ))
        .child(
            div()
                .text_size(zpx(12.))
                .font_weight(if starred_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if starred_active {
                    palette.status_warn
                } else {
                    palette.text_primary
                })
                .child("收藏"),
        )
        .child(
            div()
                .px(zpx(5.5))
                .py(zpx(0.5))
                .rounded_full()
                .bg(if starred_active {
                    palette.status_warn.opacity(0.16)
                } else {
                    palette.subtle_bg
                })
                .text_size(zpx(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(if starred_active {
                    palette.status_warn
                } else {
                    palette.text_muted
                })
                .child(starred_count.to_string()),
        );

    let preset_btn = h_flex()
        .id("acc-flt-preset-flagship")
        .test_support()
        .h(zpx(30.))
        .px(zpx(10.))
        .gap(zpx(5.))
        .items_center()
        .rounded_lg()
        .border_1()
        .border_color(if flagship_active {
            palette.status_ok.opacity(0.45)
        } else {
            palette.border
        })
        .bg(if flagship_active {
            palette.ok_tint
        } else {
            palette.card_solid_bg
        })
        .cursor_pointer()
        .hover(|s| {
            s.bg(if flagship_active {
                palette.ok_tint
            } else {
                palette.subtle_bg
            })
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_click(move |_, _, cx| {
            let _ = this_preset.update(cx, |w, cx| {
                w.account_filter_menu = None;
                if w.is_flagship_preset_active() {
                    w.account_status_filter = AccountStatusFilter::All;
                    w.account_model_filter = AccountModelFilter::All;
                    w.account_tier_filter = AccountTierFilter::All;
                } else {
                    w.account_status_filter = AccountStatusFilter::Healthy;
                    w.account_model_filter = AccountModelFilter::Advanced;
                    w.account_tier_filter = AccountTierFilter::All;
                }
                cx.notify();
            });
        })
        .child(lucide_icon(
            CatalogIcon::Sparkles,
            12.,
            if flagship_active {
                palette.status_ok
            } else {
                palette.text_secondary
            },
        ))
        .child(
            div()
                .text_size(zpx(12.))
                .font_weight(if flagship_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if flagship_active {
                    palette.status_ok
                } else {
                    palette.text_primary
                })
                .child("高配可用"),
        )
        .child(
            div()
                .px(zpx(5.5))
                .py(zpx(0.5))
                .rounded_full()
                .bg(if flagship_active {
                    palette.status_ok.opacity(0.14)
                } else {
                    palette.subtle_bg
                })
                .text_size(zpx(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(if flagship_active {
                    palette.status_ok
                } else {
                    palette.text_muted
                })
                .child(flagship_count.to_string()),
        );

    let render_menu_row = |id: &'static str,
                           label: &'static str,
                           cnt: usize,
                           selected: bool,
                           on_pick: Box<dyn Fn(&mut Workspace, &mut Context<Workspace>)>|
     -> AnyElement {
        let this_pick = this.clone();
        h_flex()
            .id(id)
            .w_full()
            .h(zpx(30.))
            .px(zpx(8.))
            .rounded_lg()
            .items_center()
            .justify_between()
            .gap(zpx(10.))
            .cursor_pointer()
            .bg(if selected {
                palette.subtle_bg
            } else {
                Hsla::transparent_black()
            })
            .hover(|s| s.bg(palette.subtle_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(move |_, _, cx| {
                let _ = this_pick.update(cx, |w, cx| {
                    on_pick(w, cx);
                    w.account_filter_menu = None;
                    cx.notify();
                });
            })
            .child(
                h_flex()
                    .items_center()
                    .gap(zpx(6.))
                    .min_w_0()
                    .child(if selected {
                        lucide_icon(CatalogIcon::Check, 12., palette.text_primary)
                            .into_any_element()
                    } else {
                        div().w(zpx(12.)).into_any_element()
                    })
                    .child(
                        div()
                            .text_size(zpx(12.))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if selected {
                                palette.text_primary
                            } else {
                                palette.text_secondary
                            })
                            .truncate()
                            .child(label),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(zpx(11.))
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if cnt == 0 {
                        palette.text_faint
                    } else {
                        palette.text_muted
                    })
                    .child(cnt.to_string()),
            )
            .into_any_element()
    };

    let render_dropdown = |trigger_id: &'static str,
                           menu_kind: AccountFilterMenu,
                           prefix: &'static str,
                           current_label: &'static str,
                           is_filtered: bool,
                           menu_width: f32,
                           rows: Vec<AnyElement>|
     -> AnyElement {
        let is_open = ws.account_filter_menu == Some(menu_kind);
        let this_toggle = this.clone();
        let active_style = is_filtered || is_open;

        div()
            .relative()
            .child(
                h_flex()
                    .id(trigger_id)
                    .test_support()
                    .h(zpx(30.))
                    .px(zpx(10.))
                    .gap(zpx(5.))
                    .items_center()
                    .rounded_lg()
                    .border_1()
                    .border_color(if active_style {
                        palette.border_strong
                    } else {
                        palette.border
                    })
                    .bg(if active_style {
                        palette.subtle_bg
                    } else {
                        palette.card_solid_bg
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.subtle_bg))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(move |_, _, cx| {
                        let _ = this_toggle.update(cx, |w, cx| {
                            w.account_filter_menu = if w.account_filter_menu == Some(menu_kind) {
                                None
                            } else {
                                Some(menu_kind)
                            };
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .text_size(zpx(11.5))
                            .text_color(palette.text_muted)
                            .child(prefix),
                    )
                    .child(
                        div()
                            .text_size(zpx(12.))
                            .font_weight(if is_filtered {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if is_filtered {
                                palette.text_primary
                            } else {
                                palette.text_secondary
                            })
                            .child(current_label),
                    )
                    .child(lucide_icon(
                        if is_open {
                            CatalogIcon::ChevronUp
                        } else {
                            CatalogIcon::ChevronDown
                        },
                        12.,
                        palette.text_muted,
                    )),
            )
            .when(is_open, |el| {
                let mut panel = v_flex()
                    .w(zpx(menu_width))
                    .p(zpx(5.))
                    .gap(zpx(2.))
                    .rounded_xl()
                    .bg(palette.card_solid_bg)
                    .border_1()
                    .border_color(palette.border_strong)
                    .shadow(palette.card_shadow(true))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    });
                for r in rows {
                    panel = panel.child(r);
                }
                el.child(
                    div()
                        .absolute()
                        .top_full()
                        .left_0()
                        .mt(zpx(5.))
                        .child(deferred(panel).with_priority(10)),
                )
            })
            .into_any_element()
    };

    let divider = || {
        div()
            .w_full()
            .h(px(1.))
            .my(zpx(3.))
            .bg(palette.border)
            .into_any_element()
    };

    let cur_starred = ws.account_starred_only;
    let cur_status = ws.account_status_filter;
    let cur_model = ws.account_model_filter;
    let cur_tier = ws.account_tier_filter;
    let cur_sort = ws.account_sort_mode();
    let cur_sort_dir = ws.account_sort_dir();
    let has_custom_order = !ws.settings.account_custom_order.is_empty();

    // 模型下拉菜单（按模型价值分层：综合高配 / 具体模型 / 无高级模型）
    let model_row = |id: &'static str, m: AccountModelFilter| {
        let cnt = ws.count_accounts_for(cur_starred, cur_status, m, cur_tier);
        render_menu_row(
            id,
            m.label(),
            cnt,
            cur_model == m,
            Box::new(move |w, _| w.account_model_filter = m),
        )
    };
    let model_dropdown = render_dropdown(
        "acc-flt-menu-model",
        AccountFilterMenu::Model,
        "模型",
        cur_model.short_label(),
        cur_model != AccountModelFilter::All,
        244.,
        vec![
            model_row("acc-m-all", AccountModelFilter::All),
            model_row("acc-m-adv", AccountModelFilter::Advanced),
            model_row("acc-m-g4", AccountModelFilter::G4Flagship),
            divider(),
            model_row("acc-m-carbon", AccountModelFilter::G4Carbon),
            model_row("acc-m-neon", AccountModelFilter::G4Neon),
            model_row("acc-m-argon", AccountModelFilter::G4Argon),
            model_row("acc-m-claude", AccountModelFilter::Claude),
            divider(),
            model_row("acc-m-none", AccountModelFilter::NoAdvanced),
        ],
    );

    // 状态下拉菜单
    let status_row = |id: &'static str, s: AccountStatusFilter| {
        let cnt = ws.count_accounts_for(cur_starred, s, cur_model, cur_tier);
        render_menu_row(
            id,
            s.label(),
            cnt,
            cur_status == s,
            Box::new(move |w, _| w.account_status_filter = s),
        )
    };
    let status_dropdown = render_dropdown(
        "acc-flt-menu-status",
        AccountFilterMenu::Status,
        "状态",
        cur_status.short_label(),
        cur_status != AccountStatusFilter::All,
        186.,
        vec![
            status_row("acc-s-all", AccountStatusFilter::All),
            status_row("acc-s-healthy", AccountStatusFilter::Healthy),
            status_row("acc-s-unbound", AccountStatusFilter::Unbound),
            divider(),
            status_row("acc-s-issue", AccountStatusFilter::Issue),
            status_row("acc-s-validation", AccountStatusFilter::Validation),
            status_row("acc-s-location", AccountStatusFilter::Location),
            status_row("acc-s-banned", AccountStatusFilter::Banned),
            divider(),
            status_row("acc-s-disabled", AccountStatusFilter::Disabled),
        ],
    );

    // 等级下拉菜单
    let tier_row = |id: &'static str, t: AccountTierFilter| {
        let cnt = ws.count_accounts_for(cur_starred, cur_status, cur_model, t);
        render_menu_row(
            id,
            t.label(),
            cnt,
            cur_tier == t,
            Box::new(move |w, _| w.account_tier_filter = t),
        )
    };
    let tier_dropdown = render_dropdown(
        "acc-flt-menu-tier",
        AccountFilterMenu::Tier,
        "等级",
        cur_tier.short_label(),
        cur_tier != AccountTierFilter::All,
        148.,
        vec![
            tier_row("acc-t-all", AccountTierFilter::All),
            tier_row("acc-t-ultra", AccountTierFilter::Ultra),
            tier_row("acc-t-pro", AccountTierFilter::Pro),
            tier_row("acc-t-free", AccountTierFilter::Free),
        ],
    );

    // 排序下拉菜单（智能 / 自定义 / 5H 刷新时间 / 周额刷新时间）
    let render_sort_row = |id: &'static str, mode: AccountSortMode| -> AnyElement {
        let selected = cur_sort == mode;
        let this_pick = this.clone();
        h_flex()
            .id(id)
            .test_support()
            .w_full()
            .h(zpx(30.))
            .px(zpx(8.))
            .rounded_lg()
            .items_center()
            .justify_between()
            .gap(zpx(8.))
            .cursor_pointer()
            .bg(if selected {
                palette.subtle_bg
            } else {
                Hsla::transparent_black()
            })
            .hover(|s| s.bg(palette.subtle_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(move |_, _, cx| {
                let _ = this_pick.update(cx, |w, cx| {
                    w.set_account_sort_mode(mode, cx);
                    w.account_filter_menu = None;
                    cx.notify();
                });
            })
            .child(
                h_flex()
                    .items_center()
                    .gap(zpx(6.))
                    .min_w_0()
                    .child(if selected {
                        lucide_icon(CatalogIcon::Check, 12., palette.text_primary)
                            .into_any_element()
                    } else {
                        div().w(zpx(12.)).into_any_element()
                    })
                    .child(
                        div()
                            .text_size(zpx(12.))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if selected {
                                palette.text_primary
                            } else {
                                palette.text_secondary
                            })
                            .truncate()
                            .child(mode.label()),
                    ),
            )
            .when(mode == AccountSortMode::Custom && has_custom_order, |el| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_size(zpx(10.5))
                        .text_color(palette.text_muted)
                        .child("已记忆"),
                )
            })
            .into_any_element()
    };

    let mut sort_rows: Vec<AnyElement> = vec![
        render_sort_row("acc-sort-smart", AccountSortMode::Smart),
        render_sort_row("acc-sort-custom", AccountSortMode::Custom),
        divider(),
        render_sort_row("acc-sort-reset-5h", AccountSortMode::Reset5h),
        render_sort_row("acc-sort-reset-weekly", AccountSortMode::ResetWeekly),
    ];
    if cur_sort == AccountSortMode::Custom || has_custom_order {
        let this_reset_sort = this.clone();
        sort_rows.push(divider());
        sort_rows.push(
            h_flex()
                .id("acc-sort-reset-menu-item")
                .test_support()
                .w_full()
                .h(zpx(28.))
                .px(zpx(8.))
                .rounded_lg()
                .items_center()
                .gap(zpx(6.))
                .cursor_pointer()
                .hover(|s| s.bg(palette.subtle_bg))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(move |_, _, cx| {
                    let _ = this_reset_sort.update(cx, |w, cx| {
                        w.account_filter_menu = None;
                        w.reset_account_custom_order(cx);
                    });
                })
                .child(lucide_icon(
                    CatalogIcon::RotateCcw,
                    11.5,
                    palette.text_muted,
                ))
                .child(
                    div()
                        .text_size(zpx(11.5))
                        .text_color(palette.text_secondary)
                        .child("清空顺位并恢复默认"),
                )
                .into_any_element(),
        );
    }
    let sort_dropdown = render_dropdown(
        "acc-flt-menu-sort",
        AccountFilterMenu::Sort,
        "排序",
        cur_sort.short_label(),
        cur_sort != AccountSortMode::Smart,
        186.,
        sort_rows,
    );

    let this_dir = this.clone();
    let sort_dir_btn = cur_sort.supports_direction().then(|| {
        h_flex()
            .id("acc-sort-dir-toggle")
            .test_support()
            .h(zpx(30.))
            .px(zpx(9.))
            .gap(zpx(4.))
            .items_center()
            .rounded_lg()
            .border_1()
            .border_color(palette.accent_indigo.opacity(0.4))
            .bg(palette.indigo_tint)
            .cursor_pointer()
            .hover(|s| s.border_color(palette.accent_indigo))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(move |_, _, cx| {
                let _ = this_dir.update(cx, |w, cx| {
                    w.account_filter_menu = None;
                    w.toggle_account_sort_dir(cx);
                });
            })
            .child(lucide_icon(
                if cur_sort_dir == AccountSortDir::Asc {
                    CatalogIcon::ChevronUp
                } else {
                    CatalogIcon::ChevronDown
                },
                12.,
                palette.accent_indigo,
            ))
            .child(
                div()
                    .text_size(zpx(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.accent_indigo)
                    .child(cur_sort_dir.reset_label()),
            )
    });

    let this_reset_custom_pill = this.clone();
    let sort_reset_custom_pill = (cur_sort == AccountSortMode::Custom).then(|| {
        h_flex()
            .id("acc-sort-reset-custom")
            .test_support()
            .h(zpx(30.))
            .px(zpx(9.))
            .gap(zpx(4.))
            .items_center()
            .rounded_lg()
            .border_1()
            .border_color(palette.border)
            .bg(palette.card_solid_bg)
            .cursor_pointer()
            .hover(|s| s.bg(palette.subtle_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(move |_, _, cx| {
                let _ = this_reset_custom_pill.update(cx, |w, cx| {
                    w.account_filter_menu = None;
                    w.reset_account_custom_order(cx);
                });
            })
            .child(lucide_icon(
                CatalogIcon::RotateCcw,
                11.,
                palette.text_secondary,
            ))
            .child(
                div()
                    .text_size(zpx(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.text_secondary)
                    .child("恢复默认"),
            )
    });

    let has_filters = ws.has_active_account_filters();
    let this_reset = this.clone();

    h_flex()
        .w_full()
        .flex_wrap()
        .mb(zpx(12.))
        .items_center()
        .justify_between()
        .gap(zpx(10.))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .flex_wrap()
                .items_center()
                .gap(zpx(7.))
                .child(preset_btn)
                .child(starred_btn)
                .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(palette.border))
                .child(model_dropdown)
                .child(status_dropdown)
                .child(tier_dropdown)
                .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(palette.border))
                .child(sort_dropdown)
                .when_some(sort_dir_btn, |el, b| el.child(b))
                .when_some(sort_reset_custom_pill, |el, b| el.child(b))
                .when(has_filters, |el| {
                    el.child(
                        h_flex()
                            .id("acc-flt-reset-inline")
                            .h(zpx(28.))
                            .px(zpx(8.))
                            .gap(zpx(4.))
                            .items_center()
                            .rounded_lg()
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.subtle_bg))
                            .text_size(zpx(11.5))
                            .text_color(palette.text_muted)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(move |_, window, cx| {
                                let _ = this_reset.update(cx, |w, cx| {
                                    w.account_starred_only = false;
                                    w.account_status_filter = AccountStatusFilter::All;
                                    w.account_model_filter = AccountModelFilter::All;
                                    w.account_tier_filter = AccountTierFilter::All;
                                    w.account_filter_menu = None;
                                    if !w.search_query.is_empty() {
                                        w.search_query.clear();
                                        w.search_input
                                            .update(cx, |s, cx| s.set_value("", window, cx));
                                    }
                                    cx.notify();
                                });
                            })
                            .child(lucide_icon(
                                CatalogIcon::RotateCcw,
                                11.,
                                palette.text_muted,
                            ))
                            .child("重置"),
                    )
                }),
        )
        .child(ws.render_search_box(this, palette))
}

fn render_account_card(
    ws: &Workspace,
    acc: &AccountRecord,
    custom_pos: Option<(usize, usize)>,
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
        .is_some_and(|q| q.is_validation_required());
    let is_location = acc
        .quota
        .as_ref()
        .is_some_and(|q| q.is_location_restricted());
    let is_starred = acc.starred;
    let ban_probe_armed = ws.ban_probe_confirm_account_id.as_deref() == Some(&acc.id);
    let weekly_anchor_armed = ws.weekly_anchor_confirm_account_id.as_deref() == Some(&acc.id);
    let has_bound_browser = ws.has_bound_browser_dir(acc);
    let is_muted = acc.disabled || is_banned;
    let can_refresh =
        proxy.is_some_and(|p| p.enabled && p.hk_redirected != Some(true)) && !acc.disabled;
    let can_open_browser = proxy.is_some_and(|p| p.enabled && p.hk_redirected != Some(true));
    let can_switch = can_refresh && !has_issue;
    let can_anchor_weekly = can_switch;
    let can_switch_ide = can_switch && !is_active;
    let ide_armed = ws.is_ide_switch_armed(&acc.id);
    let is_refreshing = ws.refreshing_accounts.contains(&acc.id);
    let is_switching = ws.switching_account.as_deref() == Some(&acc.id);

    let (w_pct, h_pct) = extract_w_5h_summary(acc);
    let cpa_groups = extract_cpa_quota_groups(acc);
    let cooldown = format_last_used(acc.last_used_at, ws.settings.switch_cooldown_minutes);

    let aid_detail = acc.id.clone();
    let aid_detail2 = acc.id.clone();
    let aid_refresh = acc.id.clone();
    let aid_agy = acc.id.clone();
    let aid_classic = acc.id.clone();
    let aid_browser = acc.id.clone();
    let aid_verify = acc.id.clone();
    let aid_appeal = acc.id.clone();
    let aid_region = acc.id.clone();
    let aid_probe_ban = acc.id.clone();
    let aid_anchor_weekly = acc.id.clone();
    let aid_star = acc.id.clone();
    let aid_export = acc.id.clone();
    let aid_toggle_disable = acc.id.clone();
    let aid_menu = acc.id.clone();
    let aid_note_menu = acc.id.clone();
    let menu_open = ws.open_card_menu.as_ref()
        == Some(&CardMenuTarget::Account(acc.id.clone()));
    let is_browser_running = ws.is_account_browser_running(acc);
    let _ = has_bound_browser;
    let currently_disabled = acc.disabled;
    let this_detail = this.clone();
    let this_detail2 = this.clone();
    let this_refresh = this.clone();
    let this_agy = this.clone();
    let this_classic = this.clone();
    let this_browser = this.clone();
    let this_verify = this.clone();
    let this_appeal = this.clone();
    let this_region = this.clone();
    let this_probe_ban = this.clone();
    let this_anchor_weekly = this.clone();
    let this_star = this.clone();
    let this_export = this.clone();
    let this_toggle_disable = this.clone();
    let this_menu = this.clone();
    let this_note_menu = this.clone();

    let mut card = v_flex()
        .id(SharedString::from(format!("acc-card-{}", acc.id)))
        .relative()
        .size_full()
        .p(zpx(15.))
        .gap(zpx(10.))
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

    // 自定义排序模式：卡片顶部轻量顺位条（置顶 / 上移 / 下移，不涉及邮箱与备注，隐私遮蔽完整生效）
    if let Some((idx, total)) = custom_pos {
        let can_up = idx > 0;
        let can_down = idx + 1 < total;
        let aid_top = acc.id.clone();
        let aid_up = acc.id.clone();
        let aid_down = acc.id.clone();
        let this_top = this.clone();
        let this_up = this.clone();
        let this_down = this.clone();
        card = card.child(
            h_flex()
                .w_full()
                .pb(zpx(8.))
                .border_b_1()
                .border_color(palette.divider)
                .items_center()
                .justify_between()
                .gap(zpx(6.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(zpx(5.))
                        .child(
                            div()
                                .px(zpx(6.5))
                                .py(zpx(1.5))
                                .rounded_md()
                                .bg(palette.indigo_tint)
                                .border_1()
                                .border_color(palette.accent_indigo.opacity(0.32))
                                .text_size(zpx(10.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.accent_indigo)
                                .child(format!("#{}", idx + 1)),
                        )
                        .child(
                            div()
                                .text_size(zpx(10.5))
                                .text_color(palette.text_muted)
                                .child("自定义顺位"),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(zpx(4.))
                        .child(
                            div()
                                .id(SharedString::from(format!("acc-move-top-{}", acc.id)))
                                .px(zpx(6.5))
                                .py(zpx(2.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.card_solid_bg)
                                .cursor(if can_up {
                                    CursorStyle::PointingHand
                                } else {
                                    CursorStyle::Arrow
                                })
                                .opacity(if can_up { 1.0 } else { 0.35 })
                                .hover(|s| if can_up { s.bg(palette.subtle_bg) } else { s })
                                .text_size(zpx(10.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    if !can_up {
                                        return;
                                    }
                                    let id = aid_top.clone();
                                    let _ = this_top.update(cx, |w, cx| {
                                        w.move_account_custom_order_to_top(&id, cx);
                                    });
                                })
                                .child("置顶"),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("acc-move-up-{}", acc.id)))
                                .items_center()
                                .justify_center()
                                .size(zpx(22.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.card_solid_bg)
                                .cursor(if can_up {
                                    CursorStyle::PointingHand
                                } else {
                                    CursorStyle::Arrow
                                })
                                .opacity(if can_up { 1.0 } else { 0.35 })
                                .hover(|s| if can_up { s.bg(palette.subtle_bg) } else { s })
                                .on_click(move |_, _, cx| {
                                    if !can_up {
                                        return;
                                    }
                                    let id = aid_up.clone();
                                    let _ = this_up.update(cx, |w, cx| {
                                        w.move_account_custom_order(&id, -1, cx);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::ChevronUp,
                                    12.,
                                    palette.text_secondary,
                                )),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("acc-move-down-{}", acc.id)))
                                .items_center()
                                .justify_center()
                                .size(zpx(22.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.card_solid_bg)
                                .cursor(if can_down {
                                    CursorStyle::PointingHand
                                } else {
                                    CursorStyle::Arrow
                                })
                                .opacity(if can_down { 1.0 } else { 0.35 })
                                .hover(|s| if can_down { s.bg(palette.subtle_bg) } else { s })
                                .on_click(move |_, _, cx| {
                                    if !can_down {
                                        return;
                                    }
                                    let id = aid_down.clone();
                                    let _ = this_down.update(cx, |w, cx| {
                                        w.move_account_custom_order(&id, 1, cx);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::ChevronDown,
                                    12.,
                                    palette.text_secondary,
                                )),
                        ),
                ),
        );
    }

    // 1. 顶部身份行：头像 + 邮箱/CLI 别名 + 状态徽章（右侧收纳星标与配额汇总胶囊，时间戳上移至徽章行末）
    let mut badges = h_flex().w_full().items_center().gap(zpx(5.)).flex_wrap();
    badges = badges.child(tier_badge(acc.tier_label(), palette));
    if is_active {
        badges = badges.child(
            h_flex()
                .items_center()
                .gap(zpx(4.))
                .px(zpx(7.))
                .py(zpx(1.5))
                .rounded_full()
                .bg(palette.ok_tint)
                .child(status_dot(palette.status_ok, true, 5.5))
                .child(
                    div()
                        .text_size(zpx(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.status_ok)
                        .child("生效中"),
                ),
        );
    }
    if acc.disabled {
        badges = badges.child(
            div()
                .px(zpx(6.))
                .py(zpx(1.5))
                .rounded_full()
                .bg(palette.err_tint)
                .text_size(zpx(10.))
                .text_color(palette.status_err)
                .child("已禁用"),
        );
    } else if let Some(ref q) = acc.quota {
        if let Some(badge_label) = q.short_issue_badge() {
            let is_warn = badge_label == "需验证" || badge_label == "地区受限";
            badges = badges.child(
                div()
                    .px(zpx(6.))
                    .py(zpx(1.5))
                    .rounded_full()
                    .bg(if is_warn {
                        palette.warn_tint
                    } else {
                        palette.err_tint
                    })
                    .text_size(zpx(10.))
                    .text_color(if is_warn {
                        palette.status_warn
                    } else {
                        palette.status_err
                    })
                    .child(badge_label),
            );
            if badge_label == "地区受限" && q.is_validation_required() {
                badges = badges.child(
                    div()
                        .px(zpx(6.))
                        .py(zpx(1.5))
                        .rounded_full()
                        .bg(palette.warn_tint)
                        .text_size(zpx(10.))
                        .text_color(palette.status_warn)
                        .child("需验证"),
                );
            }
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
                .px(zpx(6.))
                .py(zpx(1.5))
                .rounded_md()
                .bg(palette.indigo_tint)
                .border_1()
                .border_color(palette.accent_indigo.opacity(0.32))
                .text_size(zpx(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.accent_indigo)
                .child(format!("编排 #{qpos}")),
        );
    }
    if is_browser_running {
        badges = badges.child(
            h_flex()
                .items_center()
                .gap(zpx(3.5))
                .px(zpx(6.))
                .py(zpx(1.5))
                .rounded_full()
                .bg(palette.ok_tint)
                .child(status_dot(palette.status_ok, true, 4.5))
                .child(
                    div()
                        .text_size(zpx(9.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.status_ok)
                        .child("浏览器在线"),
                ),
        );
    }
    let cli_alias_tag: Option<String> = {
        let a = acc.cli_alias.trim();
        if a.is_empty() {
            None
        } else if ws.settings.cli_override_agy {
            Some(format!("agy-{a}"))
        } else {
            Some(format!("agyr-{a}"))
        }
    };
    badges = badges.child(
        h_flex()
            .ml_auto()
            .flex_shrink_0()
            .items_center()
            .gap(zpx(3.5))
            .child(lucide_icon(CatalogIcon::Clock, 10., palette.text_faint))
            .child(
                div()
                    .text_size(zpx(10.))
                    .text_color(palette.text_faint)
                    .child(cooldown.0),
            ),
    );

    card = card.child(
        h_flex()
            .w_full()
            .items_start()
            .justify_between()
            .gap(zpx(8.))
            .child(
                h_flex()
                    .items_center()
                    .gap(zpx(10.))
                    .min_w_0()
                    .flex_1()
                    .child(account_avatar_styled_masked(
                        &acc.email,
                        acc.tier_label(),
                        is_muted,
                        ws.is_privacy_masked(),
                        38.,
                        palette,
                    ))
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap(zpx(4.))
                            .child(
                                h_flex()
                                    .w_full()
                                    .min_w_0()
                                    .items_center()
                                    .gap(zpx(6.))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_shrink_1()
                                            .text_size(zpx(13.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if is_muted {
                                                palette.text_muted
                                            } else {
                                                palette.text_primary
                                            })
                                            .truncate()
                                            .child(ws.display_email(&acc.email)),
                                    )
                                    .when_some(cli_alias_tag, |el, tag| {
                                        el.child(
                                            div()
                                                .flex_shrink_0()
                                                .px(zpx(5.5))
                                                .py(zpx(1.))
                                                .rounded_sm()
                                                .bg(palette.subtle_bg)
                                                .border_1()
                                                .border_color(palette.border)
                                                .text_size(zpx(9.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.text_secondary)
                                                .child(tag),
                                        )
                                    }),
                            )
                            .child(badges),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(zpx(5.))
                    .when(!is_muted && cpa_groups.is_empty(), |el| {
                        el.child(quota_summary_badge(w_pct, h_pct, palette))
                    })
                    .child(
                        h_flex()
                            .id(SharedString::from(format!("acc-toggle-star-{}", acc.id)))
                            .items_center()
                            .justify_center()
                            .size(zpx(26.))
                            .rounded_lg()
                            .border_1()
                            .border_color(if is_starred {
                                palette.status_warn.opacity(0.55)
                            } else {
                                palette.border
                            })
                            .bg(if is_starred {
                                palette.warn_tint
                            } else {
                                palette.card_solid_bg
                            })
                            .cursor_pointer()
                            .hover(|s| {
                                s.bg(if is_starred {
                                    palette.warn_tint
                                } else {
                                    palette.subtle_bg
                                })
                            })
                            .on_click(move |_, _, cx| {
                                let a = aid_star.clone();
                                let _ = this_star.update(cx, |w, cx| {
                                    w.toggle_account_starred(a, cx);
                                });
                            })
                            .child(lucide_icon(
                                CatalogIcon::Star,
                                12.5,
                                if is_starred {
                                    palette.status_warn
                                } else {
                                    palette.text_muted
                                },
                            )),
                    ),
            ),
    );

    // 2. 独立备注槽位（复用 SQLite notes，支持原地快捷编辑与隐私遮蔽只读锁）
    card = card.child(render_inline_note_slot(
        ws,
        InlineNoteTarget::Account(acc.id.clone()),
        &acc.notes,
        "添加备注",
        this,
        palette,
    ));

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
                .px(zpx(10.))
                .py(zpx(7.))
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
                .gap(zpx(8.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(zpx(7.))
                        .min_w_0()
                        .flex_1()
                        .child(status_dot(dot_color, up && !hk_bad, 7.))
                        .child(
                            div()
                                .flex_shrink_0()
                                .px(zpx(6.))
                                .py(zpx(1.5))
                                .rounded_md()
                                .bg(if p.bridge_mode == BridgeMode::External {
                                    palette.cyan_tint
                                } else {
                                    palette.indigo_tint
                                })
                                .text_size(zpx(10.))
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
                                .text_size(zpx(11.5))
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
            .px(zpx(10.))
            .py(zpx(7.))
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
                    .gap(zpx(6.))
                    .child(lucide_icon(CatalogIcon::ShieldAlert, 13., palette.status_err))
                    .child(
                        div()
                            .text_size(zpx(11.5))
                            .text_color(palette.status_err)
                            .child("未绑出口"),
                    ),
            )
            .child(
                div()
                    .text_size(zpx(11.))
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
                .px(zpx(10.))
                .py(zpx(7.))
                .rounded_xl()
                .bg(palette.subtle_bg)
                .items_center()
                .gap(zpx(6.))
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
                        .text_size(zpx(11.))
                        .text_color(palette.text_muted)
                        .truncate()
                        .child(note),
                ),
        );
    } else if !cpa_groups.is_empty() {
        card = card.child(render_cpa_quota_panel(&cpa_groups, palette));
    } else {
        card = card.child(
            h_flex()
                .w_full()
                .px(zpx(10.))
                .py(zpx(7.))
                .rounded_xl()
                .bg(palette.subtle_bg)
                .items_center()
                .child(
                    div()
                        .text_size(zpx(11.))
                        .text_color(palette.text_faint)
                        .child("未刷新配额"),
                ),
        );
    }

    // 4. 底部操作栏（带图标 + 冷却状态）
    // 5. 底部精简操作栏（主操作直达 + 管理 + `··· 更多` 收纳低频操作，杜绝窄屏孤儿换行）
    let primary_cta: AnyElement = if is_validation && can_open_browser {
        h_flex()
            .id(SharedString::from(format!("acc-verify-{}", acc.id)))
            .flex_shrink_0()
            .items_center()
            .gap(zpx(4.))
            .h(zpx(28.))
            .px(zpx(10.))
            .rounded_lg()
            .bg(palette.brand_gradient())
            .cursor_pointer()
            .text_size(zpx(11.5))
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
            .flex_shrink_0()
            .items_center()
            .gap(zpx(4.))
            .h(zpx(28.))
            .px(zpx(10.))
            .rounded_lg()
            .border_1()
            .border_color(palette.status_err.opacity(0.45))
            .bg(palette.err_tint)
            .cursor_pointer()
            .text_size(zpx(11.5))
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
            .child(lucide_icon(CatalogIcon::ExternalLink, 12., palette.status_err))
            .child("去申诉")
            .into_any_element()
    } else if is_location && can_open_browser {
        h_flex()
            .id(SharedString::from(format!("acc-region-{}", acc.id)))
            .flex_shrink_0()
            .items_center()
            .gap(zpx(4.))
            .h(zpx(28.))
            .px(zpx(10.))
            .rounded_lg()
            .border_1()
            .border_color(palette.status_warn.opacity(0.5))
            .bg(palette.warn_tint)
            .cursor_pointer()
            .text_size(zpx(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.status_warn)
            .on_click(move |_, _, cx| {
                let id_c = aid_region.clone();
                let _ = this_region.update(cx, |w, cx| {
                    w.trigger_change_region_in_browser(id_c, cx);
                });
            })
            .child(lucide_icon(CatalogIcon::Globe, 12., palette.status_warn))
            .child("去改区")
            .into_any_element()
    } else {
        h_flex()
            .id(SharedString::from(format!("acc-switch-agy-{}", acc.id)))
            .flex_shrink_0()
            .items_center()
            .gap(zpx(4.))
            .h(zpx(28.))
            .px(zpx(10.))
            .rounded_lg()
            .border_1()
            .border_color(if can_switch {
                palette.border_strong
            } else {
                palette.border
            })
            .bg(palette.subtle_bg)
            .cursor(if can_switch && !is_switching {
                CursorStyle::PointingHand
            } else {
                CursorStyle::Arrow
            })
            .opacity(if can_switch { 1.0 } else { 0.42 })
            .hover(|s| s.bg(palette.card_hover_bg))
            .text_size(zpx(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if can_switch {
                palette.text_primary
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
                    palette.text_primary
                } else {
                    palette.text_muted
                },
            ))
            .child(if is_switching { "切换中" } else { "切 CLI" })
            .into_any_element()
    };

    let footer = h_flex()
        .mt_auto()
        .w_full()
        .pt(zpx(8.))
        .border_t_1()
        .border_color(palette.divider)
        .items_center()
        .justify_between()
        .gap(zpx(6.))
        .child(
            h_flex()
                .items_center()
                .gap(zpx(5.))
                .min_w_0()
                .child(primary_cta)
                .child(
                    h_flex()
                        .id(SharedString::from(format!("acc-switch-desktop-{}", acc.id)))
                        .flex_shrink_0()
                        .items_center()
                        .gap(zpx(4.))
                        .h(zpx(28.))
                        .px(zpx(9.))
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
                        .hover(|s| {
                            s.bg(if ide_armed {
                                palette.warn_tint
                            } else {
                                palette.subtle_bg
                            })
                        })
                        .text_size(zpx(11.5))
                        .font_weight(if ide_armed {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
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
                            "当前 IDE"
                        } else if ide_armed {
                            "确认切 IDE?"
                        } else {
                            "切 IDE"
                        }),
                )
                .child(
                    h_flex()
                        .id(SharedString::from(format!("acc-refresh-{}", acc.id)))
                        .flex_shrink_0()
                        .items_center()
                        .gap(zpx(4.))
                        .h(zpx(28.))
                        .px(zpx(8.5))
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
                        .text_size(zpx(11.5))
                        .text_color(palette.text_secondary)
                        .on_click(move |_, _, cx| {
                            if !can_refresh || is_refreshing {
                                return;
                            }
                            let id_c = aid_refresh.clone();
                            let _ =
                                this_refresh.update(cx, |w, cx| w.trigger_refresh_quota(id_c, cx));
                        })
                        .child(lucide_icon(
                            CatalogIcon::RefreshCw,
                            11.5,
                            palette.text_secondary,
                        ))
                        .child(if is_refreshing { "刷新中" } else { "刷额度" }),
                ),
        )
        .child(
            h_flex()
                .flex_shrink_0()
                .items_center()
                .gap(zpx(5.))
                .child(
                    h_flex()
                        .id(SharedString::from(format!("acc-detail-{}", acc.id)))
                        .items_center()
                        .justify_center()
                        .size(zpx(28.))
                        .rounded_lg()
                        .border_1()
                        .border_color(if is_selected {
                            palette.border_strong
                        } else {
                            palette.border
                        })
                        .bg(if is_selected {
                            palette.accent_tint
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
                                palette.accent_primary
                            } else {
                                palette.text_secondary
                            },
                        )),
                )
                .child(
                    h_flex()
                        .id(SharedString::from(format!("acc-more-{}", acc.id)))
                        .test_support()
                        .items_center()
                        .justify_center()
                        .size(zpx(28.))
                        .rounded_lg()
                        .border_1()
                        .border_color(if menu_open || weekly_anchor_armed || ban_probe_armed {
                            palette.border_strong
                        } else {
                            palette.border
                        })
                        .bg(if menu_open {
                            palette.accent_tint
                        } else {
                            palette.card_solid_bg
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.subtle_bg))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(move |_, _, cx| {
                            let a = aid_menu.clone();
                            let _ = this_menu.update(cx, |w, cx| {
                                w.toggle_card_menu(CardMenuTarget::Account(a), cx);
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::Ellipsis,
                            13.5,
                            if menu_open {
                                palette.accent_primary
                            } else {
                                palette.text_secondary
                            },
                        )),
                ),
        );

    let more_menu = if menu_open {
        let privacy_masked = ws.is_privacy_masked();
        Some(
            v_flex()
                .id(SharedString::from(format!("acc-more-menu-{}", acc.id)))
                .test_support()
                .occlude()
                .absolute()
                .right(zpx(12.))
                .bottom(zpx(48.))
                .w(zpx(172.))
                .p(zpx(5.))
                .gap(zpx(2.))
                .rounded_xl()
                .bg(palette.panel_bg)
                .border_1()
                .border_color(palette.border_strong)
                .shadow(palette.card_shadow(true))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(card_menu_item(
                    SharedString::from(format!("acc-browser-{}", acc.id)),
                    CatalogIcon::Globe,
                    if is_browser_running {
                        "隔离浏览器 (运行中)"
                    } else {
                        "打开隔离浏览器"
                    },
                    if is_browser_running {
                        palette.status_ok
                    } else {
                        palette.text_primary
                    },
                    if is_browser_running {
                        Some(palette.ok_tint)
                    } else {
                        None
                    },
                    can_open_browser,
                    Box::new(move |_, _, cx| {
                        let id_c = aid_browser.clone();
                        let _ = this_browser.update(cx, |w, cx| {
                            w.open_card_menu = None;
                            w.trigger_open_account_browser(id_c, None, cx);
                        });
                    }),
                ))
                .child(card_menu_item(
                    SharedString::from(format!("acc-anchor-weekly-{}", acc.id)),
                    CatalogIcon::Clock,
                    if weekly_anchor_armed {
                        "再点确认刷周额"
                    } else {
                        "刷周额锚点"
                    },
                    if weekly_anchor_armed {
                        palette.status_warn
                    } else {
                        palette.accent_primary
                    },
                    if weekly_anchor_armed {
                        Some(palette.warn_tint)
                    } else {
                        None
                    },
                    can_anchor_weekly && !is_refreshing,
                    Box::new(move |_, _, cx| {
                        let id_c = aid_anchor_weekly.clone();
                        let _ = this_anchor_weekly.update(cx, |w, cx| {
                            if w.weekly_anchor_confirm_account_id.as_deref() == Some(&id_c) {
                                w.weekly_anchor_confirm_account_id = None;
                                w.open_card_menu = None;
                                w.refreshing_accounts.insert(id_c.clone());
                                w.send_cmd(BackendCmd::RunWeeklyAnchorForAccount(id_c));
                            } else {
                                w.ban_probe_confirm_account_id = None;
                                w.weekly_anchor_confirm_account_id = Some(id_c);
                            }
                            cx.notify();
                        });
                    }),
                ))
                .child(card_menu_item(
                    SharedString::from(format!("acc-probe-ban-{}", acc.id)),
                    CatalogIcon::ShieldAlert,
                    if ban_probe_armed {
                        "再点确认验封"
                    } else {
                        "验封探活"
                    },
                    if ban_probe_armed {
                        palette.status_err
                    } else {
                        palette.text_secondary
                    },
                    if ban_probe_armed {
                        Some(palette.err_tint)
                    } else {
                        None
                    },
                    can_refresh,
                    Box::new(move |_, _, cx| {
                        let id_c = aid_probe_ban.clone();
                        let _ = this_probe_ban.update(cx, |w, cx| {
                            if w.ban_probe_confirm_account_id.as_deref() == Some(&id_c) {
                                w.ban_probe_confirm_account_id = None;
                                w.open_card_menu = None;
                                w.refreshing_accounts.insert(id_c.clone());
                                w.send_cmd(BackendCmd::ProbeSingleBan(id_c));
                            } else {
                                w.weekly_anchor_confirm_account_id = None;
                                w.ban_probe_confirm_account_id = Some(id_c);
                            }
                            cx.notify();
                        });
                    }),
                ))
                .child(card_menu_item(
                    SharedString::from(format!("acc-note-menu-{}", acc.id)),
                    if privacy_masked {
                        CatalogIcon::EyeOff
                    } else {
                        CatalogIcon::Pencil
                    },
                    if privacy_masked {
                        "备注已隐私锁定"
                    } else {
                        "编辑备注"
                    },
                    if privacy_masked {
                        palette.text_faint
                    } else {
                        palette.text_secondary
                    },
                    None,
                    !privacy_masked,
                    Box::new(move |_, window, cx| {
                        let a = aid_note_menu.clone();
                        let _ = this_note_menu.update(cx, |w, cx| {
                            w.open_inline_note_editor(InlineNoteTarget::Account(a), window, cx);
                        });
                    }),
                ))
                .child(card_menu_item(
                    SharedString::from(format!("acc-export-{}", acc.id)),
                    CatalogIcon::Download,
                    "导出凭据",
                    palette.text_secondary,
                    None,
                    true,
                    Box::new(move |_, _, cx| {
                        let a = aid_export.clone();
                        let _ = this_export.update(cx, |w, cx| {
                            w.open_card_menu = None;
                            w.open_export_single_modal(a, cx);
                        });
                    }),
                ))
                .child(div().w_full().h(px(1.)).my(zpx(2.)).bg(palette.divider))
                .child(card_menu_item(
                    SharedString::from(format!("acc-toggle-dis-{}", acc.id)),
                    CatalogIcon::Power,
                    if currently_disabled {
                        "启用账号"
                    } else {
                        "停用账号"
                    },
                    if currently_disabled {
                        palette.status_ok
                    } else {
                        palette.status_err
                    },
                    None,
                    true,
                    Box::new(move |_, _, cx| {
                        let a = aid_toggle_disable.clone();
                        let _ = this_toggle_disable.update(cx, |w, cx| {
                            w.open_card_menu = None;
                            w.send_cmd(BackendCmd::ToggleAccountDisabled {
                                account_id: a,
                                disabled: !currently_disabled,
                            });
                            cx.notify();
                        });
                    }),
                )),
        )
    } else {
        None
    };

    card.child(footer).when_some(more_menu, |el, m| el.child(m))
}

/// 紧凑表格视图（适合管理数十个账号时一屏横向对比）。
fn render_table_view(
    ws: &Workspace,
    accounts: &[&AccountRecord],
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let sort_mode = ws.account_sort_mode();
    let is_custom_sort = sort_mode == AccountSortMode::Custom;
    let total = accounts.len();

    let mut table = v_flex()
        .w_full()
        .min_w(zpx(if is_custom_sort { 1054. } else { 958. }))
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
            .px(zpx(14.))
            .py(zpx(9.))
            .bg(palette.muted_surface_bg)
            .border_b_1()
            .border_color(palette.border)
            .text_size(zpx(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.text_muted)
            .gap(zpx(8.))
            .when(is_custom_sort, |el| el.child(div().w(zpx(96.)).child("顺位")))
            .child(div().w(zpx(260.)).child("账号 / 等级"))
            .child(div().w(zpx(168.)).child("配额 / 刷新"))
            .child(div().flex_1().child("绑定出口"))
            .child(div().w(zpx(395.)).text_right().child("操作")),
    );

    for (row_idx, acc) in accounts.iter().enumerate() {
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
            .is_some_and(|q| q.is_validation_required());
        let is_location = acc
            .quota
            .as_ref()
            .is_some_and(|q| q.is_location_restricted());
        let tbl_starred = acc.starred;
        let has_bound_browser = ws.has_bound_browser_dir(acc);
        let can_open_browser = proxy.is_some_and(|p| p.enabled && p.hk_redirected != Some(true));
        let can_refresh = can_open_browser && !acc.disabled;
        let can_switch = can_refresh && !has_issue;
        let can_anchor_weekly = can_refresh && !has_issue;
        let tbl_wa_armed = ws.weekly_anchor_confirm_account_id.as_deref() == Some(&acc.id);
        let (w_pct, h_pct) = extract_w_5h_summary(acc);
        let (w_reset, h_reset) = extract_w_5h_reset_info(acc);
        let w_reset_str = w_reset
            .as_ref()
            .map(|r| format_reset_compact_by_mode(r, palette.quota_reset_format));
        let h_reset_str = h_reset
            .as_ref()
            .map(|r| format_reset_compact_by_mode(r, palette.quota_reset_format));
        let can_up = row_idx > 0;
        let can_down = row_idx + 1 < total;
        let aid_t_top = acc.id.clone();
        let aid_t_up = acc.id.clone();
        let aid_t_down = acc.id.clone();
        let this_t_top = this.clone();
        let this_t_up = this.clone();
        let this_t_down = this.clone();

        let aid_ref = acc.id.clone();
        let aid_wa = acc.id.clone();
        let aid_agy = acc.id.clone();
        let aid_ide = acc.id.clone();
        let aid_det = acc.id.clone();
        let aid_br = acc.id.clone();
        let aid_ver = acc.id.clone();
        let aid_app = acc.id.clone();
        let aid_reg = acc.id.clone();
        let aid_star_t = acc.id.clone();
        let aid_exp_t = acc.id.clone();
        let aid_dis = acc.id.clone();
        let tbl_disabled = acc.disabled;
        let tbl_ide_armed = ws.is_ide_switch_armed(&acc.id);
        let can_switch_ide = can_switch && !is_active;
        let this_ref = this.clone();
        let this_wa = this.clone();
        let this_agy = this.clone();
        let this_ide = this.clone();
        let this_det = this.clone();
        let this_br = this.clone();
        let this_ver = this.clone();
        let this_app = this.clone();
        let this_reg = this.clone();
        let this_star_t = this.clone();
        let this_exp_t = this.clone();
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
                .px(zpx(14.))
                .py(zpx(10.))
                .border_b_1()
                .border_color(palette.divider)
                .bg(if is_active {
                    palette.card_active_bg
                } else {
                    Hsla::transparent_black()
                })
                .hover(|s| s.bg(palette.subtle_bg))
                .items_center()
                .gap(zpx(8.))
                .when(is_custom_sort, |el| {
                    el.child(
                        h_flex()
                            .w(zpx(96.))
                            .flex_shrink_0()
                            .items_center()
                            .gap(zpx(3.))
                            .child(
                                div()
                                    .min_w(zpx(22.))
                                    .text_size(zpx(10.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(palette.accent_indigo)
                                    .child(format!("#{}", row_idx + 1)),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("tbl-move-top-{}", acc.id)))
                                    .px(zpx(4.))
                                    .py(zpx(1.5))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(palette.border)
                                    .bg(palette.card_solid_bg)
                                    .cursor(if can_up {
                                        CursorStyle::PointingHand
                                    } else {
                                        CursorStyle::Arrow
                                    })
                                    .opacity(if can_up { 1.0 } else { 0.35 })
                                    .text_size(zpx(9.5))
                                    .text_color(palette.text_secondary)
                                    .on_click(move |_, _, cx| {
                                        if !can_up {
                                            return;
                                        }
                                        let id = aid_t_top.clone();
                                        let _ = this_t_top.update(cx, |w, cx| {
                                            w.move_account_custom_order_to_top(&id, cx);
                                        });
                                    })
                                    .child("顶"),
                            )
                            .child(
                                h_flex()
                                    .id(SharedString::from(format!("tbl-move-up-{}", acc.id)))
                                    .items_center()
                                    .justify_center()
                                    .size(zpx(20.))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(palette.border)
                                    .bg(palette.card_solid_bg)
                                    .cursor(if can_up {
                                        CursorStyle::PointingHand
                                    } else {
                                        CursorStyle::Arrow
                                    })
                                    .opacity(if can_up { 1.0 } else { 0.35 })
                                    .on_click(move |_, _, cx| {
                                        if !can_up {
                                            return;
                                        }
                                        let id = aid_t_up.clone();
                                        let _ = this_t_up.update(cx, |w, cx| {
                                            w.move_account_custom_order(&id, -1, cx);
                                        });
                                    })
                                    .child(lucide_icon(
                                        CatalogIcon::ChevronUp,
                                        11.,
                                        palette.text_secondary,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .id(SharedString::from(format!("tbl-move-down-{}", acc.id)))
                                    .items_center()
                                    .justify_center()
                                    .size(zpx(20.))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(palette.border)
                                    .bg(palette.card_solid_bg)
                                    .cursor(if can_down {
                                        CursorStyle::PointingHand
                                    } else {
                                        CursorStyle::Arrow
                                    })
                                    .opacity(if can_down { 1.0 } else { 0.35 })
                                    .on_click(move |_, _, cx| {
                                        if !can_down {
                                            return;
                                        }
                                        let id = aid_t_down.clone();
                                        let _ = this_t_down.update(cx, |w, cx| {
                                            w.move_account_custom_order(&id, 1, cx);
                                        });
                                    })
                                    .child(lucide_icon(
                                        CatalogIcon::ChevronDown,
                                        11.,
                                        palette.text_secondary,
                                    )),
                            ),
                    )
                })
                .child(
                    h_flex()
                        .w(zpx(260.))
                        .items_center()
                        .gap(zpx(8.))
                        .min_w_0()
                        .child(account_avatar_masked(
                            &acc.email,
                            acc.tier_label(),
                            ws.is_privacy_masked(),
                            28.,
                            palette,
                        ))
                        .child(
                            v_flex()
                                .min_w_0()
                                .gap(zpx(2.))
                                .child(
                                    div()
                                        .text_size(zpx(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette.text_primary)
                                        .truncate()
                                        .child(ws.display_email(&acc.email)),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(zpx(4.))
                                        .child(tier_badge(acc.tier_label(), palette))
                                        .when_some(
                                            acc.quota.as_ref().and_then(|q| q.short_issue_badge()),
                                            |el, badge_label| {
                                                let is_warn =
                                                    badge_label == "需验证" || badge_label == "地区受限";
                                                el.child(
                                                    div()
                                                        .px(zpx(5.))
                                                        .py(zpx(1.))
                                                        .rounded_full()
                                                        .bg(if is_warn {
                                                            palette.warn_tint
                                                        } else {
                                                            palette.err_tint
                                                        })
                                                        .text_size(zpx(9.5))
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
                    v_flex()
                        .w(zpx(168.))
                        .gap(zpx(2.5))
                        .child(quota_summary_badge(w_pct, h_pct, palette))
                        .when(
                            w_reset_str.is_some()
                                || h_reset_str.is_some()
                                || sort_mode.supports_direction(),
                            |el| {
                                let hl_h = sort_mode == AccountSortMode::Reset5h;
                                let hl_w = sort_mode == AccountSortMode::ResetWeekly;
                                el.child(
                                    h_flex()
                                        .w_full()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_x(zpx(6.))
                                        .gap_y(zpx(1.5))
                                        .text_size(zpx(9.5))
                                        .child(
                                            div()
                                                .font_weight(if hl_h {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(if h_reset_str.is_none() {
                                                    palette.text_faint
                                                } else if hl_h {
                                                    palette.accent_indigo
                                                } else {
                                                    palette.text_muted
                                                })
                                                .child(format!(
                                                    "5H {}",
                                                    h_reset_str.as_deref().unwrap_or("--")
                                                )),
                                        )
                                        .child(
                                            div()
                                                .font_weight(if hl_w {
                                                    FontWeight::SEMIBOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(if w_reset_str.is_none() {
                                                    palette.text_faint
                                                } else if hl_w {
                                                    palette.accent_indigo
                                                } else {
                                                    palette.text_muted
                                                })
                                                .child(format!(
                                                    "W {}",
                                                    w_reset_str.as_deref().unwrap_or("--")
                                                )),
                                        ),
                                )
                            },
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(zpx(11.5))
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
                        .w(zpx(395.))
                        .justify_end()
                        .items_center()
                        .gap(zpx(5.))
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("tbl-exp-{}", acc.id)))
                                .items_center()
                                .justify_center()
                                .size(zpx(24.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.border)
                                .bg(palette.card_solid_bg)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.subtle_bg))
                                .on_click(move |_, _, cx| {
                                    let id = aid_exp_t.clone();
                                    let _ = this_exp_t.update(cx, |w, cx| {
                                        w.open_export_single_modal(id, cx);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Download,
                                    11.5,
                                    palette.text_muted,
                                )),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("tbl-star-{}", acc.id)))
                                .items_center()
                                .justify_center()
                                .size(zpx(24.))
                                .rounded_md()
                                .border_1()
                                .border_color(if tbl_starred {
                                    palette.status_warn.opacity(0.55)
                                } else {
                                    palette.border
                                })
                                .bg(if tbl_starred {
                                    palette.warn_tint
                                } else {
                                    palette.card_solid_bg
                                })
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let id = aid_star_t.clone();
                                    let _ = this_star_t.update(cx, |w, cx| {
                                        w.toggle_account_starred(id, cx);
                                    });
                                })
                                .child(lucide_icon(
                                    CatalogIcon::Star,
                                    11.5,
                                    if tbl_starred {
                                        palette.status_warn
                                    } else {
                                        palette.text_muted
                                    },
                                )),
                        )
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("tbl-br-{}", acc.id)))
                                .items_center()
                                .justify_center()
                                .size(zpx(24.))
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
                                .px(zpx(7.))
                                .py(zpx(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.border)
                                .cursor(if can_refresh {
                                    CursorStyle::PointingHand
                                } else {
                                    CursorStyle::Arrow
                                })
                                .opacity(if can_refresh { 1.0 } else { 0.4 })
                                .text_size(zpx(11.))
                                .text_color(palette.text_secondary)
                                .on_click(move |_, _, cx| {
                                    if !can_refresh {
                                        return;
                                    }
                                    let id = aid_ref.clone();
                                    let _ = this_ref
                                        .update(cx, |w, cx| w.trigger_refresh_quota(id, cx));
                                })
                                .child("刷额度"),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("tbl-wa-{}", acc.id)))
                                .px(zpx(7.))
                                .py(zpx(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(if tbl_wa_armed {
                                    palette.status_warn.opacity(0.65)
                                } else {
                                    palette.border
                                })
                                .bg(if tbl_wa_armed {
                                    palette.warn_tint
                                } else {
                                    palette.card_solid_bg
                                })
                                .cursor(if can_anchor_weekly {
                                    CursorStyle::PointingHand
                                } else {
                                    CursorStyle::Arrow
                                })
                                .opacity(if can_anchor_weekly { 1.0 } else { 0.4 })
                                .text_size(zpx(11.))
                                .font_weight(if tbl_wa_armed {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if tbl_wa_armed {
                                    palette.status_warn
                                } else {
                                    palette.text_secondary
                                })
                                .on_click(move |_, _, cx| {
                                    if !can_anchor_weekly {
                                        return;
                                    }
                                    let id = aid_wa.clone();
                                    let _ = this_wa.update(cx, |w, cx| {
                                        if w.weekly_anchor_confirm_account_id.as_deref() == Some(&id) {
                                            w.weekly_anchor_confirm_account_id = None;
                                            w.refreshing_accounts.insert(id.clone());
                                            w.send_cmd(BackendCmd::RunWeeklyAnchorForAccount(id));
                                        } else {
                                            w.ban_probe_confirm_account_id = None;
                                            w.weekly_anchor_confirm_account_id = Some(id);
                                        }
                                        cx.notify();
                                    });
                                })
                                .child(if tbl_wa_armed { "再点刷周额" } else { "刷周额" }),
                        )
                        .child(if is_validation && can_open_browser {
                            div()
                                .id(SharedString::from(format!("tbl-ver-{}", acc.id)))
                                .px(zpx(8.))
                                .py(zpx(4.))
                                .rounded_md()
                                .bg(palette.brand_gradient())
                                .cursor_pointer()
                                .text_size(zpx(11.))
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
                                .px(zpx(8.))
                                .py(zpx(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.status_err.opacity(0.45))
                                .bg(palette.err_tint)
                                .cursor_pointer()
                                .text_size(zpx(11.))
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
                        } else if is_location && can_open_browser {
                            div()
                                .id(SharedString::from(format!("tbl-reg-{}", acc.id)))
                                .px(zpx(8.))
                                .py(zpx(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.status_warn.opacity(0.5))
                                .bg(palette.warn_tint)
                                .cursor_pointer()
                                .text_size(zpx(11.))
                                .text_color(palette.status_warn)
                                .on_click(move |_, _, cx| {
                                    let id = aid_reg.clone();
                                    let _ = this_reg.update(cx, |w, cx| {
                                        w.trigger_change_region_in_browser(id, cx);
                                    });
                                })
                                .child("去改区")
                                .into_any_element()
                        } else {
                            div()
                                .id(SharedString::from(format!("tbl-agy-{}", acc.id)))
                                .px(zpx(8.))
                                .py(zpx(4.))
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
                                .text_size(zpx(11.))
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
                                .child("切 CLI")
                                .into_any_element()
                        })
                        .child(
                            div()
                                .id(SharedString::from(format!("tbl-ide-{}", acc.id)))
                                .px(zpx(7.))
                                .py(zpx(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(if tbl_ide_armed {
                                    palette.status_warn
                                } else {
                                    palette.border
                                })
                                .bg(if tbl_ide_armed {
                                    palette.warn_tint
                                } else {
                                    palette.card_solid_bg
                                })
                                .cursor(if can_switch_ide {
                                    CursorStyle::PointingHand
                                } else {
                                    CursorStyle::Arrow
                                })
                                .opacity(if can_switch_ide { 1.0 } else { 0.45 })
                                .text_size(zpx(11.))
                                .text_color(if tbl_ide_armed {
                                    palette.status_warn
                                } else {
                                    palette.text_primary
                                })
                                .on_click(move |_, _, cx| {
                                    if !can_switch_ide {
                                        return;
                                    }
                                    let id = aid_ide.clone();
                                    let _ = this_ide.update(cx, |w, cx| {
                                        w.request_ide_switch_with_confirm(id, cx);
                                    });
                                })
                                .child(if is_active {
                                    "当前"
                                } else if tbl_ide_armed {
                                    "确认?"
                                } else {
                                    "切 IDE"
                                }),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("tbl-dis-{}", acc.id)))
                                .px(zpx(7.))
                                .py(zpx(4.))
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
                                .text_size(zpx(11.))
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
                                .px(zpx(7.))
                                .py(zpx(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .text_size(zpx(11.))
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

    div()
        .id("accounts-table-xscroll")
        .w_full()
        .overflow_x_scroll()
        .child(table)
}

/// 「账号 → 自动接力与巡检」子页：收拢原「前端注入」的自动接力策略与原「设置」的定时巡检，全部即时生效、零废话。
fn render_auto_relay_view(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let as_enabled = ws.settings.auto_switch_enabled;
    let is_auto = ws.settings.auto_switch_mode.eq_ignore_ascii_case("auto");
    let trigger_pct = ws.settings.auto_switch_trigger_pct;
    let group_val = ws.settings.auto_switch_quota_group.clone();
    let idle_grace = ws.settings.auto_switch_idle_grace_secs;
    let fallback_pool = ws.settings.auto_switch_fallback_pool;
    let cd_secs = ws.settings.auto_switch_cooldown_secs;

    let auto_ref_enabled = ws.settings.quota_auto_refresh_enabled;
    let ref_mins = ws.settings.quota_auto_refresh_interval_mins;
    let ref_scope = ws.settings.quota_auto_refresh_scope.clone();

    let ordered_accounts: Vec<&AccountRecord> = ws
        .settings
        .auto_switch_order
        .iter()
        .filter_map(|id| ws.accounts.iter().find(|a| &a.id == id))
        .collect();
    let mut order_chain = h_flex()
        .flex_1()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap(zpx(6.));
    if ordered_accounts.is_empty() {
        order_chain = order_chain.child(
            div()
                .text_size(zpx(11.5))
                .text_color(palette.text_muted)
                .child("未编排固定顺位（按健康余量自动排序）"),
        );
    } else {
        for (idx, acc) in ordered_accounts.iter().take(5).enumerate() {
            let name = if acc.cli_alias.trim().is_empty() {
                acc.short_label()
            } else {
                acc.cli_alias.trim().to_string()
            };
            if idx > 0 {
                order_chain = order_chain.child(
                    div()
                        .text_size(zpx(11.))
                        .text_color(palette.text_faint)
                        .child("→"),
                );
            }
            order_chain = order_chain.child(
                div()
                    .px(zpx(8.))
                    .py(zpx(2.5))
                    .rounded_md()
                    .bg(if idx == 0 {
                        palette.indigo_tint
                    } else {
                        palette.subtle_bg
                    })
                    .text_size(zpx(11.))
                    .font_weight(if idx == 0 {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if idx == 0 {
                        palette.accent_indigo
                    } else {
                        palette.text_secondary
                    })
                    .child(format!("#{} {name}", idx + 1)),
            );
        }
        if ordered_accounts.len() > 5 {
            order_chain = order_chain.child(
                div()
                    .text_size(zpx(11.))
                    .text_color(palette.text_muted)
                    .child(format!("+{}", ordered_accounts.len() - 5)),
            );
        }
    }

    let make_pills = |id_prefix: &'static str,
                      opts: &[(&'static str, &'static str)],
                      current: &str,
                      on_pick: fn(&mut Workspace, String)| {
        let mut track = pill_track(palette);
        for (idx, (val, label)) in opts.iter().enumerate() {
            let active = current.eq_ignore_ascii_case(val);
            let this_p = this.clone();
            let v = (*val).to_string();
            track = track.child(
                div()
                    .id((id_prefix, idx))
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
                        let val_c = v.clone();
                        let _ = this_p.update(cx, |w, cx| {
                            on_pick(w, val_c);
                            w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                            cx.notify();
                        });
                    })
                    .child(*label),
            );
        }
        track
    };

    let make_num_pills = |id_prefix: &'static str,
                          opts: &[(u64, &'static str)],
                          current: u64,
                          on_pick: fn(&mut Workspace, u64)| {
        let mut track = pill_track(palette);
        for (idx, (val, label)) in opts.iter().enumerate() {
            let active = current == *val;
            let this_p = this.clone();
            let v = *val;
            track = track.child(
                div()
                    .id((id_prefix, idx))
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
                        let _ = this_p.update(cx, |w, cx| {
                            on_pick(w, v);
                            w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                            cx.notify();
                        });
                    })
                    .child(*label),
            );
        }
        track
    };

    let this_as_tog = this.clone();
    let this_fb_tog = this.clone();
    let this_open_order = this.clone();
    let this_ref_tog = this.clone();

    v_flex()
        .id("accounts-autorelay-scroll")
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .gap(zpx(14.))
        .pr(zpx(4.))
        .pb(zpx(16.))
        // 卡片 1：低余量自动接力
        .child(
            section_card(palette)
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(section_title(CatalogIcon::Zap, "低余量自动接力", palette))
                        .child(
                            div()
                                .id("ar-enable-toggle")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_as_tog.update(cx, |w, cx| {
                                        w.settings.auto_switch_enabled =
                                            !w.settings.auto_switch_enabled;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(as_enabled, palette)),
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
                                .child("执行模式"),
                        )
                        .child(make_pills(
                            "ar-mode",
                            &[("prompt", "半自动提醒"), ("auto", "全自动切换")],
                            if is_auto { "auto" } else { "prompt" },
                            |w, v| w.settings.auto_switch_mode = v,
                        )),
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
                                .child("触发阈值"),
                        )
                        .child(make_num_pills(
                            "ar-trig",
                            &[
                                (5, "5%"),
                                (10, "10%"),
                                (15, "15%"),
                                (20, "20%"),
                                (30, "30%"),
                            ],
                            trigger_pct.max(0) as u64,
                            |w, v| w.settings.auto_switch_trigger_pct = v as i32,
                        )),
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
                                .child("监控分组"),
                        )
                        .child(make_pills(
                            "ar-grp",
                            &[
                                ("any", "任意组"),
                                ("gemini", "Gemini"),
                                ("claude", "Claude"),
                                ("both", "双组耗尽"),
                            ],
                            &group_val,
                            |w, v| w.settings.auto_switch_quota_group = v,
                        )),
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
                                .child("空闲缓冲"),
                        )
                        .child(make_num_pills(
                            "ar-grace",
                            &[(3, "3s"), (5, "5s"), (10, "10s"), (15, "15s")],
                            idle_grace,
                            |w, v| w.settings.auto_switch_idle_grace_secs = v,
                        )),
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
                                .child("换号冷却"),
                        )
                        .child(make_num_pills(
                            "ar-cd",
                            &[(60, "1 分"), (180, "3 分"), (300, "5 分"), (600, "10 分")],
                            cd_secs,
                            |w, v| w.settings.auto_switch_cooldown_secs = v,
                        )),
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
                                .child("队列耗尽自动候补"),
                        )
                        .child(
                            div()
                                .id("ar-fallback-toggle")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_fb_tog.update(cx, |w, cx| {
                                        w.settings.auto_switch_fallback_pool =
                                            !w.settings.auto_switch_fallback_pool;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(fallback_pool, palette)),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .pt(zpx(10.))
                        .border_t_1()
                        .border_color(palette.divider)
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
                                        .child("接力顺位"),
                                )
                                .child(order_chain),
                        )
                        .child(
                            div()
                                .id("ar-edit-order-btn")
                                .flex_shrink_0()
                                .px(zpx(10.))
                                .py(zpx(4.5))
                                .rounded_lg()
                                .bg(palette.indigo_tint)
                                .border_1()
                                .border_color(palette.accent_indigo.opacity(0.38))
                                .cursor_pointer()
                                .text_size(zpx(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.accent_indigo)
                                .on_click(move |_, window, cx| {
                                    let _ = this_open_order.update(cx, |w, cx| {
                                        w.open_relay_order_modal(window, cx);
                                    });
                                })
                                .child("编排顺位"),
                        ),
                ),
        )
        // 卡片 2：定时状态巡检
        .child(
            section_card(palette)
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(section_title(CatalogIcon::RefreshCw, "定时状态巡检", palette))
                        .child(
                            div()
                                .id("ar-ref-toggle")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    let _ = this_ref_tog.update(cx, |w, cx| {
                                        w.settings.quota_auto_refresh_enabled =
                                            !w.settings.quota_auto_refresh_enabled;
                                        w.send_cmd(BackendCmd::SaveSettings(w.settings.clone()));
                                        cx.notify();
                                    });
                                })
                                .child(toggle_switch(auto_ref_enabled, palette)),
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
                                .child("巡检周期"),
                        )
                        .child(make_num_pills(
                            "ar-ref-int",
                            &[
                                (60, "1 小时"),
                                (120, "2 小时"),
                                (180, "3 小时"),
                                (360, "6 小时"),
                            ],
                            ref_mins,
                            |w, v| w.settings.quota_auto_refresh_interval_mins = v,
                        )),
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
                                .child("巡检范围"),
                        )
                        .child(make_pills(
                            "ar-ref-scope",
                            &[
                                ("non_banned", "全部非封禁"),
                                ("healthy", "仅健康"),
                                ("paid", "仅付费"),
                            ],
                            &ref_scope,
                            |w, v| w.settings.quota_auto_refresh_scope = v,
                        )),
                ),
        )
        // 卡片 3：固定刷新周额（周额窗口唤醒锚定 · 默认关闭）
        .child(render_weekly_anchor_card(ws, this, palette))
}

fn render_weekly_anchor_card(
    ws: &Workspace,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> impl IntoElement {
    let wa_enabled = ws.settings.weekly_anchor_enabled;
    let wa_mode = crate::core::weekly_anchor::normalize_weekly_anchor_mode(
        &ws.settings.weekly_anchor_mode,
    );
    let wa_weekday = ws.settings.weekly_anchor_weekday.clamp(1, 7);
    let wa_time = crate::core::weekly_anchor::normalize_hhmm(&ws.settings.weekly_anchor_time);
    let wa_scope = crate::core::weekly_anchor::normalize_weekly_anchor_scope(
        &ws.settings.weekly_anchor_scope,
    );
    let wa_include_3p = ws.settings.weekly_anchor_include_3p;
    let wa_armed = ws.weekly_anchor_confirm_run;

    let (rec_cnt, last_ts, last_res) =
        crate::core::weekly_anchor::summarize_weekly_anchor_state(&ws.weekly_anchor_state);
    let status_text = match last_ts {
        Some(ts) => {
            let dt = chrono::DateTime::from_timestamp(ts, 0)
                .map(|utc| utc.with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string())
                .unwrap_or_else(|| ts.to_string());
            match last_res {
                Some(ref r) => format!("已记录 {rec_cnt} 号 · 最近 {dt} · {r}"),
                None => format!("已记录 {rec_cnt} 号 · 最近 {dt}"),
            }
        }
        None => "尚无唤醒记录（默认关闭，开启后才会按条件串行触发）".to_string(),
    };

    let this_tog = this.clone();
    let this_3p = this.clone();
    let this_run = this.clone();

    let mut mode_track = pill_track(palette);
    for (idx, (val, label)) in [
        ("on_reset", "重置后唤醒"),
        ("weekly", "每周固定"),
        ("both", "两者结合"),
    ]
    .iter()
    .enumerate()
    {
        let active = wa_mode == *val;
        let this_p = this.clone();
        let v = (*val).to_string();
        mode_track = mode_track.child(
            div()
                .id(("wa-mode", idx))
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
                    let vc = v.clone();
                    let _ = this_p.update(cx, |w, cx| {
                        w.settings.weekly_anchor_mode = vc;
                        w.push_weekly_anchor_settings(cx);
                    });
                })
                .child(*label),
        );
    }

    let mut scope_track = pill_track(palette);
    for (idx, (val, label)) in [
        ("paid", "仅付费"),
        ("starred", "仅收藏"),
        ("healthy", "仅健康"),
        ("non_banned", "全部非封禁"),
    ]
    .iter()
    .enumerate()
    {
        let active = wa_scope == *val;
        let this_p = this.clone();
        let v = (*val).to_string();
        scope_track = scope_track.child(
            div()
                .id(("wa-scope", idx))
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
                    let vc = v.clone();
                    let _ = this_p.update(cx, |w, cx| {
                        w.settings.weekly_anchor_scope = vc;
                        w.push_weekly_anchor_settings(cx);
                    });
                })
                .child(*label),
        );
    }

    let show_schedule = matches!(wa_mode, "weekly" | "both");
    let mut weekday_track = pill_track(palette);
    for (wd, label) in [
        (1u8, "一"),
        (2, "二"),
        (3, "三"),
        (4, "四"),
        (5, "五"),
        (6, "六"),
        (7, "日"),
    ] {
        let active = wa_weekday == wd;
        let this_w = this.clone();
        weekday_track = weekday_track.child(
            div()
                .id(("wa-wd", wd as usize))
                .px(zpx(8.))
                .py(zpx(3.5))
                .rounded_md()
                .bg(if active {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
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
                    let _ = this_w.update(cx, |w, cx| {
                        w.settings.weekly_anchor_weekday = wd;
                        w.push_weekly_anchor_settings(cx);
                    });
                })
                .child(label),
        );
    }

    let mut time_track = pill_track(palette);
    for (idx, t_str) in ["00:00", "06:00", "09:00", "12:00", "18:00", "21:00"]
        .iter()
        .enumerate()
    {
        let active = wa_time == *t_str;
        let this_t = this.clone();
        let ts = (*t_str).to_string();
        time_track = time_track.child(
            div()
                .id(("wa-time", idx))
                .px(zpx(8.))
                .py(zpx(3.5))
                .rounded_md()
                .bg(if active {
                    palette.card_solid_bg
                } else {
                    Hsla::transparent_black()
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
                    let tsc = ts.clone();
                    let _ = this_t.update(cx, |w, cx| {
                        w.settings.weekly_anchor_time = tsc;
                        w.push_weekly_anchor_settings(cx);
                    });
                })
                .child(*t_str),
        );
    }

    section_card(palette)
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(section_title(
                    CatalogIcon::Clock,
                    "固定刷新周额（定时刷周额）",
                    palette,
                ))
                .child(
                    div()
                        .id("wa-enable-toggle")
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let _ = this_tog.update(cx, |w, cx| {
                                w.settings.weekly_anchor_enabled =
                                    !w.settings.weekly_anchor_enabled;
                                w.push_weekly_anchor_settings(cx);
                            });
                        })
                        .child(toggle_switch(wa_enabled, palette)),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .p(zpx(10.))
                .gap(zpx(8.))
                .rounded_xl()
                .bg(palette.warn_tint)
                .border_1()
                .border_color(palette.status_warn.opacity(0.35))
                .items_start()
                .child(lucide_icon(
                    CatalogIcon::ShieldAlert,
                    14.,
                    palette.status_warn,
                ))
                .child(
                    div()
                        .flex_1()
                        .text_size(zpx(11.5))
                        .text_color(palette.text_secondary)
                        .child("区分说明：「刷额度」仅只读查询当前余额，不会启动周额计时；「刷周额」才会经真实官方 agy CLI（默认 gemini-4-hydrogen-low、隔离空目录、多样化自然短提问与各号专属 :109XX 代理）触发 7 天周期。weekly 模式按账号哈希分散在 3 小时窗内，同代理出口 60 分钟最多 1 号，号间随机 5~15 分钟且每轮最多 1 号（单号 20 小时冷却）。未安装 agy 时直接中止，绝不降级直发伪造 HTTP 请求；暂借 Keyring 时会跨进程加锁并在握手后秒还原。"),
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
                        .child("触发模式"),
                )
                .child(mode_track),
        )
        .when(show_schedule, |el| {
            el.child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(zpx(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.text_primary)
                            .child("固定星期（本机时区）"),
                    )
                    .child(weekday_track),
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
                            .child("起始时段（3 小时分散窗）"),
                    )
                    .child(time_track),
            )
        })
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
                        .child("唤醒范围"),
                )
                .child(scope_track),
        )
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    v_flex()
                        .gap(zpx(1.))
                        .child(
                            div()
                                .text_size(zpx(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child("同时唤醒 3P / Claude 周额"),
                        )
                        .child(
                            div()
                                .text_size(zpx(11.))
                                .text_color(palette.text_muted)
                                .child("默认仅唤醒 gemini-4-hydrogen-low，开启后会额外选最轻可用 Claude 模型（如 claude-sonnet-5-5-low）"),
                        ),
                )
                .child(
                    div()
                        .id("wa-3p-toggle")
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let _ = this_3p.update(cx, |w, cx| {
                                w.settings.weekly_anchor_include_3p =
                                    !w.settings.weekly_anchor_include_3p;
                                w.push_weekly_anchor_settings(cx);
                            });
                        })
                        .child(toggle_switch(wa_include_3p, palette)),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(zpx(10.))
                .pt(zpx(4.))
                .border_t_1()
                .border_color(palette.divider)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(zpx(11.))
                        .text_color(palette.text_muted)
                        .truncate()
                        .child(status_text),
                )
                .child(
                    h_flex()
                        .id("btn-weekly-anchor-run")
                        .flex_shrink_0()
                        .items_center()
                        .gap(zpx(4.))
                        .px(zpx(10.))
                        .py(zpx(5.))
                        .rounded_lg()
                        .border_1()
                        .border_color(if wa_armed {
                            palette.status_warn.opacity(0.65)
                        } else {
                            palette.border_strong
                        })
                        .bg(if wa_armed {
                            palette.warn_tint
                        } else {
                            palette.card_solid_bg
                        })
                        .cursor_pointer()
                        .text_size(zpx(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if wa_armed {
                            palette.status_warn
                        } else {
                            palette.text_primary
                        })
                        .on_click(move |_, _, cx| {
                            let _ = this_run.update(cx, |w, cx| {
                                if w.weekly_anchor_confirm_run {
                                    w.weekly_anchor_confirm_run = false;
                                    w.send_cmd(BackendCmd::RunWeeklyAnchorNow);
                                } else {
                                    w.weekly_anchor_confirm_run = true;
                                }
                                cx.notify();
                            });
                        })
                        .child(lucide_icon(
                            CatalogIcon::Zap,
                            12.,
                            if wa_armed {
                                palette.status_warn
                            } else {
                                palette.accent_indigo
                            },
                        ))
                        .child(if wa_armed {
                            "再点确认刷周额"
                        } else {
                            "立即检查并刷周额"
                        }),
                ),
        )
}
