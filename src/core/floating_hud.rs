//! 只读探测本机 `AgyFloatingHud` 插件配置与运行态（零写入、零侵入外部插件目录）。

use serde::{Deserialize, Serialize};

/// 从 `~/.gemini/antigravity/plugin_data/agy-floating-hud/settings.json` 只读解析的配置快照。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FloatingHudConfig {
    #[serde(default)]
    pub visible: bool,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub dark_theme: String,
    #[serde(default)]
    pub light_theme: String,
    #[serde(default)]
    pub follow_host_theme: bool,
    #[serde(default)]
    pub last_host_tone: String,
    #[serde(default)]
    pub style_mode: String,
    #[serde(default)]
    pub collapsed_style: String,
    #[serde(default)]
    pub hover_morph: String,
    #[serde(default)]
    pub position_preset: String,
    #[serde(default)]
    pub opacity: Option<f32>,
}

/// 面向 UI 展示的 `AgyFloatingHud` 只读识别结果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FloatingHudStatus {
    pub supported: bool,
    pub detected: bool,
    pub running: bool,
    pub config: Option<FloatingHudConfig>,
    pub error: Option<String>,
}

impl FloatingHudStatus {
    /// 当前生效的 HUD 主题名（遵循 HUD 的 `followHostTheme` + `lastHostTone` 逻辑）。
    pub fn active_theme_key(&self) -> Option<&str> {
        let cfg = self.config.as_ref()?;
        let tone = cfg.last_host_tone.trim().to_ascii_lowercase();
        let chosen = if cfg.follow_host_theme && tone == "dark" && !cfg.dark_theme.trim().is_empty()
        {
            cfg.dark_theme.trim()
        } else if cfg.follow_host_theme
            && tone == "light"
            && !cfg.light_theme.trim().is_empty()
        {
            cfg.light_theme.trim()
        } else if !cfg.theme.trim().is_empty() {
            cfg.theme.trim()
        } else if !cfg.light_theme.trim().is_empty() {
            cfg.light_theme.trim()
        } else if !cfg.dark_theme.trim().is_empty() {
            cfg.dark_theme.trim()
        } else {
            return None;
        };
        Some(chosen)
    }

    /// 推导 HUD 当前明暗基调（`"light"` | `"dark"`）。
    pub fn resolved_tone(&self) -> Option<&'static str> {
        let cfg = self.config.as_ref()?;
        let tone = cfg.last_host_tone.trim().to_ascii_lowercase();
        if cfg.follow_host_theme {
            if tone == "dark" {
                return Some("dark");
            }
            if tone == "light" {
                return Some("light");
            }
        }
        match self.active_theme_key()?.to_ascii_lowercase().as_str() {
            "pewter" => Some("light"),
            "smoked" | "cosmos" | "bamboo" | "sapphire" => Some("dark"),
            _ => {
                if tone == "dark" {
                    Some("dark")
                } else {
                    Some("light")
                }
            }
        }
    }

    /// 推导可安全同步到 `agy-route` 的 `(theme_mode, theme_preset, theme_accent)`。
    pub fn mapped_appearance(&self) -> Option<(&'static str, &'static str, &'static str)> {
        let tone = self.resolved_tone()?;
        let (preset, accent) = map_hud_theme_to_preset_accent(self.active_theme_key()?);
        Some((tone, preset, accent))
    }
}

/// 解析 `settings.json` 原文。
pub fn parse_settings_json(raw: &str) -> Result<FloatingHudConfig, serde_json::Error> {
    serde_json::from_str(raw)
}

/// 将 HUD 主题标识映射为 `(theme_preset, theme_accent)`。
pub fn map_hud_theme_to_preset_accent(raw: &str) -> (&'static str, &'static str) {
    match raw.trim().to_ascii_lowercase().as_str() {
        "smoked" => ("graphite", "neutral"),
        "cosmos" => ("indigo", "indigo"),
        "sapphire" => ("indigo", "sky"),
        "bamboo" => ("graphite", "emerald"),
        _ => ("zinc", "neutral"), // pewter 及未知主题回落默认 Zinc 玻璃
    }
}

pub fn display_hud_theme_name(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "smoked" => "液态烟晶",
        "cosmos" => "深空星云",
        "bamboo" => "岚山竹影",
        "sapphire" => "午夜蓝宝石",
        "pewter" => "蚀刻雾银",
        _ => "默认样式",
    }
}

pub fn display_hud_style_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "aurora" => "流体极光",
        "frameless" => "去外框悬浮",
        "classic" => "光学毛玻璃",
        _ => "未知风格",
    }
}

pub fn display_hud_collapsed_style(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "e05" => "刘海融黑灵动岛".into(),
        "island" => "悬浮黑曜灵动岛".into(),
        "capsule" => "经典双行胶囊".into(),
        other if !other.is_empty() => other.to_ascii_uppercase(),
        _ => "默认".into(),
    }
}

/// 只读检测本机 `AgyFloatingHud` 插件配置与进程运行状态。
#[cfg(target_os = "macos")]
pub fn inspect_readonly() -> FloatingHudStatus {
    let mut status = FloatingHudStatus {
        supported: true,
        detected: false,
        running: is_hud_process_running(),
        config: None,
        error: None,
    };

    let Some(path) = dirs::home_dir()
        .map(|h| h.join(".gemini/antigravity/plugin_data/agy-floating-hud/settings.json"))
    else {
        return status;
    };

    if !path.is_file() {
        return status;
    }

    status.detected = true;
    match std::fs::read_to_string(&path) {
        Ok(raw) => match parse_settings_json(&raw) {
            Ok(cfg) => status.config = Some(cfg),
            Err(e) => status.error = Some(format!("解析配置失败: {e}")),
        },
        Err(e) => status.error = Some(format!("读取配置失败: {e}")),
    }
    status
}

#[cfg(not(target_os = "macos"))]
pub fn inspect_readonly() -> FloatingHudStatus {
    FloatingHudStatus {
        supported: false,
        detected: false,
        running: false,
        config: None,
        error: None,
    }
}

#[cfg(target_os = "macos")]
fn is_hud_process_running() -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, ProcessRefreshKind::new());
    sys.processes()
        .values()
        .any(|p| p.name().to_string_lossy().contains("AgyFloatingHud"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_map_floating_hud_settings() {
        let raw = r#"{
          "autoDimIdle": true,
          "collapsedStyle": "e05",
          "darkTheme": "bamboo",
          "followHostTheme": true,
          "hoverMorph": "m4",
          "lastHostTone": "light",
          "lightTheme": "pewter",
          "opacity": 0.94,
          "positionPreset": "top_center",
          "styleMode": "aurora",
          "theme": "pewter",
          "visible": true
        }"#;
        let cfg = parse_settings_json(raw).expect("parse hud json");
        let st = FloatingHudStatus {
            supported: true,
            detected: true,
            running: true,
            config: Some(cfg),
            error: None,
        };
        assert_eq!(st.active_theme_key(), Some("pewter"));
        assert_eq!(st.mapped_appearance(), Some(("light", "zinc", "neutral")));

        // 切至暗色宿主基调时应跟随 darkTheme = bamboo -> graphite + emerald
        let mut dark_st = st.clone();
        dark_st.config.as_mut().unwrap().last_host_tone = "dark".into();
        assert_eq!(dark_st.active_theme_key(), Some("bamboo"));
        assert_eq!(
            dark_st.mapped_appearance(),
            Some(("dark", "graphite", "emerald"))
        );

        // 关闭 followHostTheme 时直接跟随 theme 字段
        let mut direct_st = dark_st;
        direct_st.config.as_mut().unwrap().follow_host_theme = false;
        direct_st.config.as_mut().unwrap().theme = "sapphire".into();
        assert_eq!(direct_st.active_theme_key(), Some("sapphire"));
        assert_eq!(
            direct_st.mapped_appearance(),
            Some(("dark", "indigo", "sky"))
        );
    }
}
