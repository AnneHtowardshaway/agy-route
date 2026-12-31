//! 多预设亮/暗双色板与设计 token（支持 Zinc 玻璃 / 石墨暗夜 / 靛蓝晴空 / 护眼暖纸 + 强调色 + 密度）。
//!
//! - 保持默认 Zinc 预设的极简灰白/深炭磨砂玻璃层次；
//! - 语义状态色（翡翠绿 / 琥珀 / 红 / 灰）独立于强调色，确保告警语义始终清晰一致；
//! - 向后兼容 `Palette::for_mode(is_dark)`、`Palette::light()` 与 `Palette::dark()`。

use gpui_kit::*;

use crate::ui::theme::{
    QuotaBarStyle, QuotaColorMode, QuotaResetFormat, ThemeAccent, ThemePreset, UiDensity,
};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub preset: ThemePreset,
    pub accent: ThemeAccent,
    pub density: UiDensity,
    pub quota_bar_style: QuotaBarStyle,
    pub quota_color_mode: QuotaColorMode,
    pub quota_reset_format: QuotaResetFormat,
    /// 页面顶部渐变起色
    pub page_grad_start: Hsla,
    /// 页面底部渐变止色
    pub page_grad_end: Hsla,
    pub page_bg: Hsla,
    pub sidebar_bg: Hsla,
    /// 顶栏毛玻璃底
    pub topbar_bg: Hsla,
    pub topbar_border: Hsla,
    /// 顶栏统一导航轨道底槽
    pub nav_track_bg: Hsla,
    /// 卡片默认毛玻璃底
    pub card_bg: Hsla,
    /// 纯色卡片底
    pub card_solid_bg: Hsla,
    /// 卡片悬停底
    pub card_hover_bg: Hsla,
    /// 卡片选中/激活底
    pub card_active_bg: Hsla,
    /// 浮层/抽屉/弹窗毛玻璃底
    pub panel_bg: Hsla,
    /// 次级浅底（胶囊/代码块/进度条轨道）
    pub subtle_bg: Hsla,
    /// 更浅块底
    pub muted_surface_bg: Hsla,
    /// 常规细边框
    pub border: Hsla,
    /// 弱分隔线
    pub divider: Hsla,
    /// 选中态锐利边框
    pub border_strong: Hsla,
    /// 主文字
    pub text_primary: Hsla,
    /// 次文字
    pub text_secondary: Hsla,
    /// 灰文字
    pub text_muted: Hsla,
    /// 弱文字
    pub text_faint: Hsla,
    /// 主按钮底（默认炭黑/反白，选中强调色时切换对应主题色）
    pub primary_bg: Hsla,
    pub primary_grad_end: Hsla,
    /// 主按钮文字
    pub primary_fg: Hsla,
    /// 主题强调色主值/轻底/描边（Neutral 时收敛为中性炭灰/白）
    pub accent_primary: Hsla,
    pub accent_tint: Hsla,
    pub accent_border: Hsla,
    /// 新增圆钮橙色
    pub accent_orange: Hsla,
    /// 收藏/星标琥珀
    pub accent_amber: Hsla,
    /// 兼容旧字段：收敛为中性色或随强调色微调
    pub accent_indigo: Hsla,
    pub accent_blue: Hsla,
    pub accent_cyan: Hsla,
    pub accent_purple: Hsla,
    /// 语义状态色（绿 / 琥珀 / 红 / 未知灰）
    pub status_ok: Hsla,
    pub status_warn: Hsla,
    pub status_err: Hsla,
    pub status_idle: Hsla,
    /// 轻底色
    pub ok_tint: Hsla,
    pub warn_tint: Hsla,
    pub err_tint: Hsla,
    pub blue_tint: Hsla,
    pub indigo_tint: Hsla,
    pub cyan_tint: Hsla,
    pub purple_tint: Hsla,
}

impl Palette {
    pub fn for_mode(is_dark: bool) -> Self {
        Self::for_theme(
            is_dark,
            ThemePreset::Zinc,
            ThemeAccent::Neutral,
            UiDensity::Comfortable,
        )
    }

    pub fn light() -> Self {
        Self::for_mode(false)
    }

    pub fn dark() -> Self {
        Self::for_mode(true)
    }

    /// 按 `(is_dark, preset, accent, density)` 生成完整设计 Token 色板。
    pub fn for_theme(
        is_dark: bool,
        preset: ThemePreset,
        accent: ThemeAccent,
        density: UiDensity,
    ) -> Self {
        let mut p = match (preset, is_dark) {
            (ThemePreset::Zinc, false) => Self::base_light(),
            (ThemePreset::Zinc, true) => Self::base_dark(),
            (ThemePreset::Graphite, false) => Self {
                page_grad_start: Hsla::from(rgb(0xeef2f6)),
                page_grad_end: Hsla::from(rgb(0xe3e9f1)),
                page_bg: Hsla::from(rgb(0xe9edf3)),
                sidebar_bg: Hsla::from(rgb(0xfcfdfe)).opacity(0.90),
                topbar_bg: Hsla::from(rgb(0xfcfdfe)).opacity(0.94),
                topbar_border: Hsla::from(rgb(0xcbd5e1)).opacity(0.90),
                nav_track_bg: Hsla::from(rgb(0xe6ebf2)),
                card_bg: Hsla::from(rgb(0xfcfdfe)).opacity(0.96),
                card_solid_bg: Hsla::from(rgb(0xfcfdfe)),
                card_hover_bg: Hsla::from(rgb(0xffffff)),
                card_active_bg: Hsla::from(rgb(0xf8fafc)),
                panel_bg: Hsla::from(rgb(0xfcfdfe)).opacity(0.98),
                subtle_bg: Hsla::from(rgb(0xe8edf4)),
                muted_surface_bg: Hsla::from(rgb(0xf2f5f9)),
                border: Hsla::from(rgb(0xd4dce6)).opacity(0.95),
                divider: Hsla::from(rgb(0xe2e8f0)),
                border_strong: Hsla::from(rgb(0x0f172a)).opacity(0.24),
                text_primary: Hsla::from(rgb(0x0f172a)),
                text_secondary: Hsla::from(rgb(0x334155)),
                text_muted: Hsla::from(rgb(0x64748b)),
                text_faint: Hsla::from(rgb(0x94a3b8)),
                primary_bg: Hsla::from(rgb(0x1e293b)),
                primary_grad_end: Hsla::from(rgb(0x0f172a)),
                primary_fg: Hsla::from(rgb(0xffffff)),
                ..Self::base_light()
            },
            (ThemePreset::Graphite, true) => Self {
                page_grad_start: Hsla::from(rgb(0x090c12)),
                page_grad_end: Hsla::from(rgb(0x05070b)),
                page_bg: Hsla::from(rgb(0x080a0f)),
                sidebar_bg: Hsla::from(rgb(0x0d1119)).opacity(0.92),
                topbar_bg: Hsla::from(rgb(0x0f141e)).opacity(0.94),
                topbar_border: Hsla::from(rgb(0x222b3a)).opacity(0.92),
                nav_track_bg: Hsla::from(rgb(0x141b27)),
                card_bg: Hsla::from(rgb(0x11161f)).opacity(0.92),
                card_solid_bg: Hsla::from(rgb(0x141a24)),
                card_hover_bg: Hsla::from(rgb(0x1c2433)).opacity(0.96),
                card_active_bg: Hsla::from(rgb(0x18202d)),
                panel_bg: Hsla::from(rgb(0x11161f)).opacity(0.98),
                subtle_bg: Hsla::from(rgb(0x1a2230)),
                muted_surface_bg: Hsla::from(rgb(0x0e131c)),
                border: Hsla::from(rgb(0x242e3f)),
                divider: Hsla::from(rgb(0x1e2736)),
                border_strong: Hsla::from(rgb(0xe2e8f0)).opacity(0.28),
                text_primary: Hsla::from(rgb(0xeef2f7)),
                text_secondary: Hsla::from(rgb(0xcbd5e1)),
                text_muted: Hsla::from(rgb(0x94a3b8)),
                text_faint: Hsla::from(rgb(0x64748b)),
                primary_bg: Hsla::from(rgb(0xe2e8f0)),
                primary_grad_end: Hsla::from(rgb(0xcbd5e1)),
                primary_fg: Hsla::from(rgb(0x0f172a)),
                ..Self::base_dark()
            },
            (ThemePreset::Indigo, false) => Self {
                page_grad_start: Hsla::from(rgb(0xf2f5fd)),
                page_grad_end: Hsla::from(rgb(0xe7ecf8)),
                page_bg: Hsla::from(rgb(0xedf1fa)),
                sidebar_bg: Hsla::from(rgb(0xffffff)).opacity(0.86),
                topbar_bg: Hsla::from(rgb(0xffffff)).opacity(0.92),
                topbar_border: Hsla::from(rgb(0xdbe2f4)).opacity(0.92),
                nav_track_bg: Hsla::from(rgb(0xe6ebf8)),
                card_bg: Hsla::from(rgb(0xffffff)).opacity(0.94),
                card_solid_bg: Hsla::from(rgb(0xffffff)),
                card_hover_bg: Hsla::from(rgb(0xfafcff)),
                card_active_bg: Hsla::from(rgb(0xf4f7ff)),
                panel_bg: Hsla::from(rgb(0xffffff)).opacity(0.96),
                subtle_bg: Hsla::from(rgb(0xecf0fa)),
                muted_surface_bg: Hsla::from(rgb(0xf5f7fd)),
                border: Hsla::from(rgb(0xdbe2f4)).opacity(0.95),
                divider: Hsla::from(rgb(0xe8edf9)),
                border_strong: Hsla::from(rgb(0x4f46e5)).opacity(0.32),
                text_primary: Hsla::from(rgb(0x171b2e)),
                text_secondary: Hsla::from(rgb(0x3f4866)),
                text_muted: Hsla::from(rgb(0x5c6684)),
                text_faint: Hsla::from(rgb(0x949eb8)),
                primary_bg: Hsla::from(rgb(0x312e81)),
                primary_grad_end: Hsla::from(rgb(0x1e1b4b)),
                primary_fg: Hsla::from(rgb(0xffffff)),
                ..Self::base_light()
            },
            (ThemePreset::Indigo, true) => Self {
                page_grad_start: Hsla::from(rgb(0x0c1224)),
                page_grad_end: Hsla::from(rgb(0x070b18)),
                page_bg: Hsla::from(rgb(0x0a0f1f)),
                sidebar_bg: Hsla::from(rgb(0x10172b)).opacity(0.90),
                topbar_bg: Hsla::from(rgb(0x111930)).opacity(0.93),
                topbar_border: Hsla::from(rgb(0x283354)).opacity(0.92),
                nav_track_bg: Hsla::from(rgb(0x19223d)),
                card_bg: Hsla::from(rgb(0x151c33)).opacity(0.90),
                card_solid_bg: Hsla::from(rgb(0x17203a)),
                card_hover_bg: Hsla::from(rgb(0x202b4b)).opacity(0.95),
                card_active_bg: Hsla::from(rgb(0x1d2745)),
                panel_bg: Hsla::from(rgb(0x151c33)).opacity(0.97),
                subtle_bg: Hsla::from(rgb(0x1f2a47)),
                muted_surface_bg: Hsla::from(rgb(0x11182c)),
                border: Hsla::from(rgb(0x283354)),
                divider: Hsla::from(rgb(0x222c49)),
                border_strong: Hsla::from(rgb(0x818cf8)).opacity(0.38),
                text_primary: Hsla::from(rgb(0xeef2ff)),
                text_secondary: Hsla::from(rgb(0xc7d2fe)),
                text_muted: Hsla::from(rgb(0x94a3c7)),
                text_faint: Hsla::from(rgb(0x647296)),
                primary_bg: Hsla::from(rgb(0xe0e7ff)),
                primary_grad_end: Hsla::from(rgb(0xc7d2fe)),
                primary_fg: Hsla::from(rgb(0x1e1b4b)),
                ..Self::base_dark()
            },
            (ThemePreset::Paper, false) => Self {
                page_grad_start: Hsla::from(rgb(0xf6f3ec)),
                page_grad_end: Hsla::from(rgb(0xede8de)),
                page_bg: Hsla::from(rgb(0xf2eee6)),
                sidebar_bg: Hsla::from(rgb(0xfcfaf6)).opacity(0.90),
                topbar_bg: Hsla::from(rgb(0xfcfaf6)).opacity(0.94),
                topbar_border: Hsla::from(rgb(0xdfd7ca)).opacity(0.95),
                nav_track_bg: Hsla::from(rgb(0xeae4d9)),
                card_bg: Hsla::from(rgb(0xfcfaf6)).opacity(0.96),
                card_solid_bg: Hsla::from(rgb(0xfefcf9)),
                card_hover_bg: Hsla::from(rgb(0xffffff)),
                card_active_bg: Hsla::from(rgb(0xf7f3ec)),
                panel_bg: Hsla::from(rgb(0xfcfaf6)).opacity(0.98),
                subtle_bg: Hsla::from(rgb(0xeee9df)),
                muted_surface_bg: Hsla::from(rgb(0xf6f2ea)),
                border: Hsla::from(rgb(0xe1dacf)),
                divider: Hsla::from(rgb(0xebe5da)),
                border_strong: Hsla::from(rgb(0x44403c)).opacity(0.26),
                text_primary: Hsla::from(rgb(0x292524)),
                text_secondary: Hsla::from(rgb(0x57534e)),
                text_muted: Hsla::from(rgb(0x78716c)),
                text_faint: Hsla::from(rgb(0xa8a29e)),
                primary_bg: Hsla::from(rgb(0x292524)),
                primary_grad_end: Hsla::from(rgb(0x1c1917)),
                primary_fg: Hsla::from(rgb(0xfafaf9)),
                ..Self::base_light()
            },
            (ThemePreset::Paper, true) => Self {
                page_grad_start: Hsla::from(rgb(0x171412)),
                page_grad_end: Hsla::from(rgb(0x100e0c)),
                page_bg: Hsla::from(rgb(0x141210)),
                sidebar_bg: Hsla::from(rgb(0x1c1916)).opacity(0.92),
                topbar_bg: Hsla::from(rgb(0x1d1916)).opacity(0.94),
                topbar_border: Hsla::from(rgb(0x38312b)),
                nav_track_bg: Hsla::from(rgb(0x26211d)),
                card_bg: Hsla::from(rgb(0x201c18)).opacity(0.92),
                card_solid_bg: Hsla::from(rgb(0x241f1b)),
                card_hover_bg: Hsla::from(rgb(0x2d2722)).opacity(0.96),
                card_active_bg: Hsla::from(rgb(0x2a241f)),
                panel_bg: Hsla::from(rgb(0x201c18)).opacity(0.98),
                subtle_bg: Hsla::from(rgb(0x2c2621)),
                muted_surface_bg: Hsla::from(rgb(0x191613)),
                border: Hsla::from(rgb(0x38312b)),
                divider: Hsla::from(rgb(0x302a25)),
                border_strong: Hsla::from(rgb(0xe7dfd4)).opacity(0.28),
                text_primary: Hsla::from(rgb(0xf5f0e8)),
                text_secondary: Hsla::from(rgb(0xd6cfc5)),
                text_muted: Hsla::from(rgb(0xa8a29e)),
                text_faint: Hsla::from(rgb(0x78716c)),
                primary_bg: Hsla::from(rgb(0xf5f0e8)),
                primary_grad_end: Hsla::from(rgb(0xe7dfd4)),
                primary_fg: Hsla::from(rgb(0x1c1917)),
                ..Self::base_dark()
            },
        };

        p.preset = preset;
        p.accent = accent;
        p.density = density;

        // 强调色覆盖（Neutral 保留默认克制炭黑/反白美学）
        if accent != ThemeAccent::Neutral {
            let (main_rgb, end_rgb, fg_rgb) = match (accent, is_dark) {
                (ThemeAccent::Indigo, false) => (0x4f46e5, 0x4338ca, 0xffffff),
                (ThemeAccent::Indigo, true) => (0x6366f1, 0x4f46e5, 0xffffff),
                (ThemeAccent::Emerald, false) => (0x059669, 0x047857, 0xffffff),
                (ThemeAccent::Emerald, true) => (0x10b981, 0x059669, 0x052e16),
                (ThemeAccent::Amber, false) => (0xd97706, 0xb45309, 0xffffff),
                (ThemeAccent::Amber, true) => (0xf59e0b, 0xd97706, 0x1c1917),
                (ThemeAccent::Orange, false) => (0xea580c, 0xc2410c, 0xffffff),
                (ThemeAccent::Orange, true) => (0xf97316, 0xea580c, 0x1c1917),
                (ThemeAccent::Sky, false) => (0x0284c7, 0x0369a1, 0xffffff),
                (ThemeAccent::Sky, true) => (0x0ea5e9, 0x0284c7, 0x082f49),
                (ThemeAccent::Neutral, _) => unreachable!(),
            };
            let swatch = Hsla::from(rgb(accent.swatch_rgb(is_dark)));
            p.accent_primary = swatch;
            p.accent_tint = swatch.opacity(if is_dark { 0.16 } else { 0.10 });
            p.accent_border = swatch.opacity(if is_dark { 0.42 } else { 0.30 });
            p.primary_bg = Hsla::from(rgb(main_rgb));
            p.primary_grad_end = Hsla::from(rgb(end_rgb));
            p.primary_fg = Hsla::from(rgb(fg_rgb));
            p.accent_indigo = swatch;
            p.indigo_tint = p.accent_tint;
        } else {
            p.accent_primary = p.primary_bg;
            p.accent_tint = p.indigo_tint;
            p.accent_border = p.border_strong;
        }

        p
    }

    fn base_light() -> Self {
        Self {
            is_dark: false,
            preset: ThemePreset::Zinc,
            accent: ThemeAccent::Neutral,
            density: UiDensity::Comfortable,
            quota_bar_style: QuotaBarStyle::Continuous,
            quota_color_mode: QuotaColorMode::Status,
            quota_reset_format: QuotaResetFormat::Countdown,
            page_grad_start: Hsla::from(rgb(0xf3f5f9)),
            page_grad_end: Hsla::from(rgb(0xeaedf4)),
            page_bg: Hsla::from(rgb(0xf0f2f7)),
            sidebar_bg: Hsla::from(rgb(0xffffff)).opacity(0.86),
            topbar_bg: Hsla::from(rgb(0xffffff)).opacity(0.92),
            topbar_border: Hsla::from(rgb(0xe2e8f0)).opacity(0.90),
            nav_track_bg: Hsla::from(rgb(0xedf0f7)),
            card_bg: Hsla::from(rgb(0xffffff)).opacity(0.94),
            card_solid_bg: Hsla::from(rgb(0xffffff)),
            card_hover_bg: Hsla::from(rgb(0xffffff)),
            card_active_bg: Hsla::from(rgb(0xffffff)),
            panel_bg: Hsla::from(rgb(0xffffff)).opacity(0.96),
            subtle_bg: Hsla::from(rgb(0xf1f5f9)),
            muted_surface_bg: Hsla::from(rgb(0xf8fafc)),
            border: Hsla::from(rgb(0xe4e4e7)).opacity(0.92),
            divider: Hsla::from(rgb(0xf0f1f4)),
            border_strong: Hsla::from(rgb(0x18181b)).opacity(0.22),
            text_primary: Hsla::from(rgb(0x18181b)),
            text_secondary: Hsla::from(rgb(0x52525b)),
            text_muted: Hsla::from(rgb(0x71717a)),
            text_faint: Hsla::from(rgb(0xa1a1aa)),
            primary_bg: Hsla::from(rgb(0x18181b)),
            primary_grad_end: Hsla::from(rgb(0x09090b)),
            primary_fg: Hsla::from(rgb(0xffffff)),
            accent_primary: Hsla::from(rgb(0x18181b)),
            accent_tint: Hsla::from(rgb(0x18181b)).opacity(0.06),
            accent_border: Hsla::from(rgb(0x18181b)).opacity(0.22),
            accent_orange: Hsla::from(rgb(0xea580c)),
            accent_amber: Hsla::from(rgb(0xd97706)),
            accent_indigo: Hsla::from(rgb(0x27272a)),
            accent_blue: Hsla::from(rgb(0x3f3f46)),
            accent_cyan: Hsla::from(rgb(0x52525b)),
            accent_purple: Hsla::from(rgb(0x27272a)),
            status_ok: Hsla::from(rgb(0x059669)),
            status_warn: Hsla::from(rgb(0xd97706)),
            status_err: Hsla::from(rgb(0xdc2626)),
            status_idle: Hsla::from(rgb(0xd4d4d8)),
            ok_tint: Hsla::from(rgb(0x10b981)).opacity(0.10),
            warn_tint: Hsla::from(rgb(0xf59e0b)).opacity(0.11),
            err_tint: Hsla::from(rgb(0xef4444)).opacity(0.09),
            blue_tint: Hsla::from(rgb(0x18181b)).opacity(0.06),
            indigo_tint: Hsla::from(rgb(0x18181b)).opacity(0.06),
            cyan_tint: Hsla::from(rgb(0x18181b)).opacity(0.06),
            purple_tint: Hsla::from(rgb(0x18181b)).opacity(0.06),
        }
    }

    fn base_dark() -> Self {
        Self {
            is_dark: true,
            preset: ThemePreset::Zinc,
            accent: ThemeAccent::Neutral,
            density: UiDensity::Comfortable,
            quota_bar_style: QuotaBarStyle::Continuous,
            quota_color_mode: QuotaColorMode::Status,
            quota_reset_format: QuotaResetFormat::Countdown,
            page_grad_start: Hsla::from(rgb(0x0f1117)),
            page_grad_end: Hsla::from(rgb(0x090b10)),
            page_bg: Hsla::from(rgb(0x0c0e14)),
            sidebar_bg: Hsla::from(rgb(0x12151e)).opacity(0.88),
            topbar_bg: Hsla::from(rgb(0x131620)).opacity(0.92),
            topbar_border: Hsla::from(rgb(0x262b3a)).opacity(0.90),
            nav_track_bg: Hsla::from(rgb(0x1b2030)),
            card_bg: Hsla::from(rgb(0x171a24)).opacity(0.88),
            card_solid_bg: Hsla::from(rgb(0x191d28)),
            card_hover_bg: Hsla::from(rgb(0x232838)).opacity(0.94),
            card_active_bg: Hsla::from(rgb(0x1e2332)),
            panel_bg: Hsla::from(rgb(0x171a24)).opacity(0.96),
            subtle_bg: Hsla::from(rgb(0x222736)),
            muted_surface_bg: Hsla::from(rgb(0x131620)),
            border: Hsla::from(rgb(0x27272a)),
            divider: Hsla::from(rgb(0x27272a)).opacity(0.75),
            border_strong: Hsla::from(rgb(0xf4f4f5)).opacity(0.24),
            text_primary: Hsla::from(rgb(0xf4f4f5)),
            text_secondary: Hsla::from(rgb(0xd4d4d8)),
            text_muted: Hsla::from(rgb(0xa1a1aa)),
            text_faint: Hsla::from(rgb(0x71717a)),
            primary_bg: Hsla::from(rgb(0xf4f4f5)),
            primary_grad_end: Hsla::from(rgb(0xe4e4e7)),
            primary_fg: Hsla::from(rgb(0x18181b)),
            accent_primary: Hsla::from(rgb(0xf4f4f5)),
            accent_tint: Hsla::from(rgb(0xffffff)).opacity(0.08),
            accent_border: Hsla::from(rgb(0xf4f4f5)).opacity(0.24),
            accent_orange: Hsla::from(rgb(0xf97316)),
            accent_amber: Hsla::from(rgb(0xfbbf24)),
            accent_indigo: Hsla::from(rgb(0xf4f4f5)),
            accent_blue: Hsla::from(rgb(0xe4e4e7)),
            accent_cyan: Hsla::from(rgb(0xd4d4d8)),
            accent_purple: Hsla::from(rgb(0xf4f4f5)),
            status_ok: Hsla::from(rgb(0x34d399)),
            status_warn: Hsla::from(rgb(0xfbbf24)),
            status_err: Hsla::from(rgb(0xf87171)),
            status_idle: Hsla::from(rgb(0x52525b)),
            ok_tint: Hsla::from(rgb(0x10b981)).opacity(0.14),
            warn_tint: Hsla::from(rgb(0xf59e0b)).opacity(0.14),
            err_tint: Hsla::from(rgb(0xef4444)).opacity(0.14),
            blue_tint: Hsla::from(rgb(0xffffff)).opacity(0.08),
            indigo_tint: Hsla::from(rgb(0xffffff)).opacity(0.08),
            cyan_tint: Hsla::from(rgb(0xffffff)).opacity(0.08),
            purple_tint: Hsla::from(rgb(0xffffff)).opacity(0.08),
        }
    }

    pub fn is_compact(&self) -> bool {
        self.density == UiDensity::Compact
    }

    /// 密度留白缩放（保持字号可读，仅微调间距）。
    pub fn scale(&self, comfortable_px: f32) -> f32 {
        if self.is_compact() {
            (comfortable_px * 0.82).max(2.0)
        } else {
            comfortable_px
        }
    }

    /// 页面主背景柔和线性渐变。
    pub fn page_background(&self) -> Background {
        linear_gradient(
            180.,
            linear_color_stop(self.page_grad_start, 0.),
            linear_color_stop(self.page_grad_end, 1.),
        )
    }

    /// 主按钮高级渐变填充（随强调色自动联动）。
    pub fn brand_gradient(&self) -> Background {
        linear_gradient(
            180.,
            linear_color_stop(self.primary_bg, 0.),
            linear_color_stop(self.primary_grad_end, 1.),
        )
    }

    /// 顶栏激活导航项的渐变（兼容旧调用）。
    pub fn nav_active_gradient(&self) -> Background {
        linear_gradient(
            135.,
            linear_color_stop(self.primary_bg, 0.),
            linear_color_stop(self.primary_grad_end, 1.),
        )
    }

    /// 顶栏激活胶囊克制阴影。
    pub fn nav_active_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: Hsla::from(rgb(0x000000)).opacity(if self.is_dark { 0.32 } else { 0.08 }),
            offset: point(px(0.), px(1.)),
            blur_radius: px(4.),
            spread_radius: px(0.),
            inset: false,
        }]
    }

    /// Ultra 专属星耀紫靛铭牌渐变。
    pub fn ultra_gradient(&self) -> Background {
        linear_gradient(
            135.,
            linear_color_stop(Hsla::from(rgb(0x7c3aed)), 0.),
            linear_color_stop(Hsla::from(rgb(0x4f46e5)), 1.),
        )
    }

    /// Pro 专属宝石蓝铭牌渐变。
    pub fn pro_gradient(&self) -> Background {
        linear_gradient(
            135.,
            linear_color_stop(Hsla::from(rgb(0x2563eb)), 0.),
            linear_color_stop(Hsla::from(rgb(0x0284c7)), 1.),
        )
    }

    /// 卡片阴影。
    pub fn card_shadow(&self, emphasized: bool) -> Vec<BoxShadow> {
        let alpha = if self.is_dark { 0.42 } else { 0.10 };
        let base_alpha = if self.is_dark { 0.18 } else { 0.02 };
        if emphasized {
            vec![BoxShadow {
                color: Hsla::from(rgb(0x000000)).opacity(alpha),
                offset: point(px(0.), px(4.)),
                blur_radius: px(18.),
                spread_radius: px(1.),
                inset: false,
            }]
        } else {
            vec![BoxShadow {
                color: Hsla::from(rgb(0x000000)).opacity(base_alpha),
                offset: point(px(0.), px(1.)),
                blur_radius: px(4.),
                spread_radius: px(0.),
                inset: false,
            }]
        }
    }

    /// 按钮微抬升阴影。
    pub fn button_shadow(&self) -> Vec<BoxShadow> {
        let alpha = if self.is_dark { 0.30 } else { 0.08 };
        vec![BoxShadow {
            color: Hsla::from(rgb(0x000000)).opacity(alpha),
            offset: point(px(0.), px(1.)),
            blur_radius: px(4.),
            spread_radius: px(0.),
            inset: false,
        }]
    }

    pub fn with_quota_prefs(
        mut self,
        bar_style: QuotaBarStyle,
        color_mode: QuotaColorMode,
        reset_format: QuotaResetFormat,
    ) -> Self {
        self.quota_bar_style = bar_style;
        self.quota_color_mode = color_mode;
        self.quota_reset_format = reset_format;
        self
    }

    pub fn quota_color(&self, pct: i32) -> Hsla {
        match self.quota_color_mode {
            QuotaColorMode::Status => {
                if pct >= 50 {
                    self.status_ok
                } else if pct >= 20 {
                    self.status_warn
                } else {
                    self.status_err
                }
            }
            QuotaColorMode::Accent => {
                if pct <= 10 {
                    self.status_err
                } else {
                    self.accent_primary
                }
            }
            QuotaColorMode::Mono => {
                if pct >= 50 {
                    self.text_primary
                } else if pct >= 20 {
                    self.text_secondary
                } else {
                    self.text_muted
                }
            }
        }
    }

    pub fn quota_tint(&self, pct: i32) -> Hsla {
        match self.quota_color_mode {
            QuotaColorMode::Status => {
                if pct >= 50 {
                    self.ok_tint
                } else if pct >= 20 {
                    self.warn_tint
                } else {
                    self.err_tint
                }
            }
            QuotaColorMode::Accent => {
                if pct <= 10 {
                    self.err_tint
                } else {
                    self.accent_tint
                }
            }
            QuotaColorMode::Mono => self.subtle_bg,
        }
    }
}
