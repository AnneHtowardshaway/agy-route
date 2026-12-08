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

    // 0) Gemini 4 / Carbon / Argon / Neon 旗舰
    if lower.contains("argon") || disp_lower.contains("argon") {
        return (0, "g4-argon".into(), "G4 Argon".into());
    }
    if lower.contains("carbon") || disp_lower.contains("carbon") {
        return (1, "g4-carbon".into(), "G4 Carbon".into());
    }
    if lower.contains("neon") || disp_lower.contains("neon") {
        return (2, "g4-neon".into(), "G4 Neon".into());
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
        return (3, key, label);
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

/// Antigravity Tools 风格 2×2 等宽紧凑模型额度网格（奇数项补齐右占位，绝不拉成孤立长条）。
pub fn render_model_quota_grid(
    quota_bars: &[(String, i32, String)],
    palette: &Palette,
) -> AnyElement {
    let mut grid = v_flex().w_full().gap(px(5.));
    for pair in quota_bars.chunks(2) {
        let mut row = h_flex().w_full().gap(px(6.));
        for (label, pct, reset) in pair {
            let c = palette.quota_color(*pct);
            let show_reset = !reset.is_empty() && *pct < 100;
            row = row.child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .px(px(9.))
                    .py(px(6.))
                    .gap(px(4.))
                    .rounded_lg()
                    .bg(palette.muted_surface_bg)
                    .border_1()
                    .border_color(palette.border)
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_primary)
                                    .truncate()
                                    .child(label.clone()),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(px(5.))
                                    .when(show_reset, |el| {
                                        el.child(
                                            div()
                                                .text_size(px(9.5))
                                                .text_color(palette.text_faint)
                                                .child(reset.clone()),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(c)
                                            .child(format!("{pct}%")),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(3.5))
                            .rounded_full()
                            .bg(palette.subtle_bg)
                            .overflow_hidden()
                            .child(
                                div()
                                    .w(relative((*pct).clamp(0, 100) as f32 / 100.0))
                                    .h_full()
                                    .rounded_full()
                                    .bg(c),
                            ),
                    ),
            );
        }
        if pair.len() == 1 {
            row = row.child(div().flex_1().min_w_0());
        }
        grid = grid.child(row);
    }
    grid.into_any_element()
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
    use super::extract_key_quotas;
    use crate::core::models::{AccountRecord, DeviceProfile, ModelQuota, OAuthToken, QuotaSnapshot};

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
}
