use std::rc::Rc;

use gpui_kit::component::{Theme, ThemeConfig, ThemeMode};
use gpui_kit::*;

/// 装载白色毛玻璃浅色主题并根据配置切换亮/暗模式；在 macOS/Linux 上自动切换为系统原生 `.SystemUIFont`。
pub fn install(is_dark: bool, cx: &mut App) {
    Theme::change(ThemeMode::Light, None, cx);
    #[allow(unused_mut)]
    let mut config: ThemeConfig =
        serde_json::from_str(include_str!("../../assets/theme-light.json")).expect("theme json");
    #[cfg(not(windows))]
    {
        config.font_family = Some(".SystemUIFont".into());
    }
    cx.global_mut::<Theme>().light_theme = Rc::new(config);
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
