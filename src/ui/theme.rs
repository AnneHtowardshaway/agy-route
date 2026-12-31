use std::rc::Rc;

use gpui_kit::component::{Theme, ThemeConfig, ThemeMode};
use gpui_kit::{App, WindowAppearance};
use serde_json::Value;

use crate::core::models::AppSettings;

/// 主题明暗偏好（兼容旧值 `"light"` / `"dark"`，新增 `"system"` 跟随系统外观）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemeModePref {
    #[default]
    Light,
    Dark,
    System,
}

impl ThemeModePref {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn from_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dark" => Self::Dark,
            "system" | "auto" => Self::System,
            _ => Self::Light,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "跟随系统",
            Self::Light => "浅色",
            Self::Dark => "深色",
        }
    }

    pub fn resolve_is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::Light => false,
            Self::Dark => true,
            Self::System => system_dark,
        }
    }
}

/// 4 套克制桌面主题预设。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemePreset {
    #[default]
    Zinc,
    Graphite,
    Indigo,
    Paper,
}

impl ThemePreset {
    pub const ALL: [Self; 4] = [Self::Zinc, Self::Graphite, Self::Indigo, Self::Paper];

    pub fn from_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "graphite" | "slate" => Self::Graphite,
            "indigo" | "sky" => Self::Indigo,
            "paper" | "warm" => Self::Paper,
            _ => Self::Zinc,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Zinc => "zinc",
            Self::Graphite => "graphite",
            Self::Indigo => "indigo",
            Self::Paper => "paper",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Zinc => "Zinc 玻璃",
            Self::Graphite => "石墨暗夜",
            Self::Indigo => "靛蓝晴空",
            Self::Paper => "护眼暖纸",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Zinc => "极简灰白与深炭磨砂",
            Self::Graphite => "冷灰高对比遥测质感",
            Self::Indigo => "雾蓝玻璃与清晰分层",
            Self::Paper => "低眩光暖米与暖炭棕",
        }
    }

    /// 预览卡三色色标（背景、卡片面、边框/强调）。
    pub fn swatch_rgb(self, is_dark: bool) -> (u32, u32, u32) {
        match (self, is_dark) {
            (Self::Zinc, false) => (0xf0f2f7, 0xffffff, 0x18181b),
            (Self::Zinc, true) => (0x0c0e14, 0x191d28, 0xf4f4f5),
            (Self::Graphite, false) => (0xeef1f5, 0xfcfdfe, 0x334155),
            (Self::Graphite, true) => (0x080a0f, 0x11161f, 0x94a3b8),
            (Self::Indigo, false) => (0xedf2ff, 0xffffff, 0x4f46e5),
            (Self::Indigo, true) => (0x0b1020, 0x151c33, 0x818cf8),
            (Self::Paper, false) => (0xf4f1ea, 0xfcfaf6, 0x44403c),
            (Self::Paper, true) => (0x141210, 0x201c18, 0xd6cfc5),
        }
    }
}

/// 强调色预设（不影响 ok / warn / err 语义状态灯）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemeAccent {
    #[default]
    Neutral,
    Indigo,
    Emerald,
    Amber,
    Orange,
    Sky,
}

impl ThemeAccent {
    pub const ALL: [Self; 6] = [
        Self::Neutral,
        Self::Indigo,
        Self::Emerald,
        Self::Amber,
        Self::Orange,
        Self::Sky,
    ];

    pub fn from_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "indigo" => Self::Indigo,
            "emerald" | "green" => Self::Emerald,
            "amber" | "gold" => Self::Amber,
            "orange" => Self::Orange,
            "sky" | "blue" => Self::Sky,
            _ => Self::Neutral,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Indigo => "indigo",
            Self::Emerald => "emerald",
            Self::Amber => "amber",
            Self::Orange => "orange",
            Self::Sky => "sky",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Neutral => "中性",
            Self::Indigo => "靛蓝",
            Self::Emerald => "翡翠",
            Self::Amber => "琥珀",
            Self::Orange => "橙红",
            Self::Sky => "晴空",
        }
    }

    pub fn swatch_rgb(self, is_dark: bool) -> u32 {
        match (self, is_dark) {
            (Self::Neutral, false) => 0x18181b,
            (Self::Neutral, true) => 0xf4f4f5,
            (Self::Indigo, false) => 0x4f46e5,
            (Self::Indigo, true) => 0x818cf8,
            (Self::Emerald, false) => 0x059669,
            (Self::Emerald, true) => 0x34d399,
            (Self::Amber, false) => 0xd97706,
            (Self::Amber, true) => 0xfbbf24,
            (Self::Orange, false) => 0xea580c,
            (Self::Orange, true) => 0xfb923c,
            (Self::Sky, false) => 0x0284c7,
            (Self::Sky, true) => 0x38bdf8,
        }
    }
}

/// 界面留白与信息密度预设。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum UiDensity {
    #[default]
    Comfortable,
    Compact,
}

impl UiDensity {
    pub const ALL: [Self; 2] = [Self::Comfortable, Self::Compact];

    pub fn from_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "compact" => Self::Compact,
            _ => Self::Comfortable,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Comfortable => "舒适",
            Self::Compact => "紧凑",
        }
    }
}

/// CodexBar 风格配额进度条外观。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum QuotaBarStyle {
    #[default]
    Continuous,
    Segmented,
    Dots,
}

impl QuotaBarStyle {
    pub const ALL: [Self; 3] = [Self::Continuous, Self::Segmented, Self::Dots];

    pub fn from_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "segmented" | "segments" => Self::Segmented,
            "dots" | "dot" => Self::Dots,
            _ => Self::Continuous,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Continuous => "continuous",
            Self::Segmented => "segmented",
            Self::Dots => "dots",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Continuous => "连续条",
            Self::Segmented => "分段格",
            Self::Dots => "圆点列",
        }
    }
}

/// CodexBar 风格配额条着色模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum QuotaColorMode {
    #[default]
    Status,
    Accent,
    Mono,
}

impl QuotaColorMode {
    pub const ALL: [Self; 3] = [Self::Status, Self::Accent, Self::Mono];

    pub fn from_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "accent" | "brand" => Self::Accent,
            "mono" | "monochrome" => Self::Mono,
            _ => Self::Status,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Accent => "accent",
            Self::Mono => "mono",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Status => "状态色",
            Self::Accent => "强调色",
            Self::Mono => "极简单色",
        }
    }
}

/// 配额重置时间展示格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum QuotaResetFormat {
    #[default]
    Countdown,
    Clock,
    Both,
}

impl QuotaResetFormat {
    pub const ALL: [Self; 3] = [Self::Countdown, Self::Clock, Self::Both];

    pub fn from_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "clock" | "time" => Self::Clock,
            "both" => Self::Both,
            _ => Self::Countdown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Countdown => "countdown",
            Self::Clock => "clock",
            Self::Both => "both",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Countdown => "倒计时",
            Self::Clock => "本地时刻",
            Self::Both => "双显",
        }
    }
}

/// 菜单栏 / 托盘配额标题模式（参考 CodexBar，macOS 原生状态栏标题生效）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TrayTitleMode {
    Off,
    #[default]
    Compact,
    Dual,
}

impl TrayTitleMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Compact, Self::Dual];

    pub fn from_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "icon" | "hidden" => Self::Off,
            "dual" | "both" => Self::Dual,
            _ => Self::Compact,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Compact => "compact",
            Self::Dual => "dual",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "仅图标",
            Self::Compact => "精简百分比",
            Self::Dual => "5H + 周额",
        }
    }
}

/// 将 `gpui-pre` 的 `WindowAppearance` 归一化为布尔暗色标志。
pub fn appearance_is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

fn hex_str(rgb: u32) -> String {
    format!("#{rgb:06x}")
}

fn patch_colors(base_json: &str, preset: ThemePreset, is_dark: bool, accent: ThemeAccent) -> ThemeConfig {
    let mut val: Value = serde_json::from_str(base_json).expect("theme json");
    if let Some(colors) = val.get_mut("colors").and_then(|v| v.as_object_mut()) {
        let (bg, card, border, subtle, fg, muted) = match (preset, is_dark) {
            (ThemePreset::Zinc, false) => (0xf3f5f9, 0xffffff, 0xe4e4e7, 0xf1f5f9, 0x18181b, 0x71717a),
            (ThemePreset::Zinc, true) => (0x0f1117, 0x171a24, 0x27272a, 0x222736, 0xf4f4f5, 0xa1a1aa),
            (ThemePreset::Graphite, false) => (0xeef1f5, 0xfcfdfe, 0xd4dce6, 0xe6ebf2, 0x0f172a, 0x475569),
            (ThemePreset::Graphite, true) => (0x080a0f, 0x11161f, 0x222b3a, 0x1a2230, 0xe2e8f0, 0x94a3b8),
            (ThemePreset::Indigo, false) => (0xf1f4fc, 0xffffff, 0xdbe2f4, 0xe7ecf9, 0x171b2e, 0x5c6684),
            (ThemePreset::Indigo, true) => (0x0b1020, 0x151c33, 0x283354, 0x1d2642, 0xeef2ff, 0x9aa6c7),
            (ThemePreset::Paper, false) => (0xf4f1ea, 0xfcfaf6, 0xe1dacf, 0xeae5db, 0x292524, 0x78716c),
            (ThemePreset::Paper, true) => (0x141210, 0x201c18, 0x38312b, 0x2b2621, 0xf5f0e8, 0xa8a29e),
        };
        colors.insert("background".into(), Value::String(hex_str(bg)));
        colors.insert("group_box.background".into(), Value::String(hex_str(card)));
        colors.insert("popover.background".into(), Value::String(hex_str(card)));
        colors.insert("list.background".into(), Value::String(hex_str(card)));
        colors.insert("list.even.background".into(), Value::String(hex_str(card)));
        colors.insert("table.background".into(), Value::String(hex_str(card)));
        colors.insert("table.even.background".into(), Value::String(hex_str(card)));
        colors.insert("border".into(), Value::String(hex_str(border)));
        colors.insert("input.border".into(), Value::String(hex_str(border)));
        colors.insert("window.border".into(), Value::String(hex_str(border)));
        colors.insert("muted.background".into(), Value::String(hex_str(subtle)));
        colors.insert("accent.background".into(), Value::String(hex_str(subtle)));
        colors.insert("foreground".into(), Value::String(hex_str(fg)));
        colors.insert("caret".into(), Value::String(hex_str(fg)));
        colors.insert("muted.foreground".into(), Value::String(hex_str(muted)));
        colors.insert("title_bar.background".into(), Value::String(hex_str(card)));
        colors.insert("title_bar.border".into(), Value::String(hex_str(border)));
        colors.insert("status_bar.background".into(), Value::String(hex_str(bg)));
        colors.insert("status_bar.border".into(), Value::String(hex_str(border)));

        if accent != ThemeAccent::Neutral {
            let accent_hex = hex_str(accent.swatch_rgb(is_dark));
            colors.insert("ring".into(), Value::String(accent_hex.clone()));
            colors.insert("progress_bar.background".into(), Value::String(accent_hex));
        }
    }
    let mut config: ThemeConfig = serde_json::from_value(val).expect("patched theme json");
    #[cfg(not(windows))]
    {
        config.font_family = Some(".SystemUIFont".into());
    }
    config
}

/// 向后兼容入口：装载亮/暗双 JSON 主题并切换为指定明暗模式。
pub fn install(is_dark: bool, cx: &mut App) {
    install_styled(is_dark, ThemePreset::Zinc, ThemeAccent::Neutral, cx);
}

/// 按 `AppSettings` 的外观字段与系统暗色状态安装主题。
pub fn install_with_settings(settings: &AppSettings, system_dark: bool, cx: &mut App) {
    let pref = ThemeModePref::from_str(&settings.theme);
    let preset = ThemePreset::from_str(&settings.theme_preset);
    let accent = ThemeAccent::from_str(&settings.theme_accent);
    install_styled(pref.resolve_is_dark(system_dark), preset, accent, cx);
}

/// 装载亮/暗双主题（同步注入预设色板与强调色），在 macOS/Linux 上自动切换为系统原生 `.SystemUIFont`。
pub fn install_styled(
    is_dark: bool,
    preset: ThemePreset,
    accent: ThemeAccent,
    cx: &mut App,
) {
    let light_cfg = patch_colors(
        include_str!("../../assets/theme-light.json"),
        preset,
        false,
        accent,
    );
    let dark_cfg = patch_colors(
        include_str!("../../assets/theme-dark.json"),
        preset,
        true,
        accent,
    );
    // 先确保 Theme 全局存在
    if !cx.has_global::<Theme>() {
        Theme::change(ThemeMode::Light, None, cx);
    }
    {
        let theme = cx.global_mut::<Theme>();
        theme.light_theme = Rc::new(light_cfg);
        theme.dark_theme = Rc::new(dark_cfg);
    }
    let mode = if is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, None, cx);
    #[cfg(not(windows))]
    {
        cx.global_mut::<Theme>().font_family = ".SystemUIFont".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_json_presets_and_accents_parse_without_panic() {
        assert!(ThemeModePref::System.resolve_is_dark(true));
        assert!(!ThemeModePref::System.resolve_is_dark(false));
        assert!(!ThemeModePref::Light.resolve_is_dark(true));
        assert!(ThemeModePref::Dark.resolve_is_dark(false));

        for preset in ThemePreset::ALL {
            for accent in ThemeAccent::ALL {
                let _ = patch_colors(
                    include_str!("../../assets/theme-light.json"),
                    preset,
                    false,
                    accent,
                );
                let _ = patch_colors(
                    include_str!("../../assets/theme-dark.json"),
                    preset,
                    true,
                    accent,
                );
            }
        }
    }
}
