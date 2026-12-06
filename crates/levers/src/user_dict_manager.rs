//! `RimeUserDictManager` 的 Rust 侧最小实现（TSV 导出/导入/备份）。

use std::io;
use std::path::Path;

use dict::user_dictionary::UserDictionary;

pub struct UserDictManager {
    dict: UserDictionary,
}

impl UserDictManager {
    pub fn new(dict: UserDictionary) -> Self {
        Self { dict }
    }

    pub fn dict(&self) -> &UserDictionary {
        &self.dict
    }

    pub fn dict_mut(&mut self) -> &mut UserDictionary {
        &mut self.dict
    }

    pub fn export(&mut self, dict_name: &str, path: impl AsRef<Path>) -> io::Result<usize> {
        let text = self.dict.export_tsv(dict_name);
        let count = text
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .count();
        std::fs::write(path, text)?;
        Ok(count)
    }

    pub fn import(&mut self, path: impl AsRef<Path>) -> io::Result<usize> {
        let text = std::fs::read_to_string(path)?;
        Ok(self.dict.import_tsv(&text))
    }

    pub fn backup(&mut self, dict_name: &str, path: impl AsRef<Path>) -> io::Result<usize> {
        self.export(dict_name, path)
    }

    pub fn restore(&mut self, path: impl AsRef<Path>) -> io::Result<usize> {
        self.import(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_import_roundtrip() {
        let dir = std::env::temp_dir().join(format!("xime-levers-userdict-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut dict = UserDictionary::new();
        dict.import_text("ni \t你\tc=2 d=2 t=1\n");
        let mut manager = UserDictManager::new(dict);
        let path = dir.join("user.txt");
        assert_eq!(manager.export("test", &path).unwrap(), 1);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# Rime user dictionary export"));
        let mut other = UserDictManager::new(UserDictionary::new());
        assert_eq!(other.import(&path).unwrap(), 1);
        assert_eq!(other.dict().lookup_words("ni", false).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
