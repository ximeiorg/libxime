#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XimeContext {
    pub candidates: Vec<String>,
    pub candidate_comments: Vec<String>,
    pub candidate_preedits: Vec<String>,
    pub composition: String,
    /// 带提示符（tips / closing_tips）的组合串，供界面显示。
    pub preedit: String,
    pub committed_text: String,
    pub has_menu: bool,
    pub caret_pos: usize,
    pub highlighted_candidate: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryTranslatorConfig {
    pub input: String,
    pub size: usize,
    pub quality: f64,
    pub tag: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRecord {
    pub text: String,
    pub commit_type: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XimeStatus {
    pub is_composing: bool,
    pub schema_id: String,
    pub schema_name: String,
}

/// 用户词典补全候选首轮取多少条（参考实现首轮搜索上限 10）。
pub(crate) const USER_COMPLETION_LIMIT: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigValue {
    String(String),
    Bool(bool),
}
