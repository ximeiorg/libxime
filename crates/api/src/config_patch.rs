use crate::*;

/// 把 `patch:` 节点应用到配置；`/+`、`+key` 追加，其余覆盖。
pub(crate) fn apply_config_patch(config: &mut config::Config, patch: &config::Config) {
    let Some(map) = patch.get_map("patch") else {
        return;
    };
    for (path, item) in map.iter() {
        let append_target = path.strip_suffix("/+").or_else(|| path.strip_prefix('+'));
        if let Some(target) = append_target {
            let mut list = config.get_list(target).cloned().unwrap_or_default();
            list.push(item.clone());
            config.set_item(target, config::ConfigItem::List(list));
        } else {
            config.set_item(path, item.clone());
        }
    }
}

/// 读取 `<name>.yaml` 并应用 `<name>.custom.yaml`，序列化为预设字符串。
pub(crate) fn patched_preset(dir: &Path, name: &str) -> Option<String> {
    let base = dir.join(format!("{name}.yaml"));
    if !base.is_file() {
        return None;
    }
    let mut config = config::Config::load_from_file(&base).ok()?;
    let custom = dir.join(format!("{name}.custom.yaml"));
    if let Ok(patch) = config::Config::load_from_file(&custom) {
        apply_config_patch(&mut config, &patch);
    }
    config.to_yaml_string().ok()
}

/// 方案自身没配 `ascii_composer/*` 时，回落到 `default` 预设。
///
/// 中英文切换（Shift/CapsLock）的按键样式通常写在 `default.custom.yaml` 里，
/// 方案文件不重复声明；不回落到预设就会出现「按 Shift 没反应」。
pub(crate) fn apply_default_preset_fallback(
    config: &mut config::Config,
    preset_yaml: Option<&str>,
) {
    const KEYS: [&str; 5] = [
        "ascii_composer/switch_key",
        "ascii_composer/bindings",
        "ascii_composer/good_old_caps_lock",
        "ascii_composer/inline_uppercase",
        "ascii_composer/inline_keypad",
    ];
    let Some(preset_yaml) = preset_yaml else {
        return;
    };
    let Ok(preset) = config::Config::from_yaml_str(preset_yaml) else {
        return;
    };
    for key in KEYS {
        if config.get_item(key).is_some() {
            continue;
        }
        if let Some(item) = preset.get_item(key) {
            config.set_item(key, item.clone());
        }
    }
}
