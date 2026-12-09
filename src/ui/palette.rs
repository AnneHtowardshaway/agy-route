//! 亮/暗双色板与白色毛玻璃设计 token（对齐 vps-switch 视觉规范）。
//!
//! 极度克制的单色 Zinc 灰白玻璃层次：
//! - 亮色：`#f9fafb → #f1f3f6` 柔和渐变底 + `white/82` 毛玻璃卡片 + `zinc-200/85` 1px 细边 + 炭黑 `#18181b` 主按钮；
//! - 暗色：`#111215 → #090a0c` 深炭底 + `#18181b/78` 磨砂卡片 + 纯白 `#f4f4f5` 反相主按钮；
//! - 全屏仅通过发光小状态灯（翡翠绿/琥珀/红）与右上角唯一橙色 `#f97316` 加号圆钮表达高饱和重点。

use gpui_kit::*;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub is_dark: bool,
    /// 页面顶部渐变起色（亮 `#f9fafb` / 暗 `#111215`）
    pub page_grad_start: Hsla,
    /// 页面底部渐变止色（亮 `#f1f3f6` / 暗 `#090a0c`）
    pub page_grad_end: Hsla,
    pub page_bg: Hsla,
    pub sidebar_bg: Hsla,
    /// 顶栏毛玻璃底（亮 `white/92` / 暗 `#11131a/90`）
    pub topbar_bg: Hsla,
    pub topbar_border: Hsla,
    /// 顶栏统一导航轨道底槽（亮冷雾灰蓝 / 暗深蓝炭）
    pub nav_track_bg: Hsla,
    /// 卡片默认毛玻璃底（亮 `white/82` / 暗 `#18181b/78`）
    pub card_bg: Hsla,
    /// 纯色卡片底（亮 `#ffffff` / 暗 `#18181b`）
    pub card_solid_bg: Hsla,
    /// 卡片悬停底（亮 `white/95` / 暗 `#27272a/92`）
    pub card_hover_bg: Hsla,
    /// 卡片选中/激活底（亮 `#ffffff` / 暗 `#27272a`）
    pub card_active_bg: Hsla,
    /// 浮层/抽屉/弹窗毛玻璃底（亮 `white/90` / 暗 `#18181b/92`）
    pub panel_bg: Hsla,
    /// 次级浅底（胶囊/代码块/进度条轨道，亮 `#f4f4f5` / 暗 `#27272a`）
    pub subtle_bg: Hsla,
    /// 更浅块底（亮 `#fafafa` / 暗 `#141417`）
    pub muted_surface_bg: Hsla,
    /// 常规细边框（亮 `zinc-200/85` / 暗 `zinc-800`）
    pub border: Hsla,
    /// 弱分隔线（亮 `#f1f2f4` / 暗 `zinc-800/70`）
    pub divider: Hsla,
    /// 选中态锐利边框（亮 `zinc-900/25` / 暗 `zinc-100/25`）
    pub border_strong: Hsla,
    /// 主文字（亮 `zinc-900` `#18181b` / 暗 `zinc-100` `#f4f4f5`）
    pub text_primary: Hsla,
    /// 次文字（亮 `zinc-600` `#52525b` / 暗 `zinc-300` `#d4d4d8`）
    pub text_secondary: Hsla,
    /// 灰文字（亮 `zinc-500` `#71717a` / 暗 `zinc-400` `#a1a1aa`）
    pub text_muted: Hsla,
    /// 弱文字（亮 `zinc-400` `#a1a1aa` / 暗 `zinc-500` `#71717a`）
    pub text_faint: Hsla,
    /// 主按钮底（亮炭黑 `#18181b` / 暗纯白 `#f4f4f5`）
    pub primary_bg: Hsla,
    pub primary_grad_end: Hsla,
    /// 主按钮文字（亮纯白 `#ffffff` / 暗炭黑 `#18181b`）
    pub primary_fg: Hsla,
    /// 新增圆钮橙色 `#f97316`
    pub accent_orange: Hsla,
    /// 收藏/星标琥珀 `#f59e0b`
    pub accent_amber: Hsla,
    /// 兼容旧字段：收敛为克制中性炭灰或微蓝
    pub accent_indigo: Hsla,
    pub accent_blue: Hsla,
    pub accent_cyan: Hsla,
    pub accent_purple: Hsla,
    /// 语义状态色（绿 / 琥珀 / 红 / 未知灰）
    pub status_ok: Hsla,
    pub status_warn: Hsla,
    pub status_err: Hsla,
    pub status_idle: Hsla,
    /// 克制轻底色（极低透明度，告别彩色药丸堆砌）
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
        if is_dark { Self::dark() } else { Self::light() }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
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

    pub fn dark() -> Self {
        Self {
            is_dark: true,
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

    /// 页面主背景柔和线性渐变（亮 `#f9fafb → #f1f3f6` / 暗 `#111215 → #090a0c`）。
    pub fn page_background(&self) -> Background {
        linear_gradient(
            180.,
            linear_color_stop(self.page_grad_start, 0.),
            linear_color_stop(self.page_grad_end, 1.),
        )
    }

    /// 主按钮纯炭黑/反白高级填充（取代旧蓝青渐变）。
    pub fn brand_gradient(&self) -> Background {
        linear_gradient(
            180.,
            linear_color_stop(self.primary_bg, 0.),
            linear_color_stop(self.primary_grad_end, 1.),
        )
    }

    /// 顶栏激活导航项的宝石靛蓝渐变。
    pub fn nav_active_gradient(&self) -> Background {
        if self.is_dark {
            linear_gradient(
                135.,
                linear_color_stop(Hsla::from(rgb(0x4f46e5)), 0.),
                linear_color_stop(Hsla::from(rgb(0x3b82f6)), 1.),
            )
        } else {
            linear_gradient(
                135.,
                linear_color_stop(Hsla::from(rgb(0x4f46e5)), 0.),
                linear_color_stop(Hsla::from(rgb(0x2563eb)), 1.),
            )
        }
    }

    /// 顶栏激活胶囊克制中性阴影（不再发蓝紫光）。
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

    /// 卡片阴影（对齐 vps-switch：默认极淡 0 1px 4px，强调态柔和 0 4px 18px）。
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

    pub fn quota_color(&self, pct: i32) -> Hsla {
        if pct >= 50 {
            self.status_ok
        } else if pct >= 20 {
            self.status_warn
        } else {
            self.status_err
        }
    }

    pub fn quota_tint(&self, pct: i32) -> Hsla {
        if pct >= 50 {
            self.ok_tint
        } else if pct >= 20 {
            self.warn_tint
        } else {
            self.err_tint
        }
    }
}
