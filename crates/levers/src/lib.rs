//! 部署层占位。按 TODO P4 实现 Deployer/DeploymentTasks/UserDictManager。

pub mod deployment;
pub use deployment::Deployer;

pub mod compile_unit;
pub use compile_unit::{CompileGraph, CompileResult, CompileScheduler, CompileUnit};

pub mod custom_settings;
pub mod switcher_settings;
pub mod user_dict_manager;
pub use custom_settings::CustomSettings;
pub use switcher_settings::SwitcherSettings;
pub use user_dict_manager::UserDictManager;
