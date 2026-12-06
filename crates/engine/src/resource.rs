//! 资源路径解析，对应 `src/rime/resource.{h,cc}`。

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceType {
    pub name: String,
    pub prefix: String,
    pub suffix: String,
}

impl ResourceType {
    pub fn new(name: &str, prefix: &str, suffix: &str) -> Self {
        Self {
            name: name.to_string(),
            prefix: prefix.to_string(),
            suffix: suffix.to_string(),
        }
    }
}

pub struct ResourceResolver {
    resource_type: ResourceType,
    root_path: PathBuf,
}

impl ResourceResolver {
    pub fn new(resource_type: ResourceType) -> Self {
        Self {
            resource_type,
            root_path: PathBuf::new(),
        }
    }

    pub fn set_root_path(&mut self, root_path: impl Into<PathBuf>) {
        self.root_path = root_path.into();
    }

    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    pub fn resource_type(&self) -> &ResourceType {
        &self.resource_type
    }

    /// 把文件路径还原成资源 id。
    pub fn to_resource_id(&self, file_path: impl AsRef<Path>) -> String {
        let path = file_path.as_ref().to_string_lossy().replace('\\', "/");
        let start = if path.starts_with(&self.resource_type.prefix) {
            self.resource_type.prefix.len()
        } else {
            0
        };
        let end = if path.ends_with(&self.resource_type.suffix) {
            path.len() - self.resource_type.suffix.len()
        } else {
            path.len()
        };
        path[start..end.max(start)].to_string()
    }

    /// 给资源 id 补上前后缀。
    pub fn to_file_path(&self, resource_id: &str) -> String {
        let has_parent = Path::new(resource_id)
            .parent()
            .is_some_and(|p| !p.as_os_str().is_empty());
        let missing_prefix = !has_parent && !resource_id.starts_with(&self.resource_type.prefix);
        let missing_suffix = !resource_id.ends_with(&self.resource_type.suffix);
        format!(
            "{}{}{}",
            if missing_prefix {
                &self.resource_type.prefix
            } else {
                ""
            },
            resource_id,
            if missing_suffix {
                &self.resource_type.suffix
            } else {
                ""
            }
        )
    }

    pub fn resolve_path(&self, resource_id: &str) -> PathBuf {
        let file_name = self.to_file_path(resource_id);
        absolute(self.root_path.join(file_name))
    }
}

/// 默认路径不存在时尝试 fallback 目录。
pub struct FallbackResourceResolver {
    resolver: ResourceResolver,
    fallback_root_path: PathBuf,
}

impl FallbackResourceResolver {
    pub fn new(resource_type: ResourceType) -> Self {
        Self {
            resolver: ResourceResolver::new(resource_type),
            fallback_root_path: PathBuf::new(),
        }
    }

    pub fn set_root_path(&mut self, root_path: impl Into<PathBuf>) {
        self.resolver.set_root_path(root_path);
    }

    pub fn set_fallback_root_path(&mut self, fallback_root_path: impl Into<PathBuf>) {
        self.fallback_root_path = fallback_root_path.into();
    }

    pub fn root_path(&self) -> &Path {
        self.resolver.root_path()
    }

    pub fn resolve_path(&self, resource_id: &str) -> PathBuf {
        let file_name = self.resolver.to_file_path(resource_id);
        let default_path = absolute(self.resolver.root_path.join(&file_name));
        let default_rel = self.resolver.root_path.join(&file_name);
        if !default_rel.exists() {
            let fallback_rel = self.fallback_root_path.join(&file_name);
            if fallback_rel.exists() {
                return absolute(fallback_rel);
            }
        }
        default_path
    }
}

fn absolute(path: PathBuf) -> PathBuf {
    std::path::absolute(&path).unwrap_or(path)
}
