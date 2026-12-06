//! Schema，对应 `src/rime/schema.h` 的最小实现。

use config::Config;

#[derive(Default)]
pub struct Schema {
    config: Config,
}

impl Schema {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut Config {
        &mut self.config
    }
}
