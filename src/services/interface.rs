use serde_json::Value;

use crate::services::instances::{load_settings_document, save_setting_value};

pub const INTERFACE_SCALES: [u32; 4] = [90, 100, 110, 125];
pub const INTERFACE_DENSITIES: [&str; 3] = ["theme", "compact", "comfortable"];
pub const PROJECT_FONTS: [&str; 1] = ["Cantarell"];
pub const FONT_THEME: &str = "theme";

pub fn density_spacing(px_value: f32) -> gpui::Pixels {
    gpui::px(px_value * gpui::ui_density_factor())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterfacePreferences {
    pub scale: u32,
    pub density: String,
    pub font: String,
}

impl Default for InterfacePreferences {
    fn default() -> Self {
        Self {
            scale: 100,
            density: "theme".to_string(),
            font: FONT_THEME.to_string(),
        }
    }
}

impl InterfacePreferences {
    pub fn from_document(document: &Value) -> Self {
        let value = document.get("interface_preferences");
        let defaults = Self::default();
        let scale = value
            .and_then(|value| value.get("scale"))
            .and_then(Value::as_u64)
            .map(|scale| scale as u32)
            .filter(|scale| INTERFACE_SCALES.contains(scale))
            .unwrap_or(defaults.scale);
        let density = value
            .and_then(|value| value.get("density"))
            .and_then(Value::as_str)
            .filter(|density| INTERFACE_DENSITIES.contains(density))
            .unwrap_or(&defaults.density)
            .to_string();
        let font = value
            .and_then(|value| value.get("font"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|font| !font.is_empty())
            .unwrap_or(&defaults.font)
            .to_string();
        Self {
            scale,
            density,
            font,
        }
    }

    pub fn load() -> Self {
        Self::from_document(&load_settings_document())
    }

    pub fn save(&self) {
        save_setting_value(
            "interface_preferences",
            serde_json::json!({
                "scale": self.scale,
                "density": self.density,
                "font": self.font,
            }),
        );
    }

    pub fn density_factor(&self) -> f32 {
        match self.density.as_str() {
            "compact" => 0.5,
            "comfortable" => 1.5,
            _ => 1.0,
        }
    }

    pub fn font_family(&self) -> Option<String> {
        (self.font != FONT_THEME).then(|| self.font.clone())
    }

    pub fn apply_appearance(&self) {
        gpui::set_ui_density_factor(self.density_factor());
        crate::theme::set_interface_font(self.font_family());
    }
}
