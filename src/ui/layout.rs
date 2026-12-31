//! 统一响应式断点底座（覆盖 760px 窄屏/半屏 ～ 2560px 宽屏/外接屏，支持全局 UI 等比缩放）。

use gpui_kit::Rems;

use crate::core::models::clamp_ui_zoom_pct;
use crate::ui::theme::UiDensity;

/// 基准 `1rem` 对应设计像素（与 `gpui-pre` / `gpui-component` 默认 `16px` 一致）。
pub const BASE_REM_PX: f32 = 16.0;

/// 将 100% 基准设计像素转换为随 `window.set_rem_size(px(16.0 * zoom))` 等比缩放的 `Rems`。
#[inline]
pub const fn zpx(design_px: f32) -> Rems {
    Rems(design_px / BASE_REM_PX)
}

/// 视口宽度分档。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeClass {
    /// `< 960px`：窄窗/分屏半屏（单列卡片、紧凑顶栏、设置页横向导航）
    Compact,
    /// `960..1279px`：常规笔记本窗口（双列卡片、收紧间距）
    Medium,
    /// `1280..1679px`：标准桌面窗口（双/三列卡片、双栏总览）
    Expanded,
    /// `>= 1680px`：宽屏/外接显示器（3～4 列卡片、宽幅内容区）
    Wide,
}

/// 由 `(viewport_w, viewport_h, density, zoom_pct)` 派生的响应式布局参数。
///
/// 注：`width` / `height` 为经 `zoom_pct` 折算后的有效逻辑尺寸（即 `1440px` 在 `120%` 下折算为 `1200` 有效单位），
/// 让所有断点与网格列数在放大时自动降列避免裁切溢出；`raw_width` / `raw_height` 保留物理逻辑视口尺寸供参考。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResponsiveLayout {
    pub width: f32,
    pub height: f32,
    pub raw_width: f32,
    pub raw_height: f32,
    pub zoom_pct: u16,
    pub size_class: SizeClass,
    pub density: UiDensity,
}

impl Default for ResponsiveLayout {
    fn default() -> Self {
        Self::from_viewport(1280.0, 820.0, UiDensity::Comfortable)
    }
}

impl ResponsiveLayout {
    pub const MIN_WINDOW_W: f32 = 760.0;
    pub const MIN_WINDOW_H: f32 = 560.0;
    pub const DEFAULT_WINDOW_W: f32 = 1280.0;
    pub const DEFAULT_WINDOW_H: f32 = 820.0;

    pub fn from_viewport(width: f32, height: f32, density: UiDensity) -> Self {
        Self::from_viewport_zoom(width, height, density, 100)
    }

    pub fn from_viewport_zoom(width: f32, height: f32, density: UiDensity, zoom_pct: u16) -> Self {
        let z = clamp_ui_zoom_pct(zoom_pct);
        let factor = z as f32 / 100.0;
        let rw = if width.is_finite() && width > 0.0 {
            width
        } else {
            Self::DEFAULT_WINDOW_W
        };
        let rh = if height.is_finite() && height > 0.0 {
            height
        } else {
            Self::DEFAULT_WINDOW_H
        };
        let w = rw / factor;
        let h = rh / factor;
        let size_class = if w < 960.0 {
            SizeClass::Compact
        } else if w < 1280.0 {
            SizeClass::Medium
        } else if w < 1680.0 {
            SizeClass::Expanded
        } else {
            SizeClass::Wide
        };
        Self {
            width: w,
            height: h,
            raw_width: rw,
            raw_height: rh,
            zoom_pct: z,
            size_class,
            density,
        }
    }

    pub fn is_compact_density(&self) -> bool {
        self.density == UiDensity::Compact
    }

    /// 密度缩放系数（仅作用于留白/间距，保持正文字号清晰可读）。
    pub fn spacing_scale(&self) -> f32 {
        if self.is_compact_density() {
            0.82
        } else {
            1.0
        }
    }

    pub fn space(&self, comfortable_px: f32) -> f32 {
        (comfortable_px * self.spacing_scale()).max(2.0)
    }

    /// 解除原 `1260px` 硬锁，放宽至 `2400px` 兼顾 2560px 与超宽屏可读性。
    pub fn content_max_w(&self) -> f32 {
        2400.0
    }

    pub fn page_pad_x(&self) -> f32 {
        let base = match self.size_class {
            SizeClass::Compact => 12.0,
            SizeClass::Medium => 18.0,
            SizeClass::Expanded => 24.0,
            SizeClass::Wide => 28.0,
        };
        self.space(base)
    }

    pub fn page_pad_y(&self) -> f32 {
        let base = match self.size_class {
            SizeClass::Compact => 12.0,
            SizeClass::Medium => 14.0,
            SizeClass::Expanded => 18.0,
            SizeClass::Wide => 20.0,
        };
        self.space(base)
    }

    /// 顶栏是否显示品牌文字（`< 860px` 仅留品牌图标避免挤压导航）。
    pub fn topbar_show_brand_text(&self) -> bool {
        self.width >= 860.0
    }

    /// 顶栏主导航是否显示文字标签（`< 920px` 切换为紧凑图标胶囊）。
    pub fn topbar_show_nav_labels(&self) -> bool {
        self.width >= 920.0
    }

    /// 顶栏主导航是否收紧内边距（`< 1120px`）。
    pub fn topbar_compact_nav(&self) -> bool {
        self.width < 1120.0
    }

    /// 顶栏路由状态胶囊是否显示 `:18921` 端口文本（`< 900px` 仅留状态灯）。
    pub fn topbar_show_port_label(&self) -> bool {
        self.width >= 900.0
    }

    pub fn topbar_height(&self) -> f32 {
        if self.is_compact_density() {
            50.0
        } else {
            56.0
        }
    }

    pub fn topbar_pad_x(&self) -> f32 {
        if self.width < 900.0 {
            10.0
        } else if self.width < 1200.0 {
            14.0
        } else {
            18.0
        }
    }

    /// 页内搜索框响应式宽度。
    pub fn search_box_w(&self) -> f32 {
        if self.width < 900.0 {
            152.0
        } else if self.width < 1180.0 {
            186.0
        } else {
            216.0
        }
    }

    /// 总览 KPI 卡片列数（`< 860px` 改为单列纵向堆叠）。
    pub fn kpi_cols(&self) -> usize {
        if self.width < 860.0 { 1 } else { 3 }
    }

    /// 总览中部「当前会话 + 实时路由」是否保持双栏并排。
    pub fn dashboard_split(&self) -> bool {
        self.width >= 1060.0
    }

    /// 总览右侧实时路由栏自适应宽度。
    pub fn dashboard_side_w(&self) -> f32 {
        (self.width * 0.31).clamp(340.0, 460.0)
    }

    /// 账号等重信息卡片网格列数（1 / 2 / 3 / 4；提高 3 列阈值避免 1576px 下卡片拥挤折行）。
    pub fn account_cols(&self) -> usize {
        if self.width < 980.0 {
            1
        } else if self.width < 1620.0 {
            2
        } else if self.width < 2160.0 {
            3
        } else {
            4
        }
    }

    /// 顶栏是否展示完整 `- 100% +` 缩放胶囊（窄屏或高缩放下收起避免挤压主导航）。
    pub fn topbar_show_zoom_controls(&self) -> bool {
        self.width >= 1080.0
    }

    /// 代理桥卡片网格列数（1 / 2 / 3 / 4）。
    pub fn proxy_cols(&self) -> usize {
        if self.width < 940.0 {
            1
        } else if self.width < 1380.0 {
            2
        } else if self.width < 1920.0 {
            3
        } else {
            4
        }
    }

    /// 主题预设卡片网格列数（1 / 2 / 4）。
    pub fn preset_cols(&self) -> usize {
        if self.width < 760.0 {
            1
        } else if self.width < 1260.0 {
            2
        } else {
            4
        }
    }

    /// Web 桥接可用账号卡片列数（1 / 2 / 3）。
    pub fn bridge_account_cols(&self) -> usize {
        if self.width < 960.0 {
            1
        } else if self.width < 1560.0 {
            2
        } else {
            3
        }
    }

    /// 设置页是否使用左侧竖向分类栏（`< 900px` 切换为顶部横向胶囊）。
    pub fn settings_sidebar(&self) -> bool {
        self.width >= 900.0
    }

    /// 设置页侧栏宽度。
    pub fn settings_sidebar_w(&self) -> f32 {
        if self.width < 1120.0 {
            168.0
        } else {
            196.0
        }
    }

    /// 宽表格是否需要启用横向滚动容器。
    pub fn needs_table_scroll(&self, min_table_w: f32) -> bool {
        let inner_w = self.width - self.page_pad_x() * 2.0;
        inner_w < min_table_w
    }

    /// 弹窗宽度安全钳制（两侧各留 16px 呼吸空间）。
    pub fn modal_w(&self, preferred: f32) -> f32 {
        let avail = (self.width - 32.0).max(320.0);
        preferred.min(avail)
    }

    /// 弹窗最大高度安全钳制（上下各留 16px 呼吸空间）。
    pub fn modal_max_h(&self, preferred: f32) -> f32 {
        let avail = (self.height - 32.0).max(320.0);
        preferred.min(avail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakpoints_scale_smoothly_from_760_to_2560() {
        let narrow = ResponsiveLayout::from_viewport(760.0, 560.0, UiDensity::Comfortable);
        assert_eq!(narrow.size_class, SizeClass::Compact);
        assert!(!narrow.topbar_show_brand_text());
        assert!(!narrow.topbar_show_nav_labels());
        assert!(!narrow.settings_sidebar());
        assert!(!narrow.dashboard_split());
        assert_eq!(narrow.kpi_cols(), 1);
        assert_eq!(narrow.account_cols(), 1);
        assert_eq!(narrow.proxy_cols(), 1);
        assert_eq!(narrow.modal_w(820.0), 728.0);
        assert_eq!(narrow.modal_max_h(720.0), 528.0);

        let mid = ResponsiveLayout::from_viewport(1080.0, 720.0, UiDensity::Comfortable);
        assert_eq!(mid.size_class, SizeClass::Medium);
        assert!(mid.topbar_show_brand_text());
        assert!(mid.topbar_show_nav_labels());
        assert!(mid.settings_sidebar());
        assert!(mid.dashboard_split());
        assert_eq!(mid.kpi_cols(), 3);
        assert_eq!(mid.account_cols(), 2);
        assert_eq!(mid.proxy_cols(), 2);

        let std = ResponsiveLayout::from_viewport(1440.0, 900.0, UiDensity::Comfortable);
        assert_eq!(std.size_class, SizeClass::Expanded);
        assert_eq!(std.account_cols(), 2);
        assert_eq!(std.proxy_cols(), 3);
        assert_eq!(std.preset_cols(), 4);

        let wide = ResponsiveLayout::from_viewport(2560.0, 1440.0, UiDensity::Compact);
        assert_eq!(wide.size_class, SizeClass::Wide);
        assert_eq!(wide.account_cols(), 4);
        assert_eq!(wide.proxy_cols(), 4);
        assert_eq!(wide.content_max_w(), 2400.0);
        assert!(wide.is_compact_density());
        assert!(wide.topbar_height() < 56.0);
        assert!(wide.page_pad_x() < 28.0);

        let zoomed = ResponsiveLayout::from_viewport_zoom(1440.0, 900.0, UiDensity::Comfortable, 125);
        assert_eq!(zoomed.zoom_pct, 125);
        assert!((zoomed.width - 1152.0).abs() < 0.5);
        assert_eq!(zoomed.size_class, SizeClass::Medium);
        assert_eq!(zoomed.account_cols(), 2);
        assert_eq!(zoomed.proxy_cols(), 2);
        assert!(zoomed.topbar_show_zoom_controls());

        let zoomed_150 = ResponsiveLayout::from_viewport_zoom(1280.0, 820.0, UiDensity::Comfortable, 150);
        assert_eq!(zoomed_150.size_class, SizeClass::Compact);
        assert_eq!(zoomed_150.account_cols(), 1);
        assert!(!zoomed_150.topbar_show_zoom_controls());
    }
}
