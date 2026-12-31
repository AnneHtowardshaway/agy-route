use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::core::models::AccountRecord;
use crate::ui::assets::{BRAND_LOGO_PATH, CatalogIcon, lucide_icon};
use crate::ui::layout::zpx;
use crate::ui::palette::Palette;
use crate::ui::workspace::{InlineNoteTarget, Workspace};
use gpui_kit::component::input::Input;

/// 品牌叠影徽标（高清 B3 透明极光叠影 PNG，经 GPUI `img()` 无损全彩渲染，彻底告别空白 SVG）。
pub fn brand_logo(size_px: f32, _palette: &Palette) -> impl IntoElement {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(zpx(size_px))
        .child(
            img(BRAND_LOGO_PATH)
                .size(zpx(size_px))
                .object_fit(ObjectFit::Contain),
        )
}

/// 顶栏居中磨砂轨道内的主导航按钮：加宽舒展，支持窄屏紧凑态与主题强调色。
pub fn raised_nav_btn(active: bool, palette: &Palette) -> Div {
    raised_nav_btn_responsive(active, false, true, palette)
}

/// 响应视口宽度的顶栏导航按钮（支持紧凑内边距与纯图标模式）。
pub fn raised_nav_btn_responsive(
    active: bool,
    compact: bool,
    show_label: bool,
    palette: &Palette,
) -> Div {
    let h_px = if palette.is_compact() { 30. } else { 32. };
    let px_pad = if !show_label {
        9.
    } else if compact || palette.is_compact() {
        11.
    } else {
        16.
    };
    let base = h_flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap(zpx(if show_label { 6. } else { 0. }))
        .h(zpx(h_px))
        .px(zpx(px_pad))
        .rounded_lg()
        .text_size(zpx(if compact { 12. } else { 12.5 }))
        .cursor_pointer();
    if active {
        base.bg(if palette.is_dark {
            palette.card_active_bg
        } else {
            palette.card_solid_bg
        })
        .border_1()
        .border_color(palette.accent_border)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.text_primary)
        .shadow(palette.nav_active_shadow())
    } else {
        base.font_weight(FontWeight::MEDIUM)
            .text_color(palette.text_muted)
            .hover(|s| {
                s.bg(palette.card_solid_bg.opacity(0.6))
                    .text_color(palette.text_primary)
            })
    }
}

/// 顶栏极简数字计数胶囊（对齐 vps-switch `count_badge`）。
pub fn count_pill(text: String, palette: &Palette) -> impl IntoElement {
    div()
        .rounded_full()
        .bg(palette.subtle_bg)
        .px(zpx(6.))
        .py(zpx(1.))
        .text_size(zpx(10.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.text_muted)
        .child(text)
}

/// 现代滑块轨道开关（用于设置页各项布尔开关，告别呆板文字灰胶囊）。
pub fn toggle_switch(on: bool, palette: &Palette) -> impl IntoElement {
    let track_bg = if on {
        if palette.accent == crate::ui::theme::ThemeAccent::Neutral {
            palette.status_ok
        } else {
            palette.accent_primary
        }
    } else if palette.is_dark {
        Hsla::from(rgb(0x2d3748))
    } else {
        Hsla::from(rgb(0xcbd5e1))
    };
    let mut track = h_flex()
        .flex_shrink_0()
        .w(zpx(38.))
        .h(zpx(22.))
        .px(zpx(2.5))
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
            .size(zpx(17.))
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
        .size(zpx(size_px))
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

/// 账号圆角字母头像（按订阅等级采用差异化柔和渐变；支持 muted 灰度降噪与隐私遮蔽）。
pub fn account_avatar(email: &str, tier: &str, size_px: f32, palette: &Palette) -> impl IntoElement {
    account_avatar_styled_masked(email, tier, false, false, size_px, palette)
}

/// 支持隐私遮蔽开关的账号头像（开启遮蔽时以 `EyeOff` 图标替代邮箱首两字母，保留套餐渐变视觉层次）。
pub fn account_avatar_masked(
    email: &str,
    tier: &str,
    masked: bool,
    size_px: f32,
    palette: &Palette,
) -> impl IntoElement {
    account_avatar_styled_masked(email, tier, false, masked, size_px, palette)
}

pub fn account_avatar_styled(
    email: &str,
    tier: &str,
    muted: bool,
    size_px: f32,
    palette: &Palette,
) -> impl IntoElement {
    account_avatar_styled_masked(email, tier, muted, false, size_px, palette)
}

pub fn account_avatar_styled_masked(
    email: &str,
    tier: &str,
    muted: bool,
    masked: bool,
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
        .size(zpx(size_px))
        .rounded(zpx(size_px * 0.32))
        .text_size(zpx(size_px * 0.35))
        .font_weight(FontWeight::BOLD);

    let icon_fg = if muted {
        box_el = box_el
            .bg(palette.subtle_bg)
            .border_1()
            .border_color(palette.border)
            .text_color(palette.text_faint);
        palette.text_faint
    } else {
        match tier {
            "ULTRA" => {
                box_el = box_el
                    .bg(palette.primary_bg)
                    .text_color(palette.primary_fg);
                palette.primary_fg
            }
            "PRO" => {
                box_el = box_el
                    .bg(palette.subtle_bg)
                    .border_1()
                    .border_color(palette.border_strong)
                    .text_color(palette.text_primary);
                palette.text_primary
            }
            _ => {
                box_el = box_el
                    .bg(palette.muted_surface_bg)
                    .border_1()
                    .border_color(palette.border)
                    .text_color(palette.text_muted);
                palette.text_muted
            }
        }
    };

    if masked {
        box_el.child(lucide_icon(
            CatalogIcon::EyeOff,
            (size_px * 0.44).max(11.),
            icon_fg,
        ))
    } else {
        box_el.child(initials)
    }
}

/// 订阅等级徽章（极简中性灰黑分层，告别亮蓝/艳紫杂色）。
pub fn tier_badge(tier: &str, palette: &Palette) -> impl IntoElement {
    match tier {
        "ULTRA" => h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(zpx(3.))
            .px(zpx(7.))
            .py(zpx(1.5))
            .rounded_full()
            .bg(palette.primary_bg)
            .text_size(zpx(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(palette.primary_fg)
            .child(lucide_icon(CatalogIcon::Sparkles, 10., palette.primary_fg))
            .child("ULTRA"),
        "PRO" => h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(zpx(3.))
            .px(zpx(7.))
            .py(zpx(1.5))
            .rounded_full()
            .bg(palette.subtle_bg)
            .border_1()
            .border_color(palette.border)
            .text_size(zpx(10.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.text_primary)
            .child("PRO"),
        "FREE" => h_flex()
            .flex_shrink_0()
            .items_center()
            .px(zpx(7.))
            .py(zpx(2.))
            .rounded_full()
            .bg(palette.subtle_bg)
            .border_1()
            .border_color(palette.border)
            .text_size(zpx(10.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.text_muted)
            .child("FREE"),
        _ => h_flex()
            .flex_shrink_0()
            .items_center()
            .px(zpx(7.))
            .py(zpx(2.))
            .rounded_full()
            .bg(palette.subtle_bg)
            .text_size(zpx(10.))
            .text_color(palette.text_faint)
            .child("待刷新"),
    }
}

/// 配额汇总胶囊：`5H: Y% · W: X%`（5 小时限额优先放前，周限额在后）。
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
    if let Some(h) = five_h {
        parts.push(format!("5H:{h}%"));
    }
    if let Some(w) = weekly {
        parts.push(format!("W:{w}%"));
    }

    h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(zpx(4.))
        .px(zpx(8.))
        .py(zpx(2.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(fg.opacity(0.25))
        .child(lucide_icon(CatalogIcon::Activity, 11., fg))
        .child(
            div()
                .text_size(zpx(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(fg)
                .child(parts.join(" · ")),
        )
        .into_any_element()
}

/// 顶栏胶囊按钮基座：中性白玻璃细边，激活态为柔和白/浅灰高对比细框（不再变纯黑块）。
pub fn pill_btn_base(active: bool, palette: &Palette) -> Div {
    let mut el = h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(zpx(6.))
        .h(zpx(30.))
        .px(zpx(12.))
        .rounded_full()
        .border_1()
        .cursor_pointer()
        .text_size(zpx(12.))
        .font_weight(FontWeight::MEDIUM);
    if active {
        el = el
            .bg(palette.subtle_bg)
            .border_color(palette.border_strong)
            .text_color(palette.text_primary)
            .shadow(palette.nav_active_shadow());
    } else {
        el = el
            .bg(palette.card_bg)
            .border_color(palette.border)
            .text_color(palette.text_secondary)
            .hover(|s| s.bg(palette.card_solid_bg).text_color(palette.text_primary));
    }
    el
}

/// 圆形图标按钮：中性白玻璃细边，激活态为克制浅灰高对比描边（告别纯黑圆坨）。
pub fn round_icon_btn_base(active: bool, palette: &Palette) -> Div {
    let mut el = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(zpx(32.))
        .rounded_full()
        .border_1()
        .cursor_pointer();
    if active {
        el = el
            .bg(palette.subtle_bg)
            .border_color(palette.border_strong)
            .text_color(palette.text_primary)
            .shadow(palette.nav_active_shadow());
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
        .p(zpx(16.))
        .gap(zpx(12.))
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
                .size(zpx(42.))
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
                .gap(zpx(2.))
                .child(
                    div()
                        .text_size(zpx(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_muted)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(zpx(20.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.text_primary)
                        .truncate()
                        .child(value),
                )
                .child(
                    div()
                        .text_size(zpx(11.))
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

/// CPA 风格自然中文倒计时（如 `5 小时 0 分后刷新` / `6 天 2 小时后刷新`）。
pub fn format_reset_cn(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        let secs = (dt.timestamp() - chrono::Utc::now().timestamp()).max(0);
        if secs == 0 {
            return "即将刷新".to_string();
        }
        let total_mins = (secs + 59) / 60;
        let days = total_mins / 1440;
        let hours = (total_mins % 1440) / 60;
        let mins = total_mins % 60;
        if days > 0 {
            return format!("{days} 天 {hours} 小时后刷新");
        }
        if hours > 0 {
            return format!("{hours} 小时 {mins} 分后刷新");
        }
        return format!("{mins} 分后刷新");
    }
    String::new()
}

/// 将 RFC3339 重置时刻格式化为 CodexBar 风格本地时刻（当日 `HH:MM 重置`，跨日 `MM-DD HH:MM 重置`）。
pub fn format_reset_clock(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) else {
        return String::new();
    };
    let local = dt.with_timezone(&chrono::Local);
    let now_local = chrono::Local::now();
    if local.date_naive() == now_local.date_naive() {
        format!("{} 重置", local.format("%H:%M"))
    } else {
        format!("{} 重置", local.format("%m-%d %H:%M"))
    }
}

/// 按用户偏好的重置时间格式渲染 RFC3339 时间戳。
pub fn format_reset_by_mode(raw: &str, mode: crate::ui::theme::QuotaResetFormat) -> String {
    use crate::ui::theme::QuotaResetFormat;
    match mode {
        QuotaResetFormat::Countdown => format_reset_cn(raw),
        QuotaResetFormat::Clock => format_reset_clock(raw),
        QuotaResetFormat::Both => {
            let cd = format_reset_cn(raw).replace("后刷新", "");
            let ck = format_reset_clock(raw).replace(" 重置", "");
            if cd.is_empty() {
                ck
            } else if ck.is_empty() {
                cd
            } else {
                format!("{cd} · {ck}")
            }
        }
    }
}

/// 提取 Antigravity Tools 口径的 `(weekly%, 5h%)` 配额汇总（优先隔离 Gemini 主配额组，避免 3P 占位 0% 误污染）。
pub fn extract_w_5h_summary(acc: &AccountRecord) -> (Option<i32>, Option<i32>) {
    let Some(ref q) = acc.quota else {
        return (None, None);
    };
    if q.quota_groups.is_empty() && q.models.is_empty() {
        return (None, None);
    }

    // 严格优先匹配 Gemini 主分组（绝不在缺失 Gemini 组时拿 Claude 组冒充 Gemini 的 5H / 周限额）
    let gemini_group = q
        .quota_groups
        .iter()
        .find(|g| crate::core::quota::is_gemini_primary_group(g) && !g.buckets.is_empty());

    let extract_from_group = |group: &crate::core::models::QuotaGroup| -> (Option<i32>, Option<i32>) {
        let mut weekly: Option<i32> = None;
        let mut five_h: Option<i32> = None;
        for b in &group.buckets {
            if !b.remaining_fraction.is_finite() {
                continue;
            }
            let pct = (b.remaining_fraction * 100.0).round().clamp(0.0, 100.0) as i32;
            let w = b.window.to_ascii_lowercase();
            let bid = b.bucket_id.to_ascii_lowercase();
            if w.contains("week") || bid.contains("week") || w.contains("7d") || bid.contains("7d") {
                weekly = Some(weekly.map(|old| old.min(pct)).unwrap_or(pct));
            } else if w.contains("5h") || w.contains("hour") || bid.contains("5h") {
                five_h = Some(five_h.map(|old| old.min(pct)).unwrap_or(pct));
            }
        }
        (weekly, five_h)
    };

    if let Some(group) = gemini_group {
        let (weekly, mut five_h) = extract_from_group(group);
        if five_h.is_none() {
            five_h = q
                .models
                .iter()
                .filter(|m| {
                    let n = m.name.to_ascii_lowercase();
                    !n.starts_with("claude") && !n.starts_with("gpt")
                })
                .map(|m| m.percentage.clamp(0, 100))
                .min();
        }
        return (weekly, five_h);
    }

    // 若 quota_groups 暂缺 Gemini 组（如满血 Pro 仅走纯 HTTP 尚未经过 agy usage / IDE 校准）：
    // 从 models 提取 Gemini 真实 5H 余量，周限额返回 None（宁可不显示 W，也不拿 Claude 100% 误报）。
    let gemini_5h_from_models = q
        .models
        .iter()
        .filter(|m| {
            let n = m.name.to_ascii_lowercase();
            !n.starts_with("claude") && !n.starts_with("gpt")
        })
        .map(|m| m.percentage.clamp(0, 100))
        .min();
    if gemini_5h_from_models.is_some() {
        return (None, gemini_5h_from_models);
    }

    // 仅当账号连 Gemini 模型也没有时，才回退首个非空分组
    match q.quota_groups.first() {
        Some(group) => extract_from_group(group),
        None => (None, None),
    }
}

/// 账号单窗口刷新时间解析结果（保留 Unix 毫秒用于精确排序，保留原始字符串供排查/回退）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountResetInfo {
    pub ts_ms: i64,
    pub raw: String,
}

/// 解析额度刷新时间为 Unix 毫秒时间戳。
/// 支持 RFC3339、带/不带时区的 ISO8601（含空格分隔 UTC）及纯数字 Unix 秒/毫秒时间戳；
/// 拒绝空串、不可解析文本及 `1970-01-01` proto3 占位哨兵（<= 86,400,000 ms）。
pub fn parse_reset_timestamp_ms(raw: &str) -> Option<i64> {
    const MIN_VALID_MS: i64 = 86_400_000;
    let s = raw.trim();
    if s.is_empty() || s.starts_with("1970-01-01") {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        let ms = dt.timestamp_millis();
        return (ms > MIN_VALID_MS).then_some(ms);
    }
    let digits = s.strip_prefix('+').unwrap_or(s);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        let v = digits.parse::<i64>().ok()?;
        let ms = if v >= 1_000_000_000_000 {
            v
        } else {
            v.checked_mul(1000)?
        };
        return (ms > MIN_VALID_MS).then_some(ms);
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f%z",
        "%Y-%m-%d %H:%M:%S%.f%z",
        "%Y-%m-%dT%H:%M:%S%z",
        "%Y-%m-%d %H:%M:%S%z",
    ] {
        if let Ok(dt) = chrono::DateTime::parse_from_str(s, fmt) {
            let ms = dt.timestamp_millis();
            return (ms > MIN_VALID_MS).then_some(ms);
        }
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.fZ",
        "%Y-%m-%d %H:%M:%S%.fZ",
        "%Y-%m-%dT%H:%M:%SZ",
        "%Y-%m-%d %H:%M:%SZ",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(s, fmt) {
            let ms = ndt.and_utc().timestamp_millis();
            return (ms > MIN_VALID_MS).then_some(ms);
        }
    }
    None
}

/// 将已解析的刷新时间格式化为紧凑倒计时（如 `2h 15m` / `3d 4h` / `即将`）。
pub fn format_reset_compact(info: &AccountResetInfo) -> String {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let secs = ((info.ts_ms - now_ms) / 1000).max(0);
    if secs == 0 {
        return "即将".to_string();
    }
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h >= 24 {
        format!("{}d {}h", h / 24, h % 24)
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{}m", ((secs + 59) / 60).max(1))
    }
}

/// 将已解析的刷新时间按全局外观设置（倒计时 / 本地时刻 / 双显）格式化为表格紧凑文本。
/// 基于 `info.ts_ms` 格式化，天然兼容 RFC3339、ISO8601 与 Unix 时间戳。
pub fn format_reset_compact_by_mode(
    info: &AccountResetInfo,
    mode: crate::ui::theme::QuotaResetFormat,
) -> String {
    use crate::ui::theme::QuotaResetFormat;
    let clock = || -> Option<String> {
        let dt = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(info.ts_ms)?;
        let local = dt.with_timezone(&chrono::Local);
        let now_local = chrono::Local::now();
        if local.date_naive() == now_local.date_naive() {
            Some(local.format("%H:%M").to_string())
        } else {
            Some(local.format("%m-%d %H:%M").to_string())
        }
    };
    match mode {
        QuotaResetFormat::Countdown => format_reset_compact(info),
        QuotaResetFormat::Clock => clock().unwrap_or_else(|| format_reset_compact(info)),
        QuotaResetFormat::Both => {
            let cd = format_reset_compact(info);
            match clock() {
                Some(ck) => format!("{cd} · {ck}"),
                None => cd,
            }
        }
    }
}

/// 提取账号的 `(weekly_reset, five_h_reset)` 刷新时间信息。
/// 分组优先级严格对齐 `extract_w_5h_summary`：
/// 1) 优先匹配 Gemini 主分组（取各自窗口内最早的有效刷新时间）；
/// 2) 若缺失 Gemini 5h 桶，从非 Claude/GPT 的 `models` 回退提取 5h 刷新时间（周额保持 `None`，绝不拿 3P 冒充）；
/// 3) 仅当账号完全没有 Gemini 分组且没有任何 Gemini 模型时，才回退首个非空分组（兼容纯 3P/Claude 账号）。
pub fn extract_w_5h_reset_info(
    acc: &AccountRecord,
) -> (Option<AccountResetInfo>, Option<AccountResetInfo>) {
    let Some(ref q) = acc.quota else {
        return (None, None);
    };
    if q.quota_groups.is_empty() && q.models.is_empty() {
        return (None, None);
    }

    let pick_earliest = |acc_best: &mut Option<AccountResetInfo>, raw: &str| {
        if let Some(ts_ms) = parse_reset_timestamp_ms(raw) {
            let replace = match acc_best {
                None => true,
                Some(old) => ts_ms < old.ts_ms,
            };
            if replace {
                *acc_best = Some(AccountResetInfo {
                    ts_ms,
                    raw: raw.trim().to_string(),
                });
            }
        }
    };

    let extract_from_group = |group: &crate::core::models::QuotaGroup| -> (Option<AccountResetInfo>, Option<AccountResetInfo>) {
        let mut weekly: Option<AccountResetInfo> = None;
        let mut five_h: Option<AccountResetInfo> = None;
        for b in &group.buckets {
            if !b.remaining_fraction.is_finite() {
                continue;
            }
            let w = b.window.to_ascii_lowercase();
            let bid = b.bucket_id.to_ascii_lowercase();
            if w.contains("week") || bid.contains("week") || w.contains("7d") || bid.contains("7d") {
                pick_earliest(&mut weekly, &b.reset_time);
            } else if w.contains("5h") || w.contains("hour") || bid.contains("5h") {
                pick_earliest(&mut five_h, &b.reset_time);
            }
        }
        (weekly, five_h)
    };

    let gemini_group = q
        .quota_groups
        .iter()
        .find(|g| crate::core::quota::is_gemini_primary_group(g) && !g.buckets.is_empty());

    let gemini_5h_from_models = || -> Option<AccountResetInfo> {
        let mut best: Option<AccountResetInfo> = None;
        for m in &q.models {
            let n = m.name.to_ascii_lowercase();
            if !n.starts_with("claude") && !n.starts_with("gpt") {
                pick_earliest(&mut best, &m.reset_time);
            }
        }
        best
    };

    if let Some(group) = gemini_group {
        let (weekly, mut five_h) = extract_from_group(group);
        if five_h.is_none() {
            five_h = gemini_5h_from_models();
        }
        return (weekly, five_h);
    }

    let has_gemini_model = q.models.iter().any(|m| {
        let n = m.name.to_ascii_lowercase();
        !n.starts_with("claude") && !n.starts_with("gpt")
    });
    if has_gemini_model {
        return (None, gemini_5h_from_models());
    }

    if let Some(group) = q.quota_groups.iter().find(|g| !g.buckets.is_empty()) {
        return extract_from_group(group);
    }

    let mut fallback_5h: Option<AccountResetInfo> = None;
    for m in &q.models {
        pick_earliest(&mut fallback_5h, &m.reset_time);
    }
    (None, fallback_5h)
}

/// 将模型 ID / displayName 归一化为 Antigravity Tools 风格短名 + 家族去重键 + 展示优先级。
///
/// 合并同一模型的 `-high / -medium / -low / -thinking / -tiered` 档位变体，让卡片精确展示账号真实拥有的模型能力。
pub fn normalize_model_chip(name: &str, display_name: Option<&str>) -> (u8, String, String) {
    let lower = name.trim().to_ascii_lowercase();
    let disp = display_name.unwrap_or("").trim();
    let disp_lower = disp.to_ascii_lowercase();

    // 抽主版本号（支持 5-5 / 4-6 / 3.8 / 3.1 / 4 等）
    let extract_ver = |s: &str, prefix: &str| -> Option<String> {
        let rest = s.split(prefix).nth(1)?;
        let mut segs: Vec<&str> = Vec::new();
        for tok in rest.split(|c: char| !c.is_ascii_digit() && c != '.') {
            if tok.is_empty() {
                if !segs.is_empty() {
                    break;
                }
                continue;
            }
            if tok.chars().all(|c| c.is_ascii_digit() || c == '.') {
                segs.push(tok);
                if tok.contains('.') || segs.len() >= 2 {
                    break;
                }
            } else {
                break;
            }
        }
        if segs.is_empty() {
            None
        } else if segs[0].contains('.') {
            Some(segs[0].to_string())
        } else {
            Some(segs.join("."))
        }
    };

    // 0) Gemini 4 / Argon / Carbon / Neon / Hydrogen 旗舰
    if lower.contains("argon") || disp_lower.contains("argon") {
        return (0, "g4-argon".into(), "G4 Argon".into());
    }
    if lower.contains("carbon") || disp_lower.contains("carbon") {
        return (1, "g4-carbon".into(), "G4 Carbon".into());
    }
    if lower.contains("neon") || disp_lower.contains("neon") {
        return (2, "g4-neon".into(), "G4 Neon".into());
    }
    if lower.contains("hydrogen") || disp_lower.contains("hydrogen") {
        return (3, "g4-hydrogen".into(), "G4 Hydrogen".into());
    }
    if lower.starts_with("gemini-4") || disp_lower.contains("gemini 4") {
        let label = if lower.contains("flash") {
            "G4 Flash".to_string()
        } else if lower.contains("pro") {
            "G4 Pro".to_string()
        } else {
            "Gemini 4".to_string()
        };
        let key = format!("g4-{}", label.to_ascii_lowercase());
        return (4, key, label);
    }

    // 1) Gemini Pro (3.1 / 3 / 2.5)
    if lower.starts_with("gemini-") && lower.contains("pro") {
        let ver = extract_ver(&lower, "gemini-").unwrap_or_else(|| "3".into());
        return (10, format!("gemini-{ver}-pro"), format!("G{ver} Pro"));
    }

    // 2) Claude Opus（合并 high/medium/low/thinking 变体）
    if lower.starts_with("claude-opus") || disp_lower.contains("claude opus") {
        let ver = extract_ver(&lower, "opus-")
            .or_else(|| extract_ver(&disp_lower, "opus "))
            .unwrap_or_default();
        let label = if ver.is_empty() {
            "Opus".into()
        } else {
            format!("Opus {ver}")
        };
        return (20, format!("claude-opus-{ver}"), label);
    }

    // 3) Claude Sonnet（合并 high/medium/low/thinking 变体）
    if lower.starts_with("claude-sonnet") || disp_lower.contains("claude sonnet") {
        let ver = extract_ver(&lower, "sonnet-")
            .or_else(|| extract_ver(&disp_lower, "sonnet "))
            .unwrap_or_default();
        let label = if ver.is_empty() {
            "Sonnet".into()
        } else {
            format!("Sonnet {ver}")
        };
        return (25, format!("claude-sonnet-{ver}"), label);
    }

    // 4) 其他 Claude / GPT
    if lower.starts_with("claude") {
        let clean = disp
            .replace("Claude ", "")
            .split('(')
            .next()
            .unwrap_or("Claude")
            .trim()
            .to_string();
        return (28, format!("claude-{}", clean.to_ascii_lowercase()), clean);
    }
    if lower.starts_with("gpt") {
        let label = if lower.contains("oss") {
            "GPT OSS".to_string()
        } else if !disp.is_empty() {
            disp.split('(').next().unwrap_or(disp).trim().to_string()
        } else {
            "GPT".to_string()
        };
        return (30, format!("gpt-{}", label.to_ascii_lowercase()), label);
    }

    // 5) Gemini Flash / Lite / Image
    if lower.starts_with("gemini-") {
        let ver = extract_ver(&lower, "gemini-").unwrap_or_default();
        if lower.contains("image") {
            let label = if ver.is_empty() {
                "G Image".into()
            } else {
                format!("G{ver} Image")
            };
            return (55, format!("gemini-{ver}-image"), label);
        }
        if lower.contains("lite") {
            let label = if ver.is_empty() {
                "G Lite".into()
            } else {
                format!("G{ver} Lite")
            };
            return (50, format!("gemini-{ver}-lite"), label);
        }
        if lower.contains("flash") {
            let label = if ver.is_empty() {
                "G Flash".into()
            } else {
                format!("G{ver} Flash")
            };
            return (40, format!("gemini-{ver}-flash"), label);
        }
    }

    let fallback = if !disp.is_empty() {
        disp.split('(').next().unwrap_or(disp).trim().to_string()
    } else {
        name.trim().to_string()
    };
    (80, lower, fallback)
}

/// 提取最多 4 项关键模型配额（Antigravity Tools 风格：优先按真实 `models` 归并展示具体模型，
/// 让满血 Paid/Pixel Pro 与无高级模型的学生/Jio Pro 一目了然；仅当 `models` 为空时回退 `quota_groups`）。
pub fn extract_key_quotas(acc: &AccountRecord) -> Vec<(String, i32, String)> {
    let Some(ref q) = acc.quota else {
        return Vec::new();
    };

    if !q.models.is_empty() {
        // key -> (rank, label, min_pct, reset_raw)
        let mut merged: std::collections::HashMap<String, (u8, String, i32, String)> =
            std::collections::HashMap::new();
        for m in &q.models {
            let (rank, key, label) = normalize_model_chip(&m.name, m.display_name.as_deref());
            let pct = m.percentage.clamp(0, 100);
            merged
                .entry(key)
                .and_modify(|entry| {
                    if pct < entry.2 {
                        entry.2 = pct;
                        if !m.reset_time.trim().is_empty() {
                            entry.3 = m.reset_time.clone();
                        }
                    } else if entry.3.is_empty() && !m.reset_time.trim().is_empty() {
                        entry.3 = m.reset_time.clone();
                    }
                })
                .or_insert((rank, label, pct, m.reset_time.clone()));
        }

        let mut items: Vec<(u8, String, i32, String)> = merged.into_values().collect();
        items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        items.truncate(4);
        return items
            .into_iter()
            .map(|(_, label, pct, reset)| (label, pct, short_reset_time(&reset)))
            .collect();
    }

    // 仅当该快照没有 models 列表时，退回 quota_groups 精简短名展示
    let mut out = Vec::new();
    for g in &q.quota_groups {
        let (pct_opt, reset) = crate::core::quota::pick_strictest_bucket(&g.buckets);
        if let Some(pct) = pct_opt {
            let gn = g.display_name.to_ascii_lowercase();
            let short_name = if gn.contains("argon") {
                "G4 Argon".to_string()
            } else if gn.contains("carbon") {
                "G4 Carbon".to_string()
            } else if gn.contains("claude") || gn.contains("gpt") || gn.contains("3p") {
                "Claude / GPT".to_string()
            } else if gn.contains("gemini") {
                "Gemini".to_string()
            } else {
                g.display_name.clone()
            };
            out.push((
                short_name,
                pct,
                short_reset_time(reset.as_deref().unwrap_or("")),
            ));
        }
    }
    out.truncate(4);
    out
}

/// CPA 风格单条额度窗口（5 小时限额 / 周限额）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CpaQuotaBucketRow {
    pub pct: i32,
    pub reset_text: String,
    pub reset_raw: String,
}

/// CPA 风格分组额度视图（GEMINI 模型 / CLAUDE 和 GPT 模型 / 独立旗舰组）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CpaQuotaGroupView {
    pub title: String,
    pub model_tags: Vec<String>,
    /// 若该账号未开放此分组的高级模型（如学生/Jio Pro 无 Claude），显示淡灰「未开放」提示而非假绿条
    pub unavailable_hint: Option<String>,
    pub five_h: Option<CpaQuotaBucketRow>,
    pub weekly: Option<CpaQuotaBucketRow>,
}

fn extract_group_5h_weekly_rows(
    group: &crate::core::models::QuotaGroup,
) -> (Option<CpaQuotaBucketRow>, Option<CpaQuotaBucketRow>) {
    let mut five_h: Option<(i32, String)> = None;
    let mut weekly: Option<(i32, String)> = None;
    for b in &group.buckets {
        if !b.remaining_fraction.is_finite() {
            continue;
        }
        let pct = (b.remaining_fraction * 100.0).round().clamp(0.0, 100.0) as i32;
        let w = b.window.to_ascii_lowercase();
        let bid = b.bucket_id.to_ascii_lowercase();
        let is_weekly = w.contains("week") || bid.contains("week") || w.contains("7d") || bid.contains("7d");
        let target = if is_weekly { &mut weekly } else { &mut five_h };
        let replace = match target {
            None => true,
            Some((old_pct, old_rt)) => pct < *old_pct || (pct == *old_pct && old_rt.is_empty() && !b.reset_time.is_empty()),
        };
        if replace {
            *target = Some((pct, b.reset_time.clone()));
        }
    }
    (
        five_h.map(|(pct, rt)| CpaQuotaBucketRow {
            pct,
            reset_text: format_reset_cn(&rt),
            reset_raw: rt,
        }),
        weekly.map(|(pct, rt)| CpaQuotaBucketRow {
            pct,
            reset_text: format_reset_cn(&rt),
            reset_raw: rt,
        }),
    )
}

/// 从官方 `retrieveUserQuotaSummary` 返回的 `group.description` 中提取真实用户可见模型短签。
/// 例：`"Models within this group: Gemini 4 Neon, Gemini 4 Carbon, Gemini 4 Hydrogen, Orchestrator (Neon)..."`
/// -> `["G4 Carbon", "G4 Neon", "G4 Hydrogen"]`。
pub fn parse_group_description_tags(desc: &str) -> Vec<String> {
    let body = desc
        .split_once(':')
        .map(|(_, rhs)| rhs)
        .unwrap_or(desc)
        .trim();
    if body.is_empty() {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    let mut ranked: Vec<(u8, String)> = Vec::new();
    for raw in body.split(',') {
        let item = raw.trim();
        if item.is_empty() {
            continue;
        }
        let lower = item.to_ascii_lowercase();
        // 跳过 Orchestrator (...) 冗余别名（同属 Neon/Carbon/Argon 家族）
        if lower.starts_with("orchestrator") {
            continue;
        }
        let (rank, key, label) = if lower == "gemini pro" {
            (12u8, "gemini-pro".into(), "Gemini Pro".into())
        } else if lower == "gemini flash" {
            (42u8, "gemini-flash".into(), "Gemini Flash".into())
        } else {
            normalize_model_chip(item, Some(item))
        };
        if seen.insert(key) {
            ranked.push((rank, label));
        }
    }
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    ranked.into_iter().take(3).map(|(_, l)| l).collect()
}

/// 账号实际具备的模型能力摘要（综合 `quota_groups` 描述与 `models` 清单，与卡片展示 100% 一致）。
/// 用于区分“含 Gemini 4 旗舰 / Claude 的满血有效号”与“仅 G4 Hydrogen / Flash 的残血 Pro 或 Free 号”。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccountModelCaps {
    pub g4_argon: bool,
    pub g4_carbon: bool,
    pub g4_neon: bool,
    pub g4_hydrogen: bool,
    pub claude: bool,
}

impl AccountModelCaps {
    /// 是否具备 Gemini 4 旗舰模型（Argon / Carbon / Neon；仅 Hydrogen 不算旗舰）。
    pub fn has_g4_flagship(&self) -> bool {
        self.g4_argon || self.g4_carbon || self.g4_neon
    }

    /// 是否具备任意高级模型（Gemini 4 旗舰或 Claude Opus / Sonnet）。
    pub fn has_advanced(&self) -> bool {
        self.has_g4_flagship() || self.claude
    }

    /// 是否同时具备 Gemini 4 旗舰与 Claude（满血主力号）。
    pub fn is_full_flagship(&self) -> bool {
        self.has_g4_flagship() && self.claude
    }
}

pub fn account_model_caps(acc: &AccountRecord) -> AccountModelCaps {
    let mut caps = AccountModelCaps::default();
    let Some(ref q) = acc.quota else {
        return caps;
    };

    fn mark_text(caps: &mut AccountModelCaps, text: &str) {
        let lower = text.to_ascii_lowercase();
        if lower.contains("argon") {
            caps.g4_argon = true;
        }
        if lower.contains("carbon") {
            caps.g4_carbon = true;
        }
        if lower.contains("neon") {
            caps.g4_neon = true;
        }
        if lower.contains("hydrogen") {
            caps.g4_hydrogen = true;
        }
        if lower.contains("claude") || lower.contains("opus") || lower.contains("sonnet") {
            caps.claude = true;
        }
    }

    for g in &q.quota_groups {
        let gn = g.display_name.to_ascii_lowercase();
        if gn.contains("argon") {
            caps.g4_argon = true;
        }
        if gn.contains("carbon") {
            caps.g4_carbon = true;
        }
        if gn.contains("neon") {
            caps.g4_neon = true;
        }
        if !g.buckets.is_empty()
            && (gn.contains("claude")
                || gn.contains("3p")
                || g.buckets
                    .iter()
                    .any(|b| b.bucket_id.to_ascii_lowercase().starts_with("3p")))
        {
            caps.claude = true;
        }
        if let Some(desc) = g.description.as_deref() {
            // 跳过 Orchestrator (...) 冗余别名，仅按真实模型名判定
            let body = desc.split_once(':').map(|(_, rhs)| rhs).unwrap_or(desc);
            for raw in body.split(',') {
                let item = raw.trim();
                if !item.is_empty() && !item.to_ascii_lowercase().starts_with("orchestrator") {
                    mark_text(&mut caps, item);
                }
            }
        }
    }

    for m in &q.models {
        mark_text(&mut caps, &m.name);
        if let Some(disp) = m.display_name.as_deref() {
            mark_text(&mut caps, disp);
        }
    }

    caps
}

/// 生成账号的出口 IP 归属键（优先按实测公网 IP 归并，即使不同节点名指向同一公网 IP 也能防撞；未测 IP 时回退 proxy_id）。
pub fn account_ip_group_key(acc: &AccountRecord, proxy: Option<&crate::core::models::ProxyNode>) -> String {
    if let Some(p) = proxy {
        if let Some(ip) = p
            .last_egress_ip
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return format!("ip:{}", ip.to_ascii_lowercase());
        }
        return format!("proxy:{}", p.id);
    }
    format!("acc:{}", acc.id)
}

/// 编排队列的相邻同 IP 冲突诊断结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelayIpCollisionReport {
    /// 相邻位置 `(i-1, i)` 同 IP 的索引集合（存后一项索引 `i`，用于高亮对应 `→` 箭头）。
    pub colliding_indices: std::collections::HashSet<usize>,
    /// 队列首尾回环（最后一位 → 第一位）是否同 IP。
    pub wrap_collision: bool,
}

impl RelayIpCollisionReport {
    pub fn total_collisions(&self) -> usize {
        self.colliding_indices.len() + usize::from(self.wrap_collision)
    }
}

pub fn analyze_relay_ip_collisions(
    order: &[String],
    accounts: &[AccountRecord],
    proxies: &[crate::core::models::ProxyNode],
) -> RelayIpCollisionReport {
    let mut report = RelayIpCollisionReport::default();
    if order.len() < 2 {
        return report;
    }
    let key_of = |acc_id: &str| -> Option<String> {
        let acc = accounts.iter().find(|a| a.id == acc_id)?;
        let proxy = acc
            .bound_proxy_id
            .as_deref()
            .and_then(|pid| proxies.iter().find(|p| p.id == pid));
        Some(account_ip_group_key(acc, proxy))
    };

    let keys: Vec<Option<String>> = order.iter().map(|id| key_of(id)).collect();
    for i in 1..keys.len() {
        if let (Some(prev), Some(curr)) = (&keys[i - 1], &keys[i]) {
            if prev == curr {
                report.colliding_indices.insert(i);
            }
        }
    }
    if keys.len() >= 2 {
        if let (Some(first), Some(last)) = (keys.first().and_then(|k| k.as_ref()), keys.last().and_then(|k| k.as_ref())) {
            if first == last {
                report.wrap_collision = true;
            }
        }
    }
    report
}

/// 智能编排算法：按出口 IP 分桶，贪心最大剩余桶优先 + 最大冷却间距交错排布，
/// 数学保证在 `max_same_ip <= ceil(N/2)` 时相邻（含首尾回环）同 IP 冲突数为 0，
/// 同桶内优先排布满血（G4 旗舰 + Claude）、高阶（ULTRA > PRO）及高余量账号。
pub fn smart_arrange_relay_order(
    candidates: &[&AccountRecord],
    proxies: &[crate::core::models::ProxyNode],
) -> Vec<String> {
    use std::collections::{BTreeMap, HashMap, VecDeque};

    if candidates.is_empty() {
        return Vec::new();
    }

    #[derive(Clone)]
    struct Item {
        id: String,
        quality: (u8, u8, i32, i32, String),
    }

    let mut buckets: BTreeMap<String, Vec<Item>> = BTreeMap::new();
    for acc in candidates {
        let proxy = acc
            .bound_proxy_id
            .as_deref()
            .and_then(|pid| proxies.iter().find(|p| p.id == pid));
        let ip_key = account_ip_group_key(acc, proxy);
        let caps = account_model_caps(acc);
        let model_rank: u8 = if caps.is_full_flagship() {
            0
        } else if caps.has_advanced() {
            1
        } else {
            2
        };
        let tier_rank: u8 = match acc.tier_label() {
            "ULTRA" => 0,
            "PRO" => 1,
            "FREE" => 2,
            _ => 3,
        };
        let (w_pct, h5_pct) = extract_w_5h_summary(acc);
        let h5_key = -h5_pct.unwrap_or(-1);
        let w_key = -w_pct.unwrap_or(-1);
        buckets.entry(ip_key).or_default().push(Item {
            id: acc.id.clone(),
            quality: (
                model_rank,
                tier_rank,
                h5_key,
                w_key,
                acc.email.to_ascii_lowercase(),
            ),
        });
    }

    let mut queues: BTreeMap<String, VecDeque<Item>> = BTreeMap::new();
    let mut total = 0usize;
    for (k, mut items) in buckets {
        items.sort_by(|a, b| a.quality.cmp(&b.quality));
        total += items.len();
        queues.insert(k, VecDeque::from(items));
    }

    let mut result = Vec::with_capacity(total);
    let mut prev_ip: Option<String> = None;
    let mut first_ip: Option<String> = None;
    let mut last_used_pos: HashMap<String, usize> = HashMap::new();

    for pos in 0..total {
        let is_last = pos + 1 == total && total >= 2;
        let chosen_key = queues
            .iter()
            .filter(|(_, q)| !q.is_empty())
            .max_by(|(ka, qa), (kb, qb)| {
                let score = |k: &String, q: &VecDeque<Item>| {
                    let not_prev = prev_ip.as_deref() != Some(k.as_str());
                    let not_wrap = !is_last || first_ip.as_deref() != Some(k.as_str());
                    let rem = q.len();
                    // 倒数第二位若剩余数打平，优先消耗与首位同 IP 的桶，避免被迫留到末位触发首尾回环冲突
                    let drain_first_before_last =
                        pos + 2 == total && first_ip.as_deref() == Some(k.as_str());
                    let last_pos = last_used_pos.get(k).copied().unwrap_or(0);
                    let rev_last_pos = usize::MAX - last_pos;
                    let head = q.front().unwrap();
                    // 优先：不撞前一位 -> 末位不撞首位 -> 剩余数量最大 -> 倒数第二位优先消化首位桶 -> 距离上次使用最远 -> 账号质量最优
                    (
                        not_prev,
                        not_wrap,
                        rem,
                        drain_first_before_last,
                        rev_last_pos,
                        std::cmp::Reverse(head.quality.clone()),
                    )
                };
                score(ka, qa).cmp(&score(kb, qb))
            })
            .map(|(k, _)| k.clone());

        let Some(k) = chosen_key else {
            break;
        };
        if let Some(item) = queues.get_mut(&k).and_then(|q| q.pop_front()) {
            result.push(item.id);
            if first_ip.is_none() {
                first_ip = Some(k.clone());
            }
            prev_ip = Some(k.clone());
            last_used_pos.insert(k, pos + 1);
        }
    }

    result
}

/// 提取 CPA 风格分组配额视图（GEMINI 模型 + CLAUDE 和 GPT 模型，每组拆出 5 小时限额与周限额两条清晰进度条，
/// 优先从官方 `group.description` 提取真实开放模型如 `G4 Carbon / G4 Neon / G4 Hydrogen` 与 `Opus 5.5`，
/// 绝不拿内部底层 `gemini-3.8-flash-tiered` 冒充 Gemini 旗舰）。
pub fn extract_cpa_quota_groups(acc: &AccountRecord) -> Vec<CpaQuotaGroupView> {
    let Some(ref q) = acc.quota else {
        return Vec::new();
    };
    if q.quota_groups.is_empty() && q.models.is_empty() {
        return Vec::new();
    }

    // 1. 按 Gemini / Claude&GPT 收集账号实际拥有的去重模型短签与 fallback 余量
    let mut gemini_models: Vec<(u8, String, i32, String)> = Vec::new();
    let mut claude_models: Vec<(u8, String, i32, String)> = Vec::new();
    let mut seen_gemini = std::collections::HashSet::new();
    let mut seen_claude = std::collections::HashSet::new();

    let mut sorted_models: Vec<(u8, String, String, i32, String, bool)> = Vec::new();
    for m in &q.models {
        let lower = m.name.to_ascii_lowercase();
        let (rank, key, label) = normalize_model_chip(&m.name, m.display_name.as_deref());
        let is_claude_or_gpt = lower.starts_with("claude") || lower.starts_with("gpt");
        sorted_models.push((
            rank,
            key,
            label,
            m.percentage.clamp(0, 100),
            m.reset_time.clone(),
            is_claude_or_gpt,
        ));
    }
    sorted_models.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));

    for (rank, key, label, pct, rt, is_3p) in sorted_models {
        if is_3p {
            if seen_claude.insert(key) {
                claude_models.push((rank, label, pct, rt));
            }
        } else if seen_gemini.insert(key) {
            gemini_models.push((rank, label, pct, rt));
        }
    }

    // 2. 匹配官方 quota_groups
    let gemini_group = q.quota_groups.iter().find(|g| {
        let gn = g.display_name.to_ascii_lowercase();
        (gn.contains("gemini") && !gn.contains("argon") && !gn.contains("carbon"))
            || g.buckets
                .iter()
                .any(|b| b.bucket_id.to_ascii_lowercase().starts_with("gemini"))
    });
    let claude_group = q.quota_groups.iter().find(|g| {
        let gn = g.display_name.to_ascii_lowercase();
        gn.contains("claude")
            || gn.contains("gpt")
            || gn.contains("3p")
            || g.buckets
                .iter()
                .any(|b| b.bucket_id.to_ascii_lowercase().starts_with("3p"))
    });

    let mut out = Vec::new();

    // 分组 1：GEMINI 模型
    let (mut g_5h, g_weekly) = gemini_group
        .map(extract_group_5h_weekly_rows)
        .unwrap_or((None, None));
    if g_5h.is_none() && !gemini_models.is_empty() {
        let worst = gemini_models.iter().min_by_key(|m| m.2).unwrap();
        g_5h = Some(CpaQuotaBucketRow {
            pct: worst.2,
            reset_text: format_reset_cn(&worst.3),
            reset_raw: worst.3.clone(),
        });
    }
    // 优先使用官方 group.description；缺省时仅展示明确的 Gemini 4 / Pro（rank <= 10），不拿内部 3.8-flash-tiered 冒充主模型
    let gemini_desc_tags = gemini_group
        .and_then(|g| g.description.as_deref())
        .map(parse_group_description_tags)
        .unwrap_or_default();
    let gemini_tags: Vec<String> = if !gemini_desc_tags.is_empty() {
        gemini_desc_tags
    } else {
        gemini_models
            .iter()
            .filter(|m| m.0 <= 10)
            .take(3)
            .map(|m| m.1.clone())
            .collect()
    };
    if g_5h.is_some() || g_weekly.is_some() || !gemini_tags.is_empty() {
        out.push(CpaQuotaGroupView {
            title: "GEMINI 模型".into(),
            model_tags: gemini_tags,
            unavailable_hint: None,
            five_h: g_5h,
            weekly: g_weekly,
        });
    }

    // 分组 2：CLAUDE 和 GPT 模型
    let has_claude_models = !claude_models.is_empty();
    let claude_desc_tags = claude_group
        .and_then(|g| g.description.as_deref())
        .map(parse_group_description_tags)
        .unwrap_or_default();
    let claude_tags: Vec<String> = if !claude_desc_tags.is_empty() {
        claude_desc_tags
    } else {
        claude_models.iter().take(3).map(|m| m.1.clone()).collect()
    };
    let (mut c_5h, c_weekly) = claude_group
        .map(extract_group_5h_weekly_rows)
        .unwrap_or((None, None));
    if c_5h.is_none() && has_claude_models {
        let worst = claude_models.iter().min_by_key(|m| m.2).unwrap();
        c_5h = Some(CpaQuotaBucketRow {
            pct: worst.2,
            reset_text: format_reset_cn(&worst.3),
            reset_raw: worst.3.clone(),
        });
    }

    // 若账号已拉到具体 models 列表，却完全不含 Claude/GPT，明确展示「未开放」（区分学生/Jio Pro 与满血 Pro）
    if !q.models.is_empty() && !has_claude_models && claude_group.is_none() {
        out.push(CpaQuotaGroupView {
            title: "CLAUDE 和 GPT 模型".into(),
            model_tags: Vec::new(),
            unavailable_hint: Some("未开放".into()),
            five_h: None,
            weekly: None,
        });
    } else if c_5h.is_some() || c_weekly.is_some() || has_claude_models {
        out.push(CpaQuotaGroupView {
            title: "CLAUDE 和 GPT 模型".into(),
            model_tags: claude_tags,
            unavailable_hint: None,
            five_h: c_5h,
            weekly: c_weekly,
        });
    }

    // 分组 3+：若存在独立 Argon / Carbon 组，追加展示
    for g in &q.quota_groups {
        let gn = g.display_name.to_ascii_lowercase();
        let is_extra = gn.contains("argon") || gn.contains("carbon");
        if is_extra {
            let (e_5h, e_w) = extract_group_5h_weekly_rows(g);
            if e_5h.is_some() || e_w.is_some() {
                out.push(CpaQuotaGroupView {
                    title: g.display_name.to_ascii_uppercase(),
                    model_tags: Vec::new(),
                    unavailable_hint: None,
                    five_h: e_5h,
                    weekly: e_w,
                });
            }
        }
    }

    out
}

fn render_cpa_quota_bar_row(
    label: &'static str,
    row: Option<&CpaQuotaBucketRow>,
    palette: &Palette,
) -> AnyElement {
    use crate::ui::theme::QuotaBarStyle;

    let (pct_opt, pct_text, reset_text, color) = match row {
        Some(r) => {
            let c = palette.quota_color(r.pct);
            let status_txt = if r.pct <= 0 {
                "已耗尽 0%".to_string()
            } else {
                format!("可用 {}%", r.pct)
            };
            let formatted = if !r.reset_raw.trim().is_empty() {
                format_reset_by_mode(&r.reset_raw, palette.quota_reset_format)
            } else {
                r.reset_text.clone()
            };
            let rt = if formatted.is_empty() {
                "-".to_string()
            } else {
                formatted
            };
            (Some(r.pct), status_txt, rt, c)
        }
        None => (None, "-".to_string(), String::new(), palette.border),
    };

    let meter: AnyElement = match palette.quota_bar_style {
        QuotaBarStyle::Continuous => div()
            .w_full()
            .h(zpx(4.5))
            .rounded_full()
            .bg(palette.subtle_bg)
            .overflow_hidden()
            .when_some(pct_opt, |el, pct| {
                el.child(
                    div()
                        .w(relative(pct.clamp(0, 100) as f32 / 100.0))
                        .h_full()
                        .rounded_full()
                        .bg(color),
                )
            })
            .into_any_element(),
        QuotaBarStyle::Segmented => {
            let filled = pct_opt
                .map(|p| ((p.clamp(0, 100) as f32) / 10.0).ceil() as usize)
                .unwrap_or(0)
                .min(10);
            let mut seg_row = h_flex().w_full().gap(zpx(3.));
            for i in 0..10 {
                seg_row = seg_row.child(
                    div()
                        .flex_1()
                        .h(zpx(5.5))
                        .rounded_sm()
                        .bg(if i < filled {
                            color
                        } else {
                            palette.subtle_bg
                        }),
                );
            }
            seg_row.into_any_element()
        }
        QuotaBarStyle::Dots => {
            let filled = pct_opt
                .map(|p| ((p.clamp(0, 100) as f32) / 10.0).ceil() as usize)
                .unwrap_or(0)
                .min(10);
            let mut dots = h_flex().w_full().items_center().gap(zpx(5.));
            for i in 0..10 {
                dots = dots.child(
                    div()
                        .size(zpx(6.5))
                        .rounded_full()
                        .bg(if i < filled {
                            color
                        } else {
                            palette.subtle_bg
                        })
                        .when(i >= filled, |el| {
                            el.border_1().border_color(palette.border)
                        }),
                );
            }
            dots.into_any_element()
        }
    };

    v_flex()
        .w_full()
        .gap(zpx(4.))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(zpx(8.))
                .child(
                    div()
                        .text_size(zpx(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_primary)
                        .child(label),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(zpx(6.))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(zpx(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if pct_opt.is_some() {
                                    color
                                } else {
                                    palette.text_faint
                                })
                                .child(pct_text),
                        )
                        .when(!reset_text.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(zpx(10.))
                                    .text_color(palette.text_faint)
                                    .truncate()
                                    .child(reset_text),
                            )
                        }),
                ),
        )
        .child(meter)
        .into_any_element()
}

/// CPA 风格白底细边分组额度面板：
/// `GEMINI 模型`（5 小时限额 + 周限额） / 分割线 / `CLAUDE 和 GPT 模型`（5 小时限额 + 周限额或「未开放」），
/// 每组标题旁附账号实际拥有的核心模型微胶囊，兼顾极简美感与渠道权限透明度。
pub fn render_cpa_quota_panel(
    groups: &[CpaQuotaGroupView],
    palette: &Palette,
) -> AnyElement {
    let mut panel = v_flex()
        .w_full()
        .px(zpx(12.))
        .py(zpx(10.))
        .gap(zpx(9.))
        .rounded_xl()
        .bg(palette.muted_surface_bg)
        .border_1()
        .border_color(palette.border);

    for (idx, g) in groups.iter().enumerate() {
        let mut section = v_flex()
            .w_full()
            .gap(zpx(6.))
            .when(idx > 0, |el| {
                el.pt(zpx(8.)).border_t_1().border_color(palette.divider)
            });

        // 组标题 + 模型能力短签 / 未开放态
        let mut title_row = h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(zpx(6.))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(zpx(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text_secondary)
                    .child(g.title.clone()),
            );

        if let Some(ref hint) = g.unavailable_hint {
            title_row = title_row.child(
                div()
                    .px(zpx(6.5))
                    .py(zpx(1.))
                    .rounded_full()
                    .bg(palette.subtle_bg)
                    .border_1()
                    .border_color(palette.border)
                    .text_size(zpx(9.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.text_faint)
                    .child(hint.clone()),
            );
            section = section.child(title_row);
        } else {
            if !g.model_tags.is_empty() {
                let mut tags_row = h_flex().items_center().gap(zpx(4.)).flex_wrap();
                for tag in &g.model_tags {
                    tags_row = tags_row.child(
                        div()
                            .px(zpx(5.5))
                            .py(zpx(0.5))
                            .rounded_md()
                            .bg(palette.card_solid_bg)
                            .border_1()
                            .border_color(palette.border)
                            .text_size(zpx(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.text_muted)
                            .child(tag.clone()),
                    );
                }
                title_row = title_row.child(tags_row);
            }
            section = section.child(title_row);
            section = section.child(render_cpa_quota_bar_row(
                "5 小时限额",
                g.five_h.as_ref(),
                palette,
            ));
            if g.weekly.is_some() {
                section = section.child(render_cpa_quota_bar_row(
                    "周限额",
                    g.weekly.as_ref(),
                    palette,
                ));
            }
        }

        panel = panel.child(section);
    }

    panel.into_any_element()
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

/// 统一圆角卡片容器原语（供 ACP / MCP / 网络 / 设置等页面共用，杜绝卡片内再套边框）。
pub fn section_card(palette: &Palette) -> Div {
    v_flex()
        .w_full()
        .p(zpx(16.))
        .gap(zpx(12.))
        .rounded_2xl()
        .bg(palette.card_bg)
        .border_1()
        .border_color(palette.border)
        .shadow(palette.card_shadow(false))
}

/// 统一卡片区块标题行。
pub fn section_title(icon: CatalogIcon, title: &str, palette: &Palette) -> Div {
    h_flex()
        .items_center()
        .gap(zpx(7.))
        .child(lucide_icon(icon, 14., palette.accent_indigo))
        .child(
            div()
                .text_size(zpx(13.5))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.text_primary)
                .child(title.to_string()),
        )
}

/// 统一分段胶囊外轨（供全站分段切换共用）。
pub fn pill_track(palette: &Palette) -> Div {
    h_flex()
        .p(zpx(3.))
        .rounded_lg()
        .bg(palette.subtle_bg)
        .border_1()
        .border_color(palette.border)
        .gap(zpx(2.))
}

/// 卡片内通用备注槽位（未编辑时展示独立备注胶囊或低噪 `+ 添加备注`，编辑态原地展开输入框）。
///
/// - 账号备注展示强制经 `ws.display_account_notes` 处理；
/// - `privacy_masked && is_account` 时禁止进入编辑态并提示先关闭隐私遮蔽，严防 `***` 落库。
pub fn render_inline_note_slot(
    ws: &Workspace,
    target: InlineNoteTarget,
    raw_notes: &str,
    placeholder_add: &'static str,
    this: &Entity<Workspace>,
    palette: &Palette,
) -> AnyElement {
    let is_account = matches!(target, InlineNoteTarget::Account(_));
    let id_suffix = match &target {
        InlineNoteTarget::Account(id) => format!("acc-{id}"),
        InlineNoteTarget::Proxy(id) => format!("proxy-{id}"),
    };
    let privacy_locked = is_account && ws.is_privacy_masked();

    if let Some(ref editor) = ws.inline_note_editor {
        if editor.target == target {
            let this_save = this.clone();
            let this_cancel = this.clone();
            return h_flex()
                .id(SharedString::from(format!("note-editor-{id_suffix}")))
                .w_full()
                .items_center()
                .gap(zpx(6.))
                .px(zpx(7.))
                .py(zpx(4.))
                .rounded_xl()
                .bg(palette.card_solid_bg)
                .border_1()
                .border_color(palette.accent_border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(div().flex_1().min_w_0().child(Input::new(&editor.input)))
                .child(
                    div()
                        .id(SharedString::from(format!("note-save-{id_suffix}")))
                        .test_support()
                        .flex_shrink_0()
                        .px(zpx(8.))
                        .py(zpx(4.))
                        .rounded_md()
                        .bg(palette.primary_bg)
                        .cursor_pointer()
                        .text_size(zpx(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.primary_fg)
                        .on_click(move |_, _, cx| {
                            let _ = this_save.update(cx, |w, cx| w.save_inline_note(cx));
                        })
                        .child("保存"),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("note-cancel-{id_suffix}")))
                        .test_support()
                        .flex_shrink_0()
                        .px(zpx(6.))
                        .py(zpx(4.))
                        .rounded_md()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.subtle_bg)
                        .cursor_pointer()
                        .text_size(zpx(10.5))
                        .text_color(palette.text_secondary)
                        .on_click(move |_, _, cx| {
                            let _ = this_cancel.update(cx, |w, cx| w.cancel_inline_note_editor(cx));
                        })
                        .child("取消"),
                )
                .into_any_element();
        }
    }

    let trimmed = raw_notes.trim();
    let has_note = !trimmed.is_empty();
    let display_text = if !has_note {
        if privacy_locked {
            "隐私遮蔽 · 备注已锁定".to_string()
        } else {
            placeholder_add.to_string()
        }
    } else if is_account {
        ws.display_account_notes(trimmed)
    } else {
        trimmed.to_string()
    };

    let this_edit = this.clone();
    let target_click = target;

    h_flex()
        .id(SharedString::from(format!("note-chip-{id_suffix}")))
        .test_support()
        .w_full()
        .min_w_0()
        .items_center()
        .justify_between()
        .gap(zpx(6.))
        .px(zpx(8.5))
        .py(zpx(4.5))
        .rounded_lg()
        .when(has_note, |el| {
            el.bg(palette.accent_tint.opacity(0.55))
                .border_1()
                .border_color(palette.accent_border.opacity(0.45))
        })
        .when(!has_note, |el| {
            el.bg(Hsla::transparent_black())
                .border_1()
                .border_dashed()
                .border_color(palette.border.opacity(0.85))
        })
        .cursor(if privacy_locked {
            CursorStyle::Arrow
        } else {
            CursorStyle::PointingHand
        })
        .hover(|s| {
            if privacy_locked {
                s
            } else {
                s.bg(palette.subtle_bg).border_color(palette.border_strong)
            }
        })
        .on_click(move |_, window, cx| {
            let t = target_click.clone();
            let _ = this_edit.update(cx, |w, cx| {
                w.open_inline_note_editor(t, window, cx);
            });
        })
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(zpx(5.))
                .child(lucide_icon(
                    if privacy_locked {
                        CatalogIcon::EyeOff
                    } else if has_note {
                        CatalogIcon::FileText
                    } else {
                        CatalogIcon::Plus
                    },
                    10.5,
                    if privacy_locked {
                        palette.text_faint
                    } else if has_note {
                        palette.accent_primary
                    } else {
                        palette.text_faint
                    },
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(zpx(10.5))
                        .font_weight(if has_note {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if privacy_locked {
                            palette.text_faint
                        } else if has_note {
                            palette.text_secondary
                        } else {
                            palette.text_faint
                        })
                        .truncate()
                        .child(display_text),
                ),
        )
        .when(!privacy_locked && has_note, |el| {
            el.child(lucide_icon(
                CatalogIcon::Pencil,
                10.,
                palette.text_faint,
            ))
        })
        .into_any_element()
}

/// 卡片「··· 更多」菜单内的单条操作项。
pub fn card_menu_item(
    id: SharedString,
    icon: CatalogIcon,
    label: &'static str,
    color: Hsla,
    active_tint: Option<Hsla>,
    enabled: bool,
    on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
) -> impl IntoElement {
    h_flex()
        .id(id)
        .w_full()
        .items_center()
        .gap(zpx(7.))
        .px(zpx(9.))
        .py(zpx(6.))
        .rounded_lg()
        .when_some(active_tint, |el, bg| el.bg(bg))
        .cursor(if enabled {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        })
        .opacity(if enabled { 1.0 } else { 0.42 })
        .hover(move |s| {
            if enabled {
                s.bg(color.opacity(0.10))
            } else {
                s
            }
        })
        .text_size(zpx(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_click(move |ev, win, cx| {
            if enabled {
                on_click(ev, win, cx);
            }
        })
        .child(lucide_icon(icon, 12.5, color))
        .child(label)
}

/// 紧凑只读备注展示胶囊（用于总览当前会话与接力槽位，统一视觉语言）。
pub fn readonly_note_pill(text: String, palette: &Palette) -> impl IntoElement {
    h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap(zpx(4.5))
        .px(zpx(8.))
        .py(zpx(3.5))
        .rounded_lg()
        .bg(palette.accent_tint.opacity(0.50))
        .border_1()
        .border_color(palette.accent_border.opacity(0.35))
        .child(lucide_icon(
            CatalogIcon::FileText,
            10.,
            palette.accent_primary,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(zpx(10.5))
                .text_color(palette.text_secondary)
                .truncate()
                .child(text),
        )
}

#[cfg(test)]
mod tests {
    use super::{extract_cpa_quota_groups, extract_key_quotas};
    use crate::core::models::{
        AccountRecord, DeviceProfile, ModelQuota, OAuthToken, QuotaBucket, QuotaGroup,
        QuotaSnapshot,
    };

    fn make_acc_with_models(models: Vec<ModelQuota>) -> AccountRecord {
        AccountRecord {
            id: "acc-1".into(),
            email: "test@example.com".into(),
            name: None,
            token: OAuthToken {
                access_token: String::new(),
                refresh_token: String::new(),
                expiry_timestamp: 0,
                id_token: None,
                project_id: None,
                oauth_client_key: None,
            },
            device_profile: DeviceProfile::generate(),
            bound_proxy_id: None,
            browser_profile_dir: None,
            cli_alias: String::new(),
            starred: false,
            quota: Some(QuotaSnapshot {
                subscription_tier: Some("PRO".into()),
                models,
                ..Default::default()
            }),
            disabled: false,
            disabled_reason: None,
            notes: String::new(),
            created_at: 0,
            last_used_at: None,
        }
    }

    fn mq(name: &str, display_name: Option<&str>, pct: i32) -> ModelQuota {
        ModelQuota {
            name: name.into(),
            percentage: pct,
            reset_time: String::new(),
            display_name: display_name.map(ToOwned::to_owned),
        }
    }

    #[test]
    fn parse_reset_timestamp_ms_supports_iso_rfc3339_unix_and_rejects_sentinels() {
        use super::parse_reset_timestamp_ms;

        let rfc_z = parse_reset_timestamp_ms("2026-12-31T10:00:00Z").expect("rfc3339 Z");
        let rfc_off = parse_reset_timestamp_ms("2026-12-31T18:00:00+08:00").expect("rfc3339 +08:00");
        assert_eq!(rfc_z, rfc_off);

        let rfc_ms = parse_reset_timestamp_ms("2026-12-31T10:00:00.250Z").expect("rfc3339 fractional");
        assert_eq!(rfc_ms, rfc_z + 250);

        let iso_naive = parse_reset_timestamp_ms("2026-12-31 10:00:00").expect("iso naive space");
        assert_eq!(iso_naive, rfc_z);

        let iso_t_naive = parse_reset_timestamp_ms("2026-12-31T10:00:00").expect("iso naive T");
        assert_eq!(iso_t_naive, rfc_z);

        let unix_secs = parse_reset_timestamp_ms(&(rfc_z / 1000).to_string()).expect("unix secs");
        assert_eq!(unix_secs, rfc_z);

        let unix_ms = parse_reset_timestamp_ms(&rfc_ms.to_string()).expect("unix ms");
        assert_eq!(unix_ms, rfc_ms);

        assert_eq!(parse_reset_timestamp_ms(""), None);
        assert_eq!(parse_reset_timestamp_ms("   "), None);
        assert_eq!(parse_reset_timestamp_ms("not-a-timestamp"), None);
        assert_eq!(parse_reset_timestamp_ms("1970-01-01T00:00:00Z"), None);
        assert_eq!(parse_reset_timestamp_ms("1970-01-01T00:00:01Z"), None);
        assert_eq!(parse_reset_timestamp_ms("0"), None);
        assert_eq!(parse_reset_timestamp_ms("123"), None);
    }

    #[test]
    fn format_reset_compact_by_mode_respects_all_modes() {
        use super::{AccountResetInfo, format_reset_compact_by_mode};
        use crate::ui::theme::QuotaResetFormat;

        let future_ms = chrono::Utc::now().timestamp_millis() + 3 * 3600 * 1000 + 15 * 60 * 1000;
        let info = AccountResetInfo {
            ts_ms: future_ms,
            raw: future_ms.to_string(),
        };

        let cd = format_reset_compact_by_mode(&info, QuotaResetFormat::Countdown);
        let ck = format_reset_compact_by_mode(&info, QuotaResetFormat::Clock);
        let both = format_reset_compact_by_mode(&info, QuotaResetFormat::Both);

        assert!(cd.contains('h') || cd.contains('d') || cd.contains('m'));
        assert!(ck.contains(':'), "clock format should contain HH:MM: {ck}");
        assert_eq!(both, format!("{cd} · {ck}"));
    }

    #[test]
    fn extract_w_5h_reset_info_respects_gemini_isolation_and_fallbacks() {
        use super::{extract_w_5h_reset_info, parse_reset_timestamp_ms};

        let mut acc = make_acc_with_models(vec![ModelQuota {
            name: "gemini-4-carbon".into(),
            percentage: 40,
            reset_time: "2026-12-31T12:00:00Z".into(),
            display_name: None,
        }]);
        acc.quota.as_mut().unwrap().quota_groups = vec![
            QuotaGroup {
                display_name: "Gemini".into(),
                description: None,
                buckets: vec![
                    QuotaBucket {
                        bucket_id: "gemini-5h".into(),
                        window: "5h".into(),
                        remaining_fraction: 0.5,
                        reset_time: "2026-12-31T11:00:00Z".into(),
                        display_name: None,
                    },
                    QuotaBucket {
                        bucket_id: "gemini-weekly".into(),
                        window: "weekly".into(),
                        remaining_fraction: 0.7,
                        reset_time: "2027-01-05T08:00:00Z".into(),
                        display_name: None,
                    },
                ],
            },
            QuotaGroup {
                display_name: "Claude".into(),
                description: None,
                buckets: vec![
                    QuotaBucket {
                        bucket_id: "3p-5h".into(),
                        window: "5h".into(),
                        remaining_fraction: 0.9,
                        reset_time: "2026-12-31T09:00:00Z".into(),
                        display_name: None,
                    },
                    QuotaBucket {
                        bucket_id: "3p-weekly".into(),
                        window: "weekly".into(),
                        remaining_fraction: 0.9,
                        reset_time: "2027-01-01T00:00:00Z".into(),
                        display_name: None,
                    },
                ],
            },
        ];

        let (w, h) = extract_w_5h_reset_info(&acc);
        assert_eq!(w.unwrap().ts_ms, parse_reset_timestamp_ms("2027-01-05T08:00:00Z").unwrap());
        assert_eq!(h.unwrap().ts_ms, parse_reset_timestamp_ms("2026-12-31T11:00:00Z").unwrap());

        // 仅 Gemini 模型 + Claude 分组：5H 取 Gemini 模型，周额保持 None 不拿 Claude 冒充
        let mut g_model_only = make_acc_with_models(vec![ModelQuota {
            name: "gemini-4-neon".into(),
            percentage: 80,
            reset_time: "2026-12-31T13:30:00Z".into(),
            display_name: None,
        }]);
        g_model_only.quota.as_mut().unwrap().quota_groups = vec![QuotaGroup {
            display_name: "Claude".into(),
            description: None,
            buckets: vec![QuotaBucket {
                bucket_id: "3p-weekly".into(),
                window: "weekly".into(),
                remaining_fraction: 1.0,
                reset_time: "2027-01-02T00:00:00Z".into(),
                display_name: None,
            }],
        }];
        let (w2, h2) = extract_w_5h_reset_info(&g_model_only);
        assert!(w2.is_none());
        assert_eq!(h2.unwrap().ts_ms, parse_reset_timestamp_ms("2026-12-31T13:30:00Z").unwrap());

        // 纯 3P 账号（无 Gemini 分组也无 Gemini 模型）：回退首个非空分组
        let mut claude_only = make_acc_with_models(Vec::new());
        claude_only.quota.as_mut().unwrap().quota_groups = vec![QuotaGroup {
            display_name: "Claude".into(),
            description: None,
            buckets: vec![
                QuotaBucket {
                    bucket_id: "3p-5h".into(),
                    window: "5h".into(),
                    remaining_fraction: 0.4,
                    reset_time: "2026-12-31T15:00:00Z".into(),
                    display_name: None,
                },
                QuotaBucket {
                    bucket_id: "3p-weekly".into(),
                    window: "weekly".into(),
                    remaining_fraction: 0.6,
                    reset_time: "2027-01-04T00:00:00Z".into(),
                    display_name: None,
                },
            ],
        }];
        let (w3, h3) = extract_w_5h_reset_info(&claude_only);
        assert_eq!(w3.unwrap().ts_ms, parse_reset_timestamp_ms("2027-01-04T00:00:00Z").unwrap());
        assert_eq!(h3.unwrap().ts_ms, parse_reset_timestamp_ms("2026-12-31T15:00:00Z").unwrap());
    }

    #[test]
    fn extract_key_quotas_distinguishes_full_pro_vs_student_pro_models() {
        // 1) 满血 Pro（含 G4 Carbon + Opus 5.5 + Sonnet 5.5 + G3.8 Flash，合并 high/low 变体取最低值）
        let full_pro = make_acc_with_models(vec![
            mq("gemini-4-carbon", Some("Gemini 4 Carbon"), 85),
            mq("claude-opus-5-5-high", Some("Claude Opus 5.5 (High)"), 90),
            mq("claude-opus-5-5-low", Some("Claude Opus 5.5 (Low)"), 72),
            mq("claude-sonnet-5-5-high", Some("Claude Sonnet 5.5 (High)"), 100),
            mq("gemini-3.8-flash-tiered", None, 100),
            mq("gemini-3.5-flash-lite", Some("Gemini 3.5 Flash Lite"), 100),
        ]);
        let full_bars = extract_key_quotas(&full_pro);
        let full_labels: Vec<(&str, i32)> = full_bars.iter().map(|(l, p, _)| (l.as_str(), *p)).collect();
        assert_eq!(
            full_labels,
            vec![
                ("G4 Carbon", 85),
                ("Opus 5.5", 72),
                ("Sonnet 5.5", 100),
                ("G3.8 Flash", 100),
            ]
        );

        // 2) 无 Gemini 4、有 Opus 5.5 的 Pro
        let mid_pro = make_acc_with_models(vec![
            mq("claude-opus-5-5-high", Some("Claude Opus 5.5 (High)"), 100),
            mq("claude-opus-5-5-medium", Some("Claude Opus 5.5 (Medium)"), 100),
            mq("claude-sonnet-5-5-high", Some("Claude Sonnet 5.5 (High)"), 100),
            mq("gemini-3.8-flash-tiered", None, 95),
            mq("gemini-3.5-flash-lite", Some("Gemini 3.5 Flash Lite"), 95),
        ]);
        let mid_labels: Vec<String> = extract_key_quotas(&mid_pro)
            .into_iter()
            .map(|(l, _, _)| l)
            .collect();
        assert_eq!(mid_labels, vec!["Opus 5.5", "Sonnet 5.5", "G3.8 Flash", "G3.5 Lite"]);

        // 3) 学生/Jio Pro（无高级模型，仅 Flash / Lite / Image）
        let student_pro = make_acc_with_models(vec![
            mq("gemini-3.8-flash-tiered", None, 100),
            mq("gemini-3.5-flash-lite", Some("Gemini 3.5 Flash Lite"), 100),
            mq("gemini-3.1-flash-image", Some("Gemini 3.1 Flash Image"), 100),
        ]);
        let student_labels: Vec<String> = extract_key_quotas(&student_pro)
            .into_iter()
            .map(|(l, _, _)| l)
            .collect();
        assert_eq!(student_labels, vec!["G3.8 Flash", "G3.5 Lite", "G3.1 Image"]);
    }

    #[test]
    fn extract_cpa_quota_groups_shows_5h_and_weekly_and_flags_missing_claude() {
        let mut paid_pro = make_acc_with_models(vec![
            mq("gemini-4-carbon", Some("Gemini 4 Carbon"), 100),
            mq("gemini-3.8-flash-tiered", None, 100),
            mq("claude-opus-5-5-high", Some("Claude Opus 5.5 (High)"), 100),
            mq("claude-sonnet-5-5-high", Some("Claude Sonnet 5.5 (High)"), 100),
        ]);
        paid_pro.quota.as_mut().unwrap().quota_groups = vec![
            QuotaGroup {
                display_name: "Gemini Models".into(),
                description: Some(
                    "Models within this group: Gemini 4 Neon, Gemini 4 Carbon, Gemini 4 Hydrogen, Orchestrator (Neon)"
                        .into(),
                ),
                buckets: vec![
                    QuotaBucket {
                        bucket_id: "gemini-5h".into(),
                        window: "5h".into(),
                        remaining_fraction: 0.81,
                        reset_time: String::new(),
                        display_name: None,
                    },
                    QuotaBucket {
                        bucket_id: "gemini-weekly".into(),
                        window: "weekly".into(),
                        remaining_fraction: 0.47,
                        reset_time: String::new(),
                        display_name: None,
                    },
                ],
            },
            QuotaGroup {
                display_name: "Claude and GPT models".into(),
                description: Some(
                    "Models within this group: Claude Opus 5.5, Claude Sonnet 5.5".into(),
                ),
                buckets: vec![
                    QuotaBucket {
                        bucket_id: "3p-5h".into(),
                        window: "5h".into(),
                        remaining_fraction: 1.0,
                        reset_time: String::new(),
                        display_name: None,
                    },
                    QuotaBucket {
                        bucket_id: "3p-weekly".into(),
                        window: "weekly".into(),
                        remaining_fraction: 0.92,
                        reset_time: String::new(),
                        display_name: None,
                    },
                ],
            },
        ];

        let groups = extract_cpa_quota_groups(&paid_pro);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].title, "GEMINI 模型");
        assert_eq!(
            groups[0].model_tags,
            vec!["G4 Carbon", "G4 Neon", "G4 Hydrogen"]
        );
        assert_eq!(groups[0].five_h.as_ref().unwrap().pct, 81);
        assert_eq!(groups[0].weekly.as_ref().unwrap().pct, 47);
        assert_eq!(groups[1].title, "CLAUDE 和 GPT 模型");
        assert_eq!(groups[1].model_tags, vec!["Opus 5.5", "Sonnet 5.5"]);
        assert_eq!(groups[1].five_h.as_ref().unwrap().pct, 100);
        assert_eq!(groups[1].weekly.as_ref().unwrap().pct, 92);
        assert!(groups[1].unavailable_hint.is_none());

        // 学生/Jio Pro（无 Claude 模型，不贴误导性 3.8 标签）应显式标出「未开放」
        let student_pro = make_acc_with_models(vec![
            mq("gemini-3.8-flash-tiered", None, 100),
            mq("gemini-3.5-flash-lite", Some("Gemini 3.5 Flash Lite"), 100),
        ]);
        let st_groups = extract_cpa_quota_groups(&student_pro);
        assert_eq!(st_groups.len(), 2);
        assert_eq!(st_groups[0].title, "GEMINI 模型");
        assert!(st_groups[0].model_tags.is_empty());
        assert_eq!(st_groups[0].five_h.as_ref().unwrap().pct, 100);
        assert_eq!(st_groups[1].title, "CLAUDE 和 GPT 模型");
        assert_eq!(st_groups[1].unavailable_hint.as_deref(), Some("未开放"));
        assert!(st_groups[1].five_h.is_none());
    }

    #[test]
    fn extract_w_5h_summary_never_substitutes_claude_when_gemini_group_missing() {
        let mut acc = make_acc_with_models(vec![
            mq("gemini-3-flash", None, 35),
            mq("claude-opus-5-5-high", Some("Claude Opus 5.5"), 100),
        ]);
        // 模拟 HTTP 仅返回 Claude 组（100% / 100%）且暂缺 Gemini 组
        acc.quota.as_mut().unwrap().quota_groups = vec![QuotaGroup {
            display_name: "Claude and GPT models".into(),
            description: Some("Models within this group: Claude Opus 5.5".into()),
            buckets: vec![
                QuotaBucket {
                    bucket_id: "3p-5h".into(),
                    window: "5h".into(),
                    remaining_fraction: 1.0,
                    reset_time: String::new(),
                    display_name: None,
                },
                QuotaBucket {
                    bucket_id: "3p-weekly".into(),
                    window: "weekly".into(),
                    remaining_fraction: 1.0,
                    reset_time: String::new(),
                    display_name: None,
                },
            ],
        }];

        let (weekly, five_h) = super::extract_w_5h_summary(&acc);
        assert_eq!(weekly, None, "绝不能把 Claude 的周限额 100% 冒充成 Gemini 周限额");
        assert_eq!(five_h, Some(35), "应从 Gemini 模型回落真实 5H 余量而非 Claude 100%");
    }

    #[test]
    fn account_model_caps_distinguishes_flagship_g4_vs_hydrogen_only_and_free() {
        let mut full_pro = make_acc_with_models(vec![]);
        full_pro.quota.as_mut().unwrap().quota_groups = vec![
            QuotaGroup {
                display_name: "Gemini models".into(),
                description: Some(
                    "Models within this group: Gemini 4 Carbon, Gemini 4 Neon, Gemini 4 Hydrogen"
                        .into(),
                ),
                buckets: vec![],
            },
            QuotaGroup {
                display_name: "Claude and GPT models".into(),
                description: Some("Models within this group: Claude Opus 5.5, Claude Sonnet 5.5".into()),
                buckets: vec![],
            },
        ];
        let full_caps = super::account_model_caps(&full_pro);
        assert!(full_caps.g4_carbon);
        assert!(full_caps.g4_neon);
        assert!(full_caps.g4_hydrogen);
        assert!(full_caps.claude);
        assert!(full_caps.has_g4_flagship());
        assert!(full_caps.has_advanced());
        assert!(full_caps.is_full_flagship());

        // 仅 G4 Hydrogen 的残血 Pro / Free 不算高级模型
        let mut degraded_pro = make_acc_with_models(vec![]);
        degraded_pro.quota.as_mut().unwrap().quota_groups = vec![QuotaGroup {
            display_name: "Gemini models".into(),
            description: Some("Models within this group: Gemini 4 Hydrogen".into()),
            buckets: vec![],
        }];
        let deg_caps = super::account_model_caps(&degraded_pro);
        assert!(deg_caps.g4_hydrogen);
        assert!(!deg_caps.has_g4_flagship());
        assert!(!deg_caps.claude);
        assert!(!deg_caps.has_advanced());
    }

    #[test]
    fn smart_arrange_relay_order_eliminates_adjacent_and_wrap_same_ip_collisions() {
        use crate::core::models::{BridgeMode, ProxyNode};

        let make_proxy = |id: &str, ip: &str| ProxyNode {
            id: id.into(),
            name: id.into(),
            local_port: 10900,
            upstream_url: "socks5://127.0.0.1:1080".into(),
            local_hop: None,
            prefer_ipv6_local_dns: false,
            nature: "US".into(),
            enabled: true,
            bridge_mode: BridgeMode::Managed,
            external_port: None,
            country_code: Some("US".into()),
            isp: None,
            external_relay: None,
            source: "manual".into(),
            last_egress_ip: Some(ip.into()),
            last_latency_ms: Some(100),
            hk_redirected: Some(false),
            last_checked_at: None,
            last_error: None,
            notes: String::new(),
        };

        let proxies = vec![
            make_proxy("p1", "1.1.1.1"),
            make_proxy("p2", "1.1.1.1"), // 不同节点名但同公网 IP！
            make_proxy("p3", "2.2.2.2"),
            make_proxy("p4", "3.3.3.3"),
            make_proxy("p5", "4.4.4.4"),
        ];

        let mk_acc = |id: &str, email: &str, pid: &str| {
            let mut a = make_acc_with_models(vec![
                mq("gemini-4-carbon", Some("Gemini 4 Carbon"), 100),
                mq("claude-opus-5-5", Some("Claude Opus 5.5"), 100),
            ]);
            a.id = id.into();
            a.email = email.into();
            a.bound_proxy_id = Some(pid.into());
            a
        };

        // IP 1.1.1.1 上有 3 个号（跨 p1/p2），其余 3 个不同 IP 各 1 个号 -> 共 6 个号，恰好 max = N/2
        let accounts = vec![
            mk_acc("a1", "a1@gmail.com", "p1"),
            mk_acc("a2", "a2@gmail.com", "p1"),
            mk_acc("a3", "a3@gmail.com", "p2"),
            mk_acc("a4", "a4@gmail.com", "p3"),
            mk_acc("a5", "a5@gmail.com", "p4"),
            mk_acc("a6", "a6@gmail.com", "p5"),
        ];
        let refs: Vec<&AccountRecord> = accounts.iter().collect();
        let arranged = super::smart_arrange_relay_order(&refs, &proxies);
        assert_eq!(arranged.len(), 6);
        let report = super::analyze_relay_ip_collisions(&arranged, &accounts, &proxies);
        assert_eq!(
            report.total_collisions(),
            0,
            "智能编排应在 max_same_ip <= N/2 时实现零相邻及零首尾回环同 IP 冲突: {arranged:?}"
        );

        // 再验证均匀多桶（3 个 IP 各 2 个号 -> 完美 A B C A B C 间距 3）
        let balanced = vec![
            mk_acc("b1", "b1@gmail.com", "p1"),
            mk_acc("b2", "b2@gmail.com", "p1"),
            mk_acc("b3", "b3@gmail.com", "p3"),
            mk_acc("b4", "b4@gmail.com", "p3"),
            mk_acc("b5", "b5@gmail.com", "p4"),
            mk_acc("b6", "b6@gmail.com", "p4"),
        ];
        let b_refs: Vec<&AccountRecord> = balanced.iter().collect();
        let b_arranged = super::smart_arrange_relay_order(&b_refs, &proxies);
        let b_report = super::analyze_relay_ip_collisions(&b_arranged, &balanced, &proxies);
        assert_eq!(b_report.total_collisions(), 0);
    }

    #[test]
    fn format_reset_by_mode_supports_countdown_clock_and_both() {
        use crate::ui::theme::QuotaResetFormat;
        let future = (chrono::Utc::now() + chrono::Duration::hours(3)).to_rfc3339();
        let cd = super::format_reset_by_mode(&future, QuotaResetFormat::Countdown);
        let ck = super::format_reset_by_mode(&future, QuotaResetFormat::Clock);
        let both = super::format_reset_by_mode(&future, QuotaResetFormat::Both);
        assert!(cd.contains("后刷新"), "unexpected countdown: {cd}");
        assert!(ck.contains(':') && ck.contains("重置"), "unexpected clock: {ck}");
        assert!(both.contains('·') && both.contains(':'), "unexpected both: {both}");
        assert_eq!(super::format_reset_by_mode("", QuotaResetFormat::Clock), "");
    }
}
