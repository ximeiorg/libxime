//! `RimeSwitcherSettings` 的 Rust 侧最小实现。

use crate::custom_settings::CustomSettings;

pub struct SwitcherSettings {
    settings: CustomSettings,
}

impl SwitcherSettings {
    pub fn new(app_name: &str, schema_id: &str) -> Option<Self> {
        CustomSettings::new(app_name, schema_id).map(|settings| Self { settings })
    }

    /// `switcher/hotkeys`；缺省为 `F4`。
    pub fn hotkeys(&self) -> Vec<String> {
        self.settings
            .get_list("switcher/hotkeys")
            .map_or_else(|| vec!["F4".to_string()], <[String]>::to_vec)
    }

    pub fn select_hotkey(&mut self, hotkey: &str) -> bool {
        if hotkey.is_empty() {
            return false;
        }
        self.settings
            .customize_list("switcher/hotkeys", vec![hotkey.to_string()])
    }

    pub fn set_hotkey(&mut self, index: usize, hotkey: &str) -> bool {
        if hotkey.is_empty() {
            return false;
        }
        let mut hotkeys = self.hotkeys();
        if index >= hotkeys.len() {
            hotkeys.push(hotkey.to_string());
        } else {
            hotkeys[index] = hotkey.to_string();
        }
        self.settings.customize_list("switcher/hotkeys", hotkeys)
    }

    pub fn settings(&self) -> &CustomSettings {
        &self.settings
    }

    pub fn settings_mut(&mut self) -> &mut CustomSettings {
        &mut self.settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_default_and_overrides() {
        let mut settings = SwitcherSettings::new("xime", "rime_ice").unwrap();
        assert_eq!(settings.hotkeys(), vec!["F4".to_string()]);
        assert!(settings.select_hotkey("F3"));
        assert_eq!(settings.hotkeys(), vec!["F3".to_string()]);
        assert!(settings.set_hotkey(0, "Control+grave"));
        assert_eq!(settings.hotkeys(), vec!["Control+grave".to_string()]);
    }
}
