//! 组件条件（`when`），对应 `src/rime/gear/conditional_component.cc` 及
//! 相关逻辑。

use config::{ConfigItem, ConfigValue};

use crate::context::Context;

/// 递归判断 `when` 条件是否成立。
///
/// - 缺省/空条件：启用；
/// - 字符串：`option` / `!option`；
/// - map：`option`+`value`、`all_of`、`any_of`、`none_of`；
/// - 其他类型或未知 key：不启用。
pub fn condition_matches(condition: Option<&ConfigItem>, context: &Context) -> bool {
    let Some(condition) = condition else {
        return true;
    };
    match condition {
        ConfigItem::Value(ConfigValue::String(value)) => {
            if value.is_empty() {
                return false;
            }
            if let Some(name) = value.strip_prefix('!') {
                !context.get_option(name)
            } else {
                context.get_option(value)
            }
        }
        ConfigItem::Map(map) => {
            if let Some(option) = map.get_value("option").and_then(ConfigValue::as_str) {
                let expected = map
                    .get_value("value")
                    .and_then(ConfigValue::as_bool)
                    .unwrap_or(true);
                return context.get_option(option) == expected;
            }
            for (key, operation) in [
                ("all_of", Operation::All),
                ("any_of", Operation::Any),
                ("none_of", Operation::None),
            ] {
                if let Some(item) = map.get(key) {
                    let Some(list) = item.as_list() else {
                        return false;
                    };
                    let mut matches = Vec::new();
                    for child in list.iter() {
                        matches.push(condition_matches(Some(child), context));
                    }
                    return match operation {
                        Operation::All => matches.iter().all(|m| *m),
                        Operation::Any => matches.iter().any(|m| *m),
                        Operation::None => matches.iter().all(|m| !*m),
                    };
                }
            }
            false
        }
        _ => false,
    }
}

enum Operation {
    All,
    Any,
    None,
}
