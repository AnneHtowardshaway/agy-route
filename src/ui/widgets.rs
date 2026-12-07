use gpui_kit::component::*;
use gpui_kit::*;

use crate::core::models::AccountRecord;
use crate::ui::assets::{BRAND_LOGO_PATH, CatalogIcon, lucide_icon};
use crate::ui::palette::Palette;

/// 品牌叠影徽标（高清 B3 透明极光叠影 PNG，经 GPUI `img()` 无损全彩渲染，彻底告别空白 SVG）。
pub fn brand_logo(size_px: f32, _palette: &Palette) -> impl IntoElement {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(px(size_px))
        .child(
            img(BRAND_LOGO_PATH)
                .size(px(size_px))
                .object_fit(ObjectFit::Contain),
        )
}

/// 顶栏统一磨砂轨道内的导航按钮：未激活通透安静、悬停浮白，激活呈现宝石靛蓝渐变与柔光层次。
pub fn raised_nav_btn(active: bool, palette: &Palette) -> Div {
    let base = h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(5.))
        .h(px(29.))
        .px(px(9.))
        .rounded_lg()
        .text_size(px(12.))
        .cursor_pointer();
    if active {
        base.bg(palette.nav_active_gradient())
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(Hsla::from(rgb(0xffffff)))
            .shadow(palette.nav_active_shadow())
    } else {
        base.font_weight(FontWeight::MEDIUM)
            .text_color(palette.text_secondary)
            .hover(|s| s.bg(palette.card_solid_bg).text_color(palette.text_primary))
    }
}

/// 顶栏极简数字计数胶囊（对齐 vps-switch `count_badge`）。
pub fn count_pill(text: String, palette: &Palette) -> impl IntoElement {
    div()
        .rounded_full()
        .bg(palette.subtle_bg)
        .px(px(6.))
        .py(px(1.))
        .text_size(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.text_muted)
        .child(text)
}

/// 现代滑块轨道开关（用于设置页各项布尔开关，告别呆板文字灰胶囊）。
pub fn toggle_switch(on: bool, palette: &Palette) -> impl IntoElement {
    let track_bg = if on {
        palette.status_ok
    } else if palette.is_dark {
        Hsla::from(rgb(0x2d3748))
    } else {
        Hsla::from(rgb(0xcbd5e1))
    };
    let mut track = h_flex()
        .flex_shrink_0()
        .w(px(38.))
        .h(px(22.))
        .px(px(2.5))
        .rounded_full()
        .items_center()
        .bg(track_bg);
    if on {
        track = track.justify_end();
    } else {
        track = track.justify_start();
    }
    track.child(
        div()
            .size(px(17.))
            .rounded_full()
            .bg(Hsla::from(rgb(0xffffff)))
            .shadow(vec![BoxShadow {
                color: Hsla::from(rgb(0x0f172a)).opacity(0.22),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            }]),
    )
}

/// 发光状态圆点（对齐 vps-switch 视觉质感）。
pub fn status_dot(color: Hsla, glow: bool, size_px: f32) -> impl IntoElement {
    let mut dot = div()
        .size(px(size_px))
        .flex_shrink_0()
        .rounded_full()
        .bg(color);
    if glow {
        dot = dot.shadow(vec![BoxShadow {
            color: color.opacity(0.55),
            offset: point(px(0.), px(0.)),
            blur_radius: px(7.),
            spread_radius: px(0.),
            inset: false,
        }]);
    }
    dot
}

/// 账号圆角字母头像（按订阅等级采用差异化柔和渐变；支持 muted 灰度降噪）。
pub fn account_avatar(email: &str, tier: &str, size_px: f32, palette: &Palette) -> impl IntoElement {
    account_avatar_styled(email, tier, false, size_px, palette)
}

pub fn account_avatar_styled(
    email: &str,
    tier: &str,
    muted: bool,
    size_px: f32,
    palette: &Palette,
) -> impl IntoElement {
    let initials: String = email
        .split('@')
        .next()
        .unwrap_or("AG")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    let initials = if initials.is_empty() {
        "AG".to_string()
    } else {
        initials
    };

    let mut box_el = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(px(size_px))
        .rounded(px(size_px * 0.32))
        .text_size(px(size_px * 0.35))
        .font_weight(FontWeight::BOLD);

    if muted {
        box_el = box_el
            .bg(palette.subtle_bg)
            .border_1()
            .border_color(palette.border)
            .text_color(palette.text_faint);
    } else {
        match tier {
            "ULTRA" => {
                box_el = box_el
                    .bg(palette.ultra_gradient())
                    .text_color(Hsla::from(rgb(0xffffff)))
                    .shadow(vec![BoxShadow {
                        color: palette.accent_purple.opacity(0.28),
                        offset: point(px(0.), px(2.)),
                        blur_radius: px(8.),
                        spread_radius: px(-1.),
                        inset: false,
                    }]);
            }
            "PRO" => {
                box_el = box_el
                    .bg(palette.pro_gradient())
                    .text_color(Hsla::from(rgb(0xffffff)))
                    .shadow(vec![BoxShadow {
                        color: palette.accent_blue.opacity(0.24),
                        offset: point(px(0.), px(2.)),
                        blur_radius: px(8.),
                        spread_radius: px(-1.),
                        inset: false,
                    }]);
            }
            _ => {
                box_el = box_el
                    .bg(palette.subtle_bg)
                    .border_1()
                    .border_color(palette.border)
                    .text_color(palette.text_secondary);
            }
        }
    }

    box_el.child(initials)
}

/// 订阅等级徽章（ULTRA 紫靛渐变 / PRO 青蓝柔底 / FREE 中性胶囊）。
pub fn tier_badge(tier: &str, palette: &Palette) -> impl IntoElement {
    match tier {
        "ULTRA" => h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(3.))
            .px(px(7.))
            .py(px(2.))
            .rounded_full()
            .bg(palette.ultra_gradient())
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(Hsla::from(rgb(0xffffff)))
            .child(lucide_icon(CatalogIcon::Sparkles, 10., Hsla::from(rgb(0xffffff))))
            .child("ULTRA"),
        "PRO" => h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(3.))
            .px(px(7.))
            .py(px(2.))
            .rounded_full()
            .bg(palette.blue_tint)
            .border_1()
            .border_color(palette.accent_blue.opacity(0.24))
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(palette.accent_blue)
            .child("PRO"),
        "FREE" => h_flex()
            .flex_shrink_0()
            .items_center()
            .px(px(7.))
            .py(px(2.))
            .rounded_full()
            .bg(palette.subtle_bg)
            .border_1()
            .border_color(palette.border)
            .text_size(px(10.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.text_muted)
            .child("FREE"),
        _ => h_flex()
            .flex_shrink_0()
            .items_center()
            .px(px(7.))
            .py(px(2.))
            .rounded_full()
            .bg(palette.subtle_bg)
            .text_size(px(10.))
            .text_color(palette.text_faint)
            .child("待刷新"),
    }
}

/// Antigravity Tools 标志性 `W: X% | 5H: Y%` 配额汇总胶囊。
pub fn quota_summary_badge(weekly: Option<i32>, five_h: Option<i32>, palette: &Palette) -> AnyElement {
    if weekly.is_none() && five_h.is_none() {
        return div().into_any_element();
    }
    let worst = match (weekly, five_h) {
        (Some(w), Some(h)) => w.min(h),
        (Some(w), None) => w,
        (None, Some(h)) => h,
        (None, None) => 100,
    };
    let fg = palette.quota_color(worst);
    let bg = palette.quota_tint(worst);

    let mut parts = Vec::new();
    if let Some(w) = weekly {
        parts.push(format!("W:{w}%"));
    }
    if let Some(h) = five_h {
        parts.push(format!("5H:{h}%"));
    }

    h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(4.))
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(fg.opacity(0.25))
        .child(lucide_icon(CatalogIcon::Activity, 11., fg))
        .child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(fg)
                .child(parts.join(" · ")),
        )
        .into_any_element()
}

/// 顶栏胶囊按钮基座（对齐 vps-switch `pill_button`：白玻璃细边，激活炭黑反白）。
pub fn pill_btn_base(active: bool, palette: &Palette) -> Div {
    let mut el = h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(6.))
        .h(px(30.))
        .px(px(12.))
        .rounded_full()
        .border_1()
        .cursor_pointer()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM);
    if active {
        el = el
            .bg(palette.primary_bg)
            .border_color(palette.primary_bg)
            .text_color(palette.primary_fg)
            .shadow(palette.button_shadow());
    } else {
        el = el
            .bg(palette.card_bg)
            .border_color(palette.border)
            .text_color(palette.text_secondary)
            .hover(|s| s.bg(palette.card_solid_bg).text_color(palette.text_primary));
    }
    el
}

/// 圆形图标按钮（对齐 vps-switch `round_button`：白玻璃细边，激活炭黑反白）。
pub fn round_icon_btn_base(active: bool, palette: &Palette) -> Div {
    let mut el = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(px(32.))
        .rounded_full()
        .border_1()
        .cursor_pointer();
    if active {
        el = el
            .bg(palette.primary_bg)
            .border_color(palette.primary_bg)
            .text_color(palette.primary_fg)
            .shadow(palette.button_shadow());
    } else {
        el = el
            .bg(palette.card_bg)
            .border_color(palette.border)
            .text_color(palette.text_secondary)
            .hover(|s| s.bg(palette.card_solid_bg).text_color(palette.text_primary));
    }
    el
}

/// Dashboard 顶部 KPI 概览卡片。
pub fn kpi_card(
    title: &'static str,
    value: String,
    subtitle: String,
    icon: CatalogIcon,
    accent: Hsla,
    tint: Hsla,
    palette: &Palette,
) -> impl IntoElement {
    h_flex()
        .flex_1()
        .min_w_0()
        .p(px(16.))
        .gap(px(12.))
        .rounded_2xl()
        .bg(palette.card_bg)
        .border_1()
        .border_color(palette.border)
        .shadow(palette.card_shadow(false))
        .items_center()
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(px(42.))
                .rounded_xl()
                .bg(tint)
                .border_1()
                .border_color(accent.opacity(0.20))
                .child(lucide_icon(icon, 20., accent)),
        )
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_muted)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.text_primary)
                        .truncate()
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(palette.text_faint)
                        .truncate()
                        .child(subtitle),
                ),
        )
}

/// 格式化传输字节数为人类可读字符串。
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

/// 格式化相对时间（最近使用/冷却提示）。
pub fn format_last_used(last_used: Option<i64>, cooldown_mins: u32) -> (String, bool) {
    let Some(ts) = last_used else {
        return ("未使用".into(), false);
    };
    let diff = (chrono::Utc::now().timestamp() - ts).max(0);
    let mins = diff / 60;
    let warn = cooldown_mins > 0 && mins < cooldown_mins as i64;
    let label = if mins < 1 {
        "刚刚切过 · 冷却中".into()
    } else if mins < 60 {
        format!("{mins} 分钟前")
    } else if mins < 1440 {
        format!("{} 小时前", mins / 60)
    } else {
        format!("{} 天前", mins / 1440)
    };
    (label, warn)
}

pub fn short_reset_time(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) {
        let secs = (dt.timestamp() - chrono::Utc::now().timestamp()).max(0);
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if h >= 24 {
            return format!("{}d {}h", h / 24, h % 24);
        }
        return format!("{h}h {m}m");
    }
    raw.chars().take(16).collect()
}

/// 提取 Antigravity Tools 口径的 `(weekly%, 5h%)` 配额汇总（优先隔离 Gemini 主配额组，避免 3P 占位 0% 误污染）。
pub fn extract_w_5h_summary(acc: &AccountRecord) -> (Option<i32>, Option<i32>) {
    let Some(ref q) = acc.quota else {
        return (None, None);
    };
    if q.quota_groups.is_empty() {
        return (None, None);
    }

    // 优先匹配 Gemini 分组，若不存在则退回第一个非空分组
    let primary = q
        .quota_groups
        .iter()
        .find(|g| g.display_name.to_ascii_lowercase().contains("gemini"))
        .or_else(|| q.quota_groups.first());

    let Some(group) = primary else {
        return (None, None);
    };

    let mut weekly: Option<i32> = None;
    let mut five_h: Option<i32> = None;
    for b in &group.buckets {
        if !b.remaining_fraction.is_finite() {
            continue;
        }
        let pct = (b.remaining_fraction * 100.0).round().clamp(0.0, 100.0) as i32;
        let w = b.window.to_ascii_lowercase();
        let bid = b.bucket_id.to_ascii_lowercase();
        if w.contains("week") || bid.contains("week") {
            weekly = Some(weekly.map(|old| old.min(pct)).unwrap_or(pct));
        } else if w.contains("5h") || w.contains("hour") || bid.contains("5h") {
            five_h = Some(five_h.map(|old| old.min(pct)).unwrap_or(pct));
        }
    }
    (weekly, five_h)
}

/// 提取最多 4 组关键配额进度条（优先官方分组桶，其次核心模型家族）。
pub fn extract_key_quotas(acc: &AccountRecord) -> Vec<(String, i32, String)> {
    let Some(ref q) = acc.quota else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for g in &q.quota_groups {
        let (pct_opt, reset) = crate::core::quota::pick_strictest_bucket(&g.buckets);
        if let Some(pct) = pct_opt {
            out.push((
                g.display_name.clone(),
                pct,
                short_reset_time(reset.as_deref().unwrap_or("")),
            ));
        }
    }
    if !out.is_empty() {
        out.truncate(4);
        return out;
    }

    let targets = [
        ("Carbon", "carbon"),
        ("Argon", "argon"),
        ("Neon / Flash", "flash"),
        ("Claude", "claude"),
    ];
    for (label, kw) in targets {
        if let Some(m) = q
            .models
            .iter()
            .find(|m| m.name.to_ascii_lowercase().contains(kw))
        {
            out.push((
                label.to_string(),
                m.percentage,
                short_reset_time(&m.reset_time),
            ));
        }
    }
    out
}

/// 提取账号的综合可用配额分（用于 Dashboard 智能推荐与均值计算）。
pub fn account_primary_quota_pct(acc: &AccountRecord) -> Option<i32> {
    let (w, h) = extract_w_5h_summary(acc);
    match (w, h) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => {
            let bars = extract_key_quotas(acc);
            if bars.is_empty() {
                None
            } else {
                let sum: i32 = bars.iter().map(|(_, p, _)| *p).sum();
                Some(sum / bars.len() as i32)
            }
        }
    }
}
