use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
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
        .size(px(size_px))
        .rounded(px(size_px * 0.32))
        .text_size(px(size_px * 0.35))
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
                    .bg(palette.ultra_gradient())
                    .text_color(Hsla::from(rgb(0xffffff)))
                    .shadow(vec![BoxShadow {
                        color: palette.accent_purple.opacity(0.28),
                        offset: point(px(0.), px(2.)),
                        blur_radius: px(8.),
                        spread_radius: px(-1.),
                        inset: false,
                    }]);
                Hsla::from(rgb(0xffffff))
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
                Hsla::from(rgb(0xffffff))
            }
            _ => {
                box_el = box_el
                    .bg(palette.subtle_bg)
                    .border_1()
                    .border_color(palette.border)
                    .text_color(palette.text_secondary);
                palette.text_secondary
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
        }),
        weekly.map(|(pct, rt)| CpaQuotaBucketRow {
            pct,
            reset_text: format_reset_cn(&rt),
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
    let (pct_opt, pct_text, reset_text, color) = match row {
        Some(r) => {
            let c = palette.quota_color(r.pct);
            let status_txt = if r.pct <= 0 {
                "已耗尽 0%".to_string()
            } else {
                format!("可用 {}%", r.pct)
            };
            let rt = if r.reset_text.is_empty() {
                "-".to_string()
            } else {
                r.reset_text.clone()
            };
            (Some(r.pct), status_txt, rt, c)
        }
        None => (None, "-".to_string(), String::new(), palette.border),
    };

    v_flex()
        .w_full()
        .gap(px(4.))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_primary)
                        .child(label),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(11.))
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
                                    .text_size(px(10.))
                                    .text_color(palette.text_faint)
                                    .truncate()
                                    .child(reset_text),
                            )
                        }),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(4.5))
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
                }),
        )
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
        .px(px(12.))
        .py(px(10.))
        .gap(px(9.))
        .rounded_xl()
        .bg(palette.muted_surface_bg)
        .border_1()
        .border_color(palette.border);

    for (idx, g) in groups.iter().enumerate() {
        let mut section = v_flex()
            .w_full()
            .gap(px(6.))
            .when(idx > 0, |el| {
                el.pt(px(8.)).border_t_1().border_color(palette.divider)
            });

        // 组标题 + 模型能力短签 / 未开放态
        let mut title_row = h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text_secondary)
                    .child(g.title.clone()),
            );

        if let Some(ref hint) = g.unavailable_hint {
            title_row = title_row.child(
                div()
                    .px(px(6.5))
                    .py(px(1.))
                    .rounded_full()
                    .bg(palette.subtle_bg)
                    .border_1()
                    .border_color(palette.border)
                    .text_size(px(9.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.text_faint)
                    .child(hint.clone()),
            );
            section = section.child(title_row);
        } else {
            if !g.model_tags.is_empty() {
                let mut tags_row = h_flex().items_center().gap(px(4.)).flex_wrap();
                for tag in &g.model_tags {
                    let is_flagship = tag.starts_with("G4") || tag.starts_with("Opus");
                    tags_row = tags_row.child(
                        div()
                            .px(px(5.5))
                            .py(px(0.5))
                            .rounded_md()
                            .bg(if is_flagship {
                                palette.indigo_tint
                            } else {
                                palette.card_solid_bg
                            })
                            .border_1()
                            .border_color(if is_flagship {
                                palette.accent_indigo.opacity(0.28)
                            } else {
                                palette.border
                            })
                            .text_size(px(9.5))
                            .font_weight(if is_flagship {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_flagship {
                                palette.accent_indigo
                            } else {
                                palette.text_muted
                            })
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
}
