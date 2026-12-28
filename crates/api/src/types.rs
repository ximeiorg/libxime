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

/// T9 右边候选匹配到的真实 RIME 候选信息。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct T9RimeCandidate {
    pub consumed_digits: i32,
    pub code: Option<String>,
    pub text: String,
    pub is_t9_user: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryTranslatorConfig {
    pub input: String,
    pub size: usize,
    pub quality: f64,
    pub tag: String,
}

pub use engine::context::CommitRecord;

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

/// 当前会话候选页快照（C ABI `RimeContext` 的数据源）。
#[derive(Clone, Debug, Default)]
pub struct XimeMenuSnapshot {
    pub page_size: usize,
    pub page_no: usize,
    pub is_last_page: bool,
    pub highlighted: usize,
    pub has_menu: bool,
    pub candidates: Vec<(String, String)>,
    pub select_keys: Option<String>,
    pub select_labels: Option<Vec<String>>,
}
