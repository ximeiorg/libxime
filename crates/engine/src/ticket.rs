//! 组件创建票据。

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

/// 拆分 `engine/*` 列表里的 prescription：`klass` 或 `klass@namespace`。
///
/// 对齐 C++ `Ticket(Engine*, component_type, prescription)`：无 `@` 后缀时
/// `name_space` 取组件类型（translator/segmentor/filter/processor），有则用
/// `@` 后的别名覆盖。`klass` 始终是不带命名空间的基础组件名，用于查工厂。
pub fn prescription_parts<'a>(
    prescription: &'a str,
    component_type: &'a str,
) -> (&'a str, &'a str) {
    match prescription.split_once('@') {
        Some((klass, name_space)) => (klass, name_space),
        None => (prescription, component_type),
    }
}
