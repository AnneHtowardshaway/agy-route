//! 「Web 桥接」页 · 多账号接力持棒卡片（Plan 006 / `BUG-P1-18` 阶段 1）。
//! 只展示账号序号、档位、经隐私遮蔽的短标签与连接尾号；所有动作经专用 `BackendCmd` 下发，不走 `SaveSettings`。

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::bridge_relay::RelayRow;
use crate::daemon::BackendCmd;
use crate::ui::layout::zpx;
use crate::ui::assets::{CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;
use crate::ui::widgets::{account_avatar_masked, pill_btn_base, tier_badge, toggle_switch};
use crate::ui::workspace::Workspace;

fn fmt_hhmm(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_else(|| "-".into())
}

fn banner(text: String, palette: &Palette, danger: bool) -> Div {
    let color = if danger {
        palette.status_err
    } else {
        palette.status_warn
    };
    div()
        .w_full()
        .px(zpx(12.))
        .py(zpx(8.))
        .rounded_xl()
        .bg(palette.warn_tint)
        .border_1()
        .border_color(color.opacity(0.45))
        .text_size(zpx(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .child(text)
}

pub fn render(ws: &Workspace, this: &Entity<Workspace>, palette: &Palette) -> impl IntoElement {
    let relay = &ws.gemini_bridge.relay;
    let enabled = relay.enabled;
    let auto = relay.auto_switch;
    let now = chrono::Utc::now().timestamp();
    let idx_of = |id: &str| ws.accounts.iter().position(|a| a.id == id).map(|i| i + 1);
    let label_of = |id: &str| -> String {
        match ws.accounts.iter().find(|a| a.id == id) {
            Some(a) => format!(
                "#{} {}",
                idx_of(id).unwrap_or(0),
                ws.display_short_label(&a.cli_alias, &a.email)
            ),
            None => "已删除账号".into(),
        }
    };

    let this_toggle = this.clone();
    let this_auto = this.clone();
    let this_next = this.clone();
    let this_none = this.clone();
    let this_redetect = this.clone();

    let header = h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap(zpx(10.))
        .child(
            h_flex()
                .items_center()
                .gap(zpx(7.))
                .child(lucide_icon(
                    CatalogIcon::ShieldCheck,
                    14.,
                    palette.accent_indigo,
                ))
                .child(
                    div()
                        .text_size(zpx(13.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.text_primary)
                        .child("4. 多账号接力持棒（同一时刻只有持棒账号能写入 / 执行命令）"),
                ),
        )
        .child(
            h_flex()
                .id("gb-relay-toggle")
                .items_center()
                .gap(zpx(8.))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    this_toggle.update(cx, |w, _| {
                        w.send_cmd(BackendCmd::SetBridgeRelayEnabled(!enabled));
                    });
                })
                .child(toggle_switch(enabled, palette))
                .child(
                    div()
                        .text_size(zpx(11.5))
                        .text_color(palette.text_secondary)
                        .child(if enabled {
                            "接力已开启"
                        } else {
                            "接力未开启"
                        }),
                ),
        );

    let mut body = v_flex().w_full().gap(zpx(8.));

    if !enabled {
        body = body.child(
            div()
                .w_full()
                .text_size(zpx(11.5))
                .text_color(palette.text_muted)
                .child("开启后：Ultra 优先、同档最久未持棒者先上；非持棒账号只读（命令显式禁止），换棒严格「先降旧、再升新」，失败即停在全员只读。关闭时按启用前快照还原策略。"),
        );
        return v_flex()
            .w_full()
            .p(zpx(16.))
            .gap(zpx(12.))
            .rounded_2xl()
            .bg(palette.card_bg)
            .border_1()
            .border_color(palette.border)
            .shadow(palette.card_shadow(false))
            .child(header)
            .child(body);
    }

    // 状态行
    let holder_txt = match relay.holder_account_id.as_deref() {
        Some(id) => format!("当前持棒：{}", label_of(id)),
        None if relay.switching => "正在换棒…".to_string(),
        None => "当前无人持棒（全员只读）".to_string(),
    };
    let next_txt = relay
        .next_candidate
        .as_deref()
        .map(|id| format!("下一位：{}", label_of(id)))
        .unwrap_or_else(|| "下一位：无可用候选".into());
    body = body.child(
        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(zpx(10.))
            .child(
                h_flex()
                    .items_center()
                    .gap(zpx(12.))
                    .child(
                        div()
                            .text_size(zpx(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if relay.holder_account_id.is_some() {
                                palette.status_ok
                            } else {
                                palette.status_warn
                            })
                            .child(holder_txt),
                    )
                    .child(
                        div()
                            .text_size(zpx(11.5))
                            .text_color(palette.text_muted)
                            .child(next_txt),
                    ),
            )
            .child(
                h_flex()
                    .id("gb-relay-auto")
                    .items_center()
                    .gap(zpx(8.))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        this_auto.update(cx, |w, _| {
                            w.send_cmd(BackendCmd::SetBridgeRelayAuto(!auto));
                        });
                    })
                    .child(toggle_switch(auto, palette))
                    .child(
                        div()
                            .text_size(zpx(11.5))
                            .text_color(palette.text_secondary)
                            .child("封禁 / 需验证 / 断连时自动换棒"),
                    ),
            ),
    );

    if !relay.service_ready {
        body = body.child(banner(
            "Gemini Bridge 服务离线：对账暂停（离线时上游不受理任何工具调用）".into(),
            palette,
            false,
        ));
    }
    if let Some(ref why) = relay.safe_mode_reason {
        body = body.child(banner(
            format!("安全态：{why}。请手动选择持棒账号或打开自动换棒以确认恢复。"),
            palette,
            true,
        ));
    }
    if let Some(ref why) = relay.auto_paused_reason {
        body = body.child(banner(format!("自动换棒已暂停：{why}"), palette, false));
    }
    if let Some(ref err) = relay.last_error
        && relay.safe_mode_reason.as_deref() != Some(err.as_str())
    {
        body = body.child(banner(format!("最近错误：{err}"), palette, true));
    }
    if !relay.unmapped_tails.is_empty() {
        body = body.child(banner(
            format!(
                "{} 条连接未归属（已按只读处理）：{}。可点「重新识别」，或用 CLI `bridge relay bind <尾号> <序号>` 手动绑定。",
                relay.unmapped_tails.len(),
                relay.unmapped_tails.join(", ")
            ),
            palette,
            false,
        ));
    }

    // 账号行：按账号聚合连接
    let mut grouped: Vec<(String, Vec<&RelayRow>)> = Vec::new();
    for r in &relay.rows {
        match grouped.iter_mut().find(|(id, _)| *id == r.account_id) {
            Some((_, v)) => v.push(r),
            None => grouped.push((r.account_id.clone(), vec![r])),
        }
    }
    if grouped.is_empty() {
        body = body.child(
            div()
                .w_full()
                .px(zpx(12.))
                .py(zpx(12.))
                .rounded_xl()
                .bg(palette.muted_surface_bg)
                .border_1()
                .border_dashed()
                .border_color(palette.border)
                .text_size(zpx(11.5))
                .text_color(palette.text_muted)
                .child("暂无已归属的连接：请先在各账号的隔离 Gemini 网页完成配对（批准配对码后记得点 Continue to application）。"),
        );
    }
    for (account_id, links) in grouped {
        let acc = ws.accounts.iter().find(|a| a.id == account_id);
        let is_holder = links.iter().any(|l| l.is_holder);
        let tier = acc.map(|a| a.tier_label().to_string()).unwrap_or_default();
        let email = acc.map(|a| a.email.clone()).unwrap_or_default();
        let link_txt = links
            .iter()
            .map(|l| format!("Gemini · {}（{}）", l.cid_tail, l.source.label()))
            .collect::<Vec<_>>()
            .join("  ");
        let cooling = relay
            .cooling_until
            .get(&account_id)
            .copied()
            .filter(|t| *t > now);
        let role_txt = if is_holder {
            "持棒".to_string()
        } else if let Some(t) = cooling {
            format!("只读 · 冷却至 {}", fmt_hhmm(t))
        } else {
            "只读".to_string()
        };
        let this_pick = this.clone();
        let aid = account_id.clone();
        body = body.child(
            h_flex()
                .w_full()
                .px(zpx(12.))
                .py(zpx(9.))
                .gap(zpx(10.))
                .rounded_xl()
                .bg(palette.card_solid_bg)
                .border_1()
                .border_color(if is_holder {
                    palette.status_ok.opacity(0.6)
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
                        .gap(zpx(9.))
                        .child(account_avatar_masked(
                            &email,
                            &tier,
                            ws.is_privacy_masked(),
                            26.,
                            palette,
                        ))
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .gap(zpx(2.))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(zpx(6.))
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(zpx(12.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child(label_of(&account_id)),
                                        )
                                        .child(tier_badge(&tier, palette))
                                        .child(
                                            div()
                                                .px(zpx(6.))
                                                .py(zpx(1.))
                                                .rounded_sm()
                                                .bg(if is_holder {
                                                    palette.status_ok.opacity(0.15)
                                                } else {
                                                    palette.muted_surface_bg
                                                })
                                                .text_size(zpx(10.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(if is_holder {
                                                    palette.status_ok
                                                } else {
                                                    palette.text_muted
                                                })
                                                .child(role_txt),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .truncate()
                                        .text_size(zpx(10.5))
                                        .text_color(palette.text_muted)
                                        .child(link_txt),
                                ),
                        ),
                )
                .when(!is_holder, |el| {
                    el.child(
                        pill_btn_base(false, palette)
                            .id(SharedString::from(format!("gb-relay-pick-{account_id}")))
                            .on_click(move |_, _, cx| {
                                let id = aid.clone();
                                this_pick.update(cx, |w, _| {
                                    w.send_cmd(BackendCmd::SetBridgeRelayHolder(Some(id)));
                                });
                            })
                            .child(lucide_icon(CatalogIcon::Check, 13., palette.accent_indigo))
                            .child("设为持棒"),
                    )
                }),
        );
    }

    // 操作按钮
    body = body.child(
        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(zpx(8.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_size(zpx(11.))
                    .text_color(palette.text_muted)
                    .child(relay.last_event.clone().unwrap_or_else(|| {
                        "Gemini 网页额度用尽时，点「交给下一位」：当前持棒者进入冷却，按 Ultra → Pro 顺序交棒".into()
                    })),
            )
            .child(
                h_flex()
                    .gap(zpx(8.))
                    .child(
                        pill_btn_base(false, palette)
                            .id("gb-relay-next")
                            .on_click(move |_, _, cx| {
                                this_next.update(cx, |w, _| w.send_cmd(BackendCmd::BridgeRelayNext));
                            })
                            .child(lucide_icon(CatalogIcon::RefreshCw, 13., palette.accent_indigo))
                            .child("交给下一位"),
                    )
                    .child(
                        pill_btn_base(false, palette)
                            .id("gb-relay-none")
                            .on_click(move |_, _, cx| {
                                this_none.update(cx, |w, _| {
                                    w.send_cmd(BackendCmd::SetBridgeRelayHolder(None))
                                });
                            })
                            .child(lucide_icon(CatalogIcon::Power, 13., palette.status_warn))
                            .child("全员只读"),
                    )
                    .child(
                        pill_btn_base(false, palette)
                            .id("gb-relay-redetect")
                            .on_click(move |_, _, cx| {
                                this_redetect.update(cx, |w, _| {
                                    w.send_cmd(BackendCmd::BridgeRelayRedetect)
                                });
                            })
                            .child(lucide_icon(CatalogIcon::RotateCcw, 13., palette.accent_indigo))
                            .child("重新识别"),
                    ),
            ),
    );

    v_flex()
        .w_full()
        .p(zpx(16.))
        .gap(zpx(12.))
        .rounded_2xl()
        .bg(palette.card_bg)
        .border_1()
        .border_color(palette.border)
        .shadow(palette.card_shadow(false))
        .child(header)
        .child(body)
}
