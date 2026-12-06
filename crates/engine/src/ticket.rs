//! 组件创建票据，对应 `src/rime/ticket.{h,cc}`。

use crate::engine::Engine;
use crate::schema::Schema;

#[derive(Clone, Copy)]
pub struct Ticket<'a> {
    pub engine: Option<&'a Engine>,
    pub schema: Option<&'a Schema>,
    pub name_space: &'a str,
    pub klass: &'a str,
}

impl<'a> Ticket<'a> {
    pub fn new(engine: &'a Engine) -> Self {
        Self {
            engine: Some(engine),
            schema: Some(engine.schema()),
            name_space: "",
            klass: "",
        }
    }
}
