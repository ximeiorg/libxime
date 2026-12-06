//! Processor 接口，对应 `src/rime/processor.h`。

use config::Config;

use crate::context::Context;
use crate::key_event::KeyEvent;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ProcessResult {
    #[default]
    Noop,
    Accepted,
    Rejected,
}

impl ProcessResult {
    pub fn is_noop(self) -> bool {
        self == Self::Noop
    }
}

pub trait Processor: Send {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult;
}
