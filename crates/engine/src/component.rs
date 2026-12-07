//! 组件工厂。

/// 可被注册表查找的组件工厂。
///
/// `Class<T, Args...>` 用模板参数区分创建参数；这里用泛型 `A` 表达。
pub trait Component<T, A>: Send + Sync {
    fn create(&self, args: A) -> T;
}

/// 无参数组件。
pub trait SimpleComponent<T>: Send + Sync {
    fn create(&self) -> T;
}

impl<T, C> Component<T, ()> for C
where
    C: SimpleComponent<T>,
{
    fn create(&self, _args: ()) -> T {
        self.create()
    }
}
