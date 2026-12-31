use std::borrow::Cow;

use gpui_kit::component::Icon;
use gpui_kit::{AssetSource, Hsla, Result, SharedString, Styled as _};

use crate::ui::layout::zpx;

pub use gpui_kit::assets::IconName as CatalogIcon;

pub const BRAND_LOGO_PATH: &str = "icons/brand-logo-128.png";
static BRAND_LOGO_PNG: &[u8] = include_bytes!("../../assets/icons/brand-logo-128.png");

#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == BRAND_LOGO_PATH {
            return Ok(Some(Cow::Borrowed(BRAND_LOGO_PNG)));
        }
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = gpui_kit::assets::AllAssets.list(path)?;
        if path.is_empty() || path == "icons" {
            items.push(SharedString::from(BRAND_LOGO_PATH));
        }
        Ok(items)
    }
}

pub fn lucide_icon(name: CatalogIcon, size_px: f32, color: Hsla) -> Icon {
    Icon::new(name).size(zpx(size_px)).text_color(color)
}
