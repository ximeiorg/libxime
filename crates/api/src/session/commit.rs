use super::Session;
use crate::userdb::{UserDbOp, UserDbWriter, sync_tabledb};
use crate::*;

/// 提交时按段拍下的学习快照：文本、编码、类型、句候选组件、是否已确认。
pub(crate) type LearningEntry = (
    String,
    Option<String>,
    String,
    Option<Vec<engine::candidate::PhraseEntry>>,
    bool,
);

/// C++ `ScriptTranslator::ConcatenatePhrases` 的工作载体（`CommitEntry`）：
/// 队列短语逐步拼接出的待保存条目。
#[derive(Default)]
struct CombinedCommit {
    text: String,
    /// 音节序列（对齐 C++ `CommitEntry::code`，写库时空格连接）。
    code: Vec<String>,
    /// 句候选展开的词条元素（对齐 C++ `CommitEntry::elements`）。
    elements: Vec<dict::user_dictionary::DictEntry>,
}

impl CombinedCommit {
    /// `C++ CommitEntry::AppendPhrase`：返回该短语贡献的音节数。
    fn append(&mut self, phrase: &LearningEntry) -> i32 {
        let (text, code, _, components, _) = phrase;
        self.text.push_str(text);
        let syllables: Vec<String> = code
            .iter()
            .flat_map(|code| code.split_whitespace().map(str::to_string))
            .collect();
        let syllable_count = syllables.len() as i32;
        self.code.extend(syllables);
        match components {
            Some(components) => {
                for component in components {
                    self.elements.push(dict::user_dictionary::DictEntry {
                        text: component.text.clone(),
                        code: component.code.clone(),
                        custom_code: component.custom_code.clone(),
                        ..dict::user_dictionary::DictEntry::default()
                    });
                }
            }
            None => self.elements.push(dict::user_dictionary::DictEntry {
                text: text.clone(),
                custom_code: code.clone().unwrap_or_default(),
                ..dict::user_dictionary::DictEntry::default()
            }),
        }
        syllable_count
    }
}

/// 词条的音节数（C++ `DictEntry::code.size()`）；带自定义码的词条（用户词）
/// 以空格切分计数。
fn element_syllables(entry: &dict::user_dictionary::DictEntry) -> i32 {
    if entry.custom_code.is_empty() {
        entry.code.len() as i32
    } else {
        entry.custom_code.split_whitespace().count() as i32
    }
}

impl Session {
    /// 追加一次上屏到累积缓冲（`Session::OnCommit` 的 `commit_text_ += text`）。
    pub(crate) fn append_commit_buffer(&mut self, text: &str) {
        if !text.is_empty() {
            self.commit_buffer.push_str(text);
        }
    }

    pub(crate) fn take_commit_buffer(&mut self) -> Option<String> {
        let text = std::mem::take(&mut self.commit_buffer);
        (!text.is_empty()).then_some(text)
    }

    /// 单会话设置选项（写 Context、重组并通知）。
    pub(crate) fn set_session_option(&mut self, name: &str, value: bool) {
        self.active_context_mut().set_option(name, value);
        self.engine.sync_composition();
        self.drain_lua_writes();
        if name == "prediction" {
            self.refresh_prediction();
        }
    }
    /// C++ `Engine::FormatText`：`full_shape` 开启时上屏文本做全角形态转换
    /// （提交历史仍保留原始文本；转换幂等）。
    pub(super) fn format_commit_text(&self, text: &str) -> String {
        if self.engine.context().get_option("full_shape") {
            engine::composition::format_full_shape(text)
        } else {
            text.to_string()
        }
    }

    pub(crate) fn push_commit_history(&mut self, text: &str, commit_type: &str) {
        self.push_commit_history_sync(text, commit_type, true);
    }

    /// 提交历史归 `Context` 所有；`sync_context` 供原生提交路径跳过双推
    /// （`commit_composition` 已推过），这里只负责同步 Lua 视图。
    fn push_commit_history_sync(&mut self, text: &str, commit_type: &str, sync_context: bool) {
        if text.is_empty() {
            return;
        }
        if sync_context {
            self.engine
                .context_mut()
                .push_commit_record(commit_type, text);
        }
        self.sync_commit_history();
    }

    /// 清空提交历史并同步给 Lua（未处理 BackSpace/Return 时清空）。
    pub(crate) fn clear_commit_history(&mut self) {
        self.engine.context_mut().clear_commit_history();
        self.sync_commit_history();
    }

    pub(crate) fn sync_commit_history(&self) {
        let texts: Vec<String> = self
            .engine
            .context()
            .commit_history()
            .iter()
            .map(|record| record.text.clone())
            .collect();
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.set_commit_history(&texts);
            }
        }
    }

    /// 把改过的词条交给写线程（参考实现 `Memory::OnCommit` 的落点）。
    pub(crate) fn persist_user_dict(&mut self) {
        let Some(path) = self.user_db_path.clone() else {
            return;
        };
        let tabledb = self.user_db_tabledb;
        let Some(user_dict) = self.user_dict.as_ref() else {
            return;
        };
        if tabledb {
            sync_tabledb(user_dict, &path);
            return;
        }
        let owner = user_dict.clone();
        let entries = user_dict.drain_dirty_entries();
        if self.user_db.is_none() {
            let user_id = self.user_id.clone();
            self.user_db = UserDbWriter::spawn(&path, Some(owner), user_id);
        }
        if let Some(writer) = self.user_db.as_mut() {
            writer.push(entries);
        }
    }

    /// 丢弃最近一次提交事务：恢复内存快照，并把写线程里已落盘的改动
    /// 逆转为旧值（删除新增键/写回恢复后的旧值）。
    pub(crate) fn revert_user_dict_transaction(
        &mut self,
        entries: &[dict::user_dictionary::DictEntry],
    ) {
        let keys: Vec<String> = {
            let Some(user_dict) = &self.user_dict else {
                return;
            };
            entries
                .iter()
                .filter_map(|entry| user_dict.raw_key(entry))
                .collect()
        };
        let reverted = self
            .user_dict
            .as_mut()
            .is_some_and(|user_dict| user_dict.revert_recent_transaction());
        if !reverted {
            return;
        }
        if self.user_db_tabledb {
            self.persist_user_dict();
            return;
        }
        let Some(path) = self.user_db_path.clone() else {
            return;
        };
        if self.user_db.is_none() {
            let owner = self.user_dict.clone();
            let user_id = self.user_id.clone();
            self.user_db = UserDbWriter::spawn(&path, owner, user_id);
        }
        let ops: Vec<UserDbOp> = keys
            .into_iter()
            .map(|key| {
                match self
                    .user_dict
                    .as_ref()
                    .and_then(|user_dict| user_dict.packed_entry(&key))
                {
                    Some(value) => UserDbOp::Update(key, value),
                    None => UserDbOp::Delete(key),
                }
            })
            .collect();
        if let Some(writer) = self.user_db.as_ref() {
            writer.push_ops(ops);
        }
    }

    /// `translator/packs`：与主码表共用音节表的扩展包名列表。
    pub(crate) fn pack_names(&self) -> Vec<String> {
        self.engine
            .schema()
            .config()
            .get_list("translator/packs")
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn add_candidate(&mut self, text: &str) {
        self.add_candidate_with_comment(text, "");
    }

    pub fn add_candidate_with_comment(&mut self, text: &str, comment: &str) {
        let candidate =
            engine::candidate::SimpleCandidate::new("xime", 0, 0, text).with_comment(comment);
        self.engine
            .context_mut()
            .ensure_menu()
            .add_candidate(std::sync::Arc::new(candidate));
    }

    pub fn delete_candidate_on_page(&mut self, index: usize) -> bool {
        let global = self
            .page_no
            .saturating_mul(self.page_size)
            .saturating_add(index);
        self.delete_candidate(global)
    }

    pub fn delete_candidate(&mut self, index: usize) -> bool {
        let candidate = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.get_candidate_at(index));
        let Some(candidate) = candidate else {
            return false;
        };
        let text = candidate.text().to_string();
        let candidate_code = candidate.code().map(str::to_string);
        let candidate_type = candidate.candidate_type().to_string();
        if self.user_dict_enabled
            && let Some(user_dict) = &mut self.user_dict
            && candidate_type != "prediction"
            && candidate_type != "sentence"
            && let Some(code) = candidate_code.as_deref().filter(|code| !code.is_empty())
        {
            // Memory::Memorize 用候选自身的 DictEntry code，而不是当前输入。
            let entry = dict::user_dictionary::DictEntry {
                text: text.clone(),
                custom_code: code.to_string(),
                ..dict::user_dictionary::DictEntry::default()
            };
            user_dict.update_entry(&entry, -1);
            self.persist_user_dict();
        }
        let removed = self
            .engine
            .context_mut()
            .menu_mut()
            .is_some_and(|menu| menu.remove_candidate(index));
        if removed {
            // 删除候选发 delete 通知，
            // Lua 侧 `ctx.delete_notifier` 监听者据此撤词。
            self.engine.context_mut().notify_delete();
            self.run_lua_delete();
        }
        removed
    }

    pub fn select_candidate_on_page(&mut self, index: usize) -> bool {
        let global = self
            .page_no
            .saturating_mul(self.page_size)
            .saturating_add(index);
        self.select_candidate(global)
    }

    /// C++ `UnityTableEncoder::DfsEncode`：逐字取反查码（词干优先），按
    /// `encoder/rules` 合成派生词编码；`limit` 是参考实现的 32 次 DFS 上限。
    fn dfs_encode_phrase(
        phrase: &str,
        pos: usize,
        code: &mut Vec<String>,
        encoder: &algo::TableEncoder,
        reverse: Option<&storage::reverse::ReverseDb>,
        limit: &mut i32,
    ) -> Option<String> {
        if *limit <= 0 {
            return None;
        }
        if pos >= phrase.len() {
            *limit -= 1;
            let mut encoded = String::new();
            if encoder.encode(&algo::RawCode(code.clone()), &mut encoded) && !encoded.is_empty() {
                return Some(encoded);
            }
            return None;
        }
        let ch = phrase[pos..].chars().next()?;
        let word = ch.to_string();
        let next = pos + word.len();
        let translations = reverse
            .and_then(|reverse| {
                reverse
                    .lookup_stems(&word)
                    .or_else(|| reverse.lookup(&word))
            })
            .map(|value| {
                value
                    .split_whitespace()
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let mut result = None;
        for translation in translations {
            if encoder.is_code_excluded(&translation) {
                continue;
            }
            code.push(translation);
            if let Some(found) =
                Self::dfs_encode_phrase(phrase, next, code, encoder, reverse, limit)
            {
                result = Some(found);
            }
            code.pop();
            if result.is_some() || *limit <= 0 {
                break;
            }
        }
        result
    }

    /// C++ `UnityTableEncoder::CreateEntry` + `EncodePhrase`：把词组按规则
    /// 编码后写入带 `\x7fenc\x1f` 前缀的用户词条。
    fn encode_phrase(&mut self, phrase: &str, commits: i32) -> bool {
        if !self.enable_encoder {
            return false;
        }
        let Some(encoder) = self.table_encoder.clone() else {
            // 词典没有 encoder/rules：保留旧的整词反查回退（无规则编码器时
            // C++ 不派生，但兼容既有只配 `enable_encoder` 的调用）。
            let Some(reverse) = &self.reverse else {
                return false;
            };
            let Some(reverse_code) = reverse.lookup(phrase) else {
                return false;
            };
            let entry = dict::user_dictionary::DictEntry {
                text: phrase.to_string(),
                custom_code: reverse_code,
                ..dict::user_dictionary::DictEntry::default()
            };
            return if let Some(user_dict) = &mut self.user_dict {
                let ok = user_dict.update_entry_with_prefix(&entry, commits, "\x7fenc\x1f");
                if ok {
                    self.learned_entries.push(entry);
                }
                ok
            } else {
                false
            };
        };
        if !encoder.loaded()
            || encoder.max_phrase_length() > 0
                && phrase.chars().count() as i32 > encoder.max_phrase_length()
        {
            return false;
        }
        let mut code = Vec::new();
        let mut limit = 32;
        let Some(encoded) = Self::dfs_encode_phrase(
            phrase,
            0,
            &mut code,
            &encoder,
            self.reverse.as_ref(),
            &mut limit,
        ) else {
            return false;
        };
        let entry = dict::user_dictionary::DictEntry {
            text: phrase.to_string(),
            custom_code: encoded,
            ..dict::user_dictionary::DictEntry::default()
        };
        if let Some(user_dict) = &mut self.user_dict {
            let ok = user_dict.update_entry_with_prefix(&entry, commits, "\x7fenc\x1f");
            if ok {
                self.learned_entries.push(entry);
            }
            ok
        } else {
            false
        }
    }

    /// `Memory::Memorize`：按键选词与 API 选词共用同一学习入口。
    /// 的 `encode_commit_history`。
    pub(crate) fn encode_commit_history(&mut self) {
        if !self.enable_encoder || !self.encode_commit_history {
            return;
        }
        let max_length = if self.max_encode_phrase_length == 0 {
            usize::MAX
        } else {
            self.max_encode_phrase_length
        };
        let phrases: Vec<String> = {
            let history = self.engine.context().commit_history();
            let mut iter = history.iter().rev().peekable();
            if iter
                .peek()
                .is_some_and(|record| record.commit_type == "punct")
            {
                iter.next();
            }
            let mut phrases = Vec::new();
            let mut phrase = String::new();
            for record in iter {
                if !matches!(
                    record.commit_type.as_str(),
                    "table" | "user_table" | "sentence" | "uniquified"
                ) {
                    break;
                }
                if phrase.is_empty() {
                    phrase = record.text.clone();
                    continue;
                }
                phrase = format!("{}{}", record.text, phrase);
                if phrase.chars().count() > max_length {
                    break;
                }
                phrases.push(phrase.clone());
            }
            phrases
        };
        for phrase in phrases {
            self.encode_phrase(&phrase, 0);
        }
        // 历史编码发生在 `learn_selected_entry` 的落盘之后，这里要再投递一次
        // 脏词条，否则派生词只留内存、快照里看不到（C++ 由 Memory 事务统一写）。
        if self.table_encoder.is_some() {
            self.persist_user_dict();
        }
    }

    pub(crate) fn learn_selected_entry(
        &mut self,
        text: &str,
        code: Option<&str>,
        candidate_type: &str,
        components: Option<&[engine::candidate::PhraseEntry]>,
    ) {
        if !self.user_dict_enabled || candidate_type == "prediction" {
            return;
        }
        if let Some(user_dict) = &mut self.user_dict {
            user_dict.commit_pending_transaction();
            user_dict.new_transaction();
        }
        // C++ `TableTranslator::Memorize`：commit_entry.elements（句候选为
        // components，单词候选为自身）逐个 `UpdateEntry(e, 1)`；多元素时
        // 再 `EncodePhrase(text, "1")`，不写整句编码词条。
        if self.table_translator {
            let multi = components.is_some_and(|components| components.len() > 1);
            if multi {
                let elements = components.unwrap_or_default().to_vec();
                for component in elements {
                    let entry = dict::user_dictionary::DictEntry {
                        text: component.text.clone(),
                        code: component.code.clone(),
                        custom_code: component.custom_code.clone(),
                        ..dict::user_dictionary::DictEntry::default()
                    };
                    if let Some(user_dict) = &mut self.user_dict
                        && user_dict.update_entry(&entry, 1)
                    {
                        self.learned_entries.push(entry);
                    }
                }
                self.encode_phrase(text, 1);
            } else if code.is_some_and(|code| !code.is_empty()) {
                let entry = dict::user_dictionary::DictEntry {
                    text: text.to_string(),
                    custom_code: code.unwrap_or_default().to_string(),
                    ..dict::user_dictionary::DictEntry::default()
                };
                if let Some(user_dict) = &mut self.user_dict
                    && user_dict.update_entry(&entry, 1)
                {
                    self.learned_entries.push(entry);
                }
            }
            self.persist_user_dict();
            return;
        }
        if let Some(components) = components
            && components.len() > 1
            && components.iter().any(|component| component.code.len() > 1)
        {
            let mut touched = Vec::new();
            for component in components {
                let entry = dict::user_dictionary::DictEntry {
                    text: component.text.clone(),
                    code: component.code.clone(),
                    custom_code: component.custom_code.clone(),
                    ..dict::user_dictionary::DictEntry::default()
                };
                if let Some(user_dict) = &mut self.user_dict
                    && user_dict.update_entry(&entry, 0)
                {
                    touched.push(entry);
                }
            }
            self.learned_entries.extend(touched);
        }
        if self.enable_encoder
            && text.chars().count() > 1
            && code.is_none()
            && let Some(reverse) = &self.reverse
            && let Some(reverse_code) = reverse.lookup(text)
        {
            let entry = dict::user_dictionary::DictEntry {
                text: text.to_string(),
                custom_code: reverse_code,
                ..dict::user_dictionary::DictEntry::default()
            };
            if let Some(user_dict) = &mut self.user_dict {
                user_dict.update_entry_with_prefix(&entry, 1, "\x7fenc\x1f");
            }
        }
        let Some(code) = code.filter(|code| !code.is_empty()) else {
            return;
        };
        let max_word_length = self
            .translators
            .first()
            .map(|translator| translator.max_word_length())
            .unwrap_or(0);
        if max_word_length > 0 && code.split_whitespace().count() > max_word_length as usize {
            return;
        }
        let path = self.user_db_path.clone();
        let entry = dict::user_dictionary::DictEntry {
            text: text.to_string(),
            custom_code: code.to_string(),
            ..dict::user_dictionary::DictEntry::default()
        };
        let _ = path;
        if let Some(user_dict) = &mut self.user_dict {
            user_dict.update_entry(&entry, 1);
        }
        self.persist_user_dict();
        self.learned_entries.push(entry);
    }

    /// 组合内各段已选候选的快照（Engine 提交会清空组合，学习/收尾先存）；
    /// 末项布尔表示该段状态是否 `>= Confirmed`（C++ `ProcessSegmentOnCommit`
    /// 的 flush 边界）。
    /// 组合内各段已选候选的快照（Engine 提交会清空组合，学习/收尾先存）；
    /// 末项布尔表示该段状态是否 `>= Confirmed`（C++ `ProcessSegmentOnCommit`
    /// 的 flush 边界）。无候选段（如标点后的裸字符段）保留为空标记
    /// （text/code/kind 皆空）：C++ 对其按未识别处理，是 flush 边界。
    pub(crate) fn composition_learning_snapshot(&self) -> Vec<LearningEntry> {
        self.engine
            .context()
            .composition()
            .segments()
            .iter()
            .map(|segment| {
                let Some(candidate) = segment.get_selected_candidate() else {
                    return (
                        String::new(),
                        None,
                        String::new(),
                        None,
                        segment.status >= engine::segmentation::SegmentStatus::Confirmed,
                    );
                };
                let components = engine::candidate::get_genuine_candidate(Some(&candidate))
                    .and_then(|genuine| {
                        genuine
                            .as_any()
                            .downcast_ref::<engine::candidate::SentenceCandidate>()
                            .map(|sentence| sentence.components().to_vec())
                    });
                (
                    candidate.text().to_string(),
                    candidate.code().map(str::to_string),
                    candidate.candidate_type().to_string(),
                    components,
                    segment.status >= engine::segmentation::SegmentStatus::Confirmed,
                )
            })
            .collect()
    }

    /// Engine 侧提交完成后的会话收尾（C++ `Memory::OnCommit` 学习 + 历史/Lua/
    /// 编码/预测同步）；调用方须先拍 `composition_learning_snapshot`。
    ///
    /// 学习按 C++ `ProcessSegmentOnCommit` 的队列语义：已识别（带码）段先入队，
    /// 遇到未识别段或 `>= Confirmed` 段才 flush。脚本翻译器（C++
    /// `ScriptTranslator` 覆写）的 `queue_` 是成员、跨提交保留——DirectCommit
    /// 等路径提交全 guess 组合时入队不 flush，留待下次提交合并学习；码表翻译器
    /// 走基类 `Memory::ProcessSegmentOnCommit`，`commit_entry` 是 OnCommit 局部
    /// 变量、不跨提交。末尾仍未 flush 的已识别 guess 段不学习。
    pub(crate) fn finish_engine_commit(&mut self, snapshot: &[LearningEntry]) {
        let committed = self.engine.committed_text().to_string();
        if self.user_dict_enabled {
            if self.table_translator {
                let mut pending: Vec<&LearningEntry> = Vec::new();
                for item in snapshot {
                    let (_, code, _, _, confirmed) = item;
                    let recognized = code.as_deref().is_some_and(|code| !code.is_empty());
                    if recognized {
                        pending.push(item);
                    }
                    if !recognized || *confirmed {
                        for (text, code, kind, components, _) in pending.drain(..) {
                            self.learn_selected_entry(
                                text,
                                code.as_deref(),
                                kind,
                                components.as_deref(),
                            );
                        }
                    }
                }
            } else {
                // C++ `Memory::OnCommit` 先 `StartSession()`（新事务）再逐段
                // 学习；`SaveCommitEntry` 的一次 flush 可能写多条，同属本次
                // 提交事务，BackSpace 的 `RevertRecentTransaction` 可整体回滚。
                if let Some(user_dict) = &mut self.user_dict {
                    user_dict.commit_pending_transaction();
                    user_dict.new_transaction();
                }
                for item in snapshot {
                    let (_, code, _, _, confirmed) = item;
                    let recognized = code.as_deref().is_some_and(|code| !code.is_empty());
                    if recognized {
                        self.learn_queue.push(item.clone());
                    }
                    if !recognized || *confirmed {
                        let queue = std::mem::take(&mut self.learn_queue);
                        self.concatenate_phrases(&queue);
                    }
                }
            }
        } else {
            self.learn_queue.clear();
        }
        self.last_committed = Some(committed.clone());
        self.append_commit_buffer(&committed);
        self.last_commit_type = Some(
            snapshot
                .iter()
                .rev()
                .find(|(_, _, kind, _, _)| !kind.is_empty())
                .map(|(_, _, kind, _, _)| kind.clone())
                .unwrap_or_else(|| "punct".to_string()),
        );
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.sync_commit_history();
        self.run_lua_memorize(&committed);
        self.encode_commit_history();
        self.refresh_prediction();
    }

    /// C++ `ScriptTranslator::ConcatenatePhrases`：把队列短语按
    /// `core_word_length` 分组，保存每组内的全部前缀子条目；`core_word_length`
    /// 关闭（<=0）时整队拼成一条保存。
    fn concatenate_phrases(&mut self, phrases: &[LearningEntry]) {
        if phrases.is_empty() {
            return;
        }
        let options = self.translators.first();
        let core_word_length = options.map(|t| t.core_word_length()).unwrap_or(0);
        let max_word_length = options.map(|t| t.max_word_length()).unwrap_or(0);
        let mut touched = false;
        if core_word_length <= 0 {
            let mut combined = CombinedCommit::default();
            for phrase in phrases {
                combined.append(phrase);
            }
            touched |= self.save_commit_entry(&combined, max_word_length);
        } else {
            let n = phrases.len();
            for i in 0..n {
                let mut combined = CombinedCommit::default();
                let mut cur_len = 0i32;
                let mut j = i;
                while j < n {
                    cur_len += combined.append(&phrases[j]);
                    if cur_len > core_word_length {
                        break;
                    }
                    touched |= self.save_commit_entry(&combined, max_word_length);
                    j += 1;
                }
                if j == i {
                    // 首短语自身超长（C++ `j == i` 分支）。
                    touched |= self.save_commit_entry(&combined, max_word_length);
                }
            }
        }
        if touched {
            self.persist_user_dict();
        }
    }

    /// C++ `ScriptTranslator::SaveCommitEntry`：条目音节数超
    /// `max_word_length` 时只更新元素词条（commits=0），否则完整记忆
    /// （`Memorize` = `UpdateElements` + `UpdateEntry(entry, 1)`）。
    /// 返回是否有词条写入。
    fn save_commit_entry(&mut self, combined: &CombinedCommit, max_word_length: i32) -> bool {
        let exceed = max_word_length > 0 && combined.code.len() as i32 > max_word_length;
        // C++ `UpdateElements`：避免「全单字拼成的短语」逐字更新——多元素且
        // 存在多音节元素才更新。
        if combined.elements.len() > 1 && combined.elements.iter().any(|e| element_syllables(e) > 1)
        {
            for element in &combined.elements {
                if let Some(user_dict) = &mut self.user_dict {
                    user_dict.update_entry(element, 0);
                }
            }
            self.learned_entries
                .extend(combined.elements.iter().cloned());
        }
        if exceed {
            return false;
        }
        let entry = dict::user_dictionary::DictEntry {
            text: combined.text.clone(),
            custom_code: combined.code.join(" "),
            ..dict::user_dictionary::DictEntry::default()
        };
        let mut updated = false;
        if let Some(user_dict) = &mut self.user_dict {
            updated = user_dict.update_entry(&entry, 1);
        }
        if updated {
            self.learned_entries.push(entry);
        }
        updated
    }

    /// 执行标点处理器延迟到重组之后的动作（确认选择 / 自动提交 / 前移组合）。
    pub(crate) fn apply_punctuator_action(&mut self, action: gears::PunctuatorAction) {
        match action {
            gears::PunctuatorAction::None => {}
            gears::PunctuatorAction::ForwardComposition => {
                self.engine.context_mut().composition_mut().forward();
                self.engine.context_mut().clear_menu();
            }
            gears::PunctuatorAction::ConfirmSelection => {
                let snapshot = self.composition_learning_snapshot();
                let before_serial = self.engine.commit_serial();
                if self.engine.confirm_current_selection() {
                    if self.engine.commit_serial() != before_serial {
                        self.finish_engine_commit(&snapshot);
                    } else {
                        // fluid_editor（`_auto_commit` 关闭）：只确认并前移空尾段。
                        self.engine.context_mut().clear_menu();
                    }
                }
            }
            gears::PunctuatorAction::CommitComposition => {
                let snapshot = self.composition_learning_snapshot();
                if self.engine.commit_composition() {
                    self.finish_engine_commit(&snapshot);
                }
            }
        }
    }

    /// 走 Engine 原生 `Select → OnSelect → Close/Confirm/Commit` 选候选；
    /// 会话层只补学习、Lua 同步与部分选择的余段重建。
    pub fn select_candidate(&mut self, index: usize) -> bool {
        let Some(candidate) = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.get_candidate_at(index))
        else {
            return false;
        };
        let text = candidate.text().to_string();
        let candidate_code = candidate.code().map(str::to_string);
        let candidate_type = candidate.candidate_type().to_string();
        let components =
            engine::candidate::get_genuine_candidate(Some(&candidate)).and_then(|genuine| {
                genuine
                    .as_any()
                    .downcast_ref::<engine::candidate::SentenceCandidate>()
                    .map(|sentence| sentence.components().to_vec())
            });
        if candidate_type == "switch"
            && let Some(option) = candidate_code.clone()
        {
            let enabled = self.engine.context().get_option(&option);
            self.engine.context_mut().set_option(&option, !enabled);
            self.page_no = 0;
            self.engine.set_input("");
            self.engine.context_mut().clear_menu();
            return true;
        }
        let input = self.engine.context().input().to_string();
        let end = candidate.end().min(input.len());
        // `Context::Select` 只确认候选覆盖的段；补全/部分匹配候选
        // 选择后应保留剩余输入继续组合。
        let partial = end > 0 && end < input.len() && candidate_type != "prediction";
        let before_commit_serial = self.engine.commit_serial();
        if partial {
            if !self.engine.select(index) {
                return false;
            }
            let remainder = input.get(end..).map(str::to_string);
            // 原生选择已按 `OnSelect` 截断末段；会话约定已选部分立即上屏、
            // 余下输入按新串重新组合。
            self.engine.set_input("");
            // 部分选择路径没有 `commit_composition` 预推，Context 同步照推。
            self.finish_selected_candidate(
                &text,
                candidate_code.as_deref(),
                &candidate_type,
                true,
                components.as_deref(),
            );
            if let Some(remainder) = remainder.filter(|remainder| !remainder.is_empty()) {
                self.set_input(&remainder);
            } else {
                self.refresh_prediction();
            }
            return true;
        }
        if !self.engine.select(index) {
            return false;
        }
        self.complete_full_selection(
            &text,
            candidate_code.as_deref(),
            &candidate_type,
            before_commit_serial,
            components.as_deref(),
        );
        true
    }

    /// 按键选词入口：旧按键路径按整串确认候选；仍走 Engine 原生提交。
    pub(crate) fn select_candidate_from_key(&mut self, index: usize) -> bool {
        let Some(candidate) = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.get_candidate_at(index))
        else {
            return false;
        };
        let text = candidate.text().to_string();
        let candidate_code = candidate.code().map(str::to_string);
        let candidate_type = candidate.candidate_type().to_string();
        let components =
            engine::candidate::get_genuine_candidate(Some(&candidate)).and_then(|genuine| {
                genuine
                    .as_any()
                    .downcast_ref::<engine::candidate::SentenceCandidate>()
                    .map(|sentence| sentence.components().to_vec())
            });
        // 无真实组合段（宿主注入候选/无 segmentor 简化状态）沿用整串覆盖选择。
        if self.engine.context().composition().segments().is_empty() {
            let before_commit_serial = self.engine.commit_serial();
            if !self.engine.select_covering_input_deferred(index) {
                return false;
            }
            self.complete_full_selection(
                &text,
                candidate_code.as_deref(),
                &candidate_type,
                before_commit_serial,
                components.as_deref(),
            );
            self.engine.context_mut().notify_select();
            return true;
        }
        // C++ `Context::Select` → `Engine::OnSelect`：先拍学习快照（末段换成
        // 本次选中的候选；提交发生时该段已位于输入末尾即 Confirmed）。
        let mut snapshot = self.composition_learning_snapshot();
        if let Some(last) = snapshot.last_mut() {
            *last = (
                text,
                candidate_code.clone(),
                candidate_type.clone(),
                components.clone(),
                true,
            );
        } else {
            snapshot.push((text, candidate_code, candidate_type, components, true));
        }
        let before_commit_serial = self.engine.commit_serial();
        if !self.engine.select_deferred(index) {
            return false;
        }
        if self.engine.commit_serial() != before_commit_serial {
            // `OnSelect` 已 `Commit()`：提交历史由 `commit_composition` 写入，
            // 会话侧补学习队列收尾、Lua 与预测刷新。
            self.engine.context_mut().clear_menu();
            self.finish_engine_commit(&snapshot);
            self.run_lua_select();
            self.engine.context_mut().notify_select();
            return true;
        }
        // 部分选择（`Segment::Close` 截断）或 fluid 未自动提交：保留组合，
        // 只把尾段新菜单同步为 Context 镜像并发出 select 通知。
        self.page_no = 0;
        self.engine.context_mut().clear_menu();
        self.sync_segment_menu();
        self.run_lua_select();
        self.engine.context_mut().notify_select();
        true
    }

    fn complete_full_selection(
        &mut self,
        text: &str,
        candidate_code: Option<&str>,
        candidate_type: &str,
        before_commit_serial: u64,
        components: Option<&[engine::candidate::PhraseEntry]>,
    ) {
        // `OnSelect` 可能在 `select`/`select_covering_input` 内已按
        // `_auto_commit` 提交组合（`commit_composition` 已写入 Context）。
        let mut composition_committed = self.engine.commit_serial() != before_commit_serial;
        if self.engine.commit_serial() == before_commit_serial {
            // 方案未启用自动上屏时 `OnSelect` 只补空尾段；取消空尾段后提交。
            self.engine.context_mut().composition_mut().trim();
            composition_committed = self.engine.commit_composition();
        }
        let committed = self.engine.committed_text().to_string();
        let text = if committed.is_empty() {
            text.to_string()
        } else {
            committed
        };
        self.engine.context_mut().clear_menu();
        // `commit_composition` 已把记录推进 Context 时不再双推。
        self.finish_selected_candidate(
            &text,
            candidate_code,
            candidate_type,
            !composition_committed,
            components,
        );
        self.encode_commit_history();
        self.refresh_prediction();
    }

    /// 原生选择后的会话收尾：学习、Lua 通知、提交历史与记忆。
    pub(crate) fn finish_selected_candidate(
        &mut self,
        text: &str,
        candidate_code: Option<&str>,
        candidate_type: &str,
        sync_context: bool,
        components: Option<&[engine::candidate::PhraseEntry]>,
    ) {
        self.learn_selected_entry(text, candidate_code, candidate_type, components);
        self.run_lua_select();
        let formatted = self.format_commit_text(text);
        self.append_commit_buffer(&formatted);
        self.last_committed = Some(formatted);
        self.last_commit_type = Some(candidate_type.to_string());
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.push_commit_history_sync(text, candidate_type, sync_context);
        match components {
            Some(entries) if !entries.is_empty() => {
                self.run_lua_memorize_with_entries(text, entries)
            }
            _ => self.run_lua_memorize(text),
        }
    }

    pub fn commit_history(&self) -> &[CommitRecord] {
        self.engine.context().commit_history()
    }

    pub fn commit_text(&mut self, text: &str) {
        self.commit_text_typed(text, "phrase");
    }

    /// 直接落历史 + sink
    /// （`CommitRecord{"raw", text}`），不经 `Context::Commit`——不发
    /// commit/select 通知，也不学习/编码/刷新预测。
    pub(crate) fn commit_engine_raw(&mut self, text: &str) {
        self.page_no = 0;
        self.engine.set_input("");
        // 上屏即清空组合与候选，否则旧菜单会留到下一次输入里。
        self.engine.context_mut().clear_menu();
        let formatted = self.format_commit_text(text);
        self.append_commit_buffer(&formatted);
        self.last_committed = Some(formatted);
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.last_commit_type = Some("raw".to_string());
        self.push_commit_history(text, "raw");
    }

    /// 按 `CommitRecord.type` 记录上屏类型；预测器依赖它判断预测链。
    pub fn commit_text_typed(&mut self, text: &str, commit_type: &str) {
        self.page_no = 0;
        // 提交先发 commit 信号，再 `Clear()` 触发 update。
        self.engine.context_mut().set_commit_notify_text(text);
        self.engine.context_mut().notify_commit();
        self.engine.set_input("");
        // 上屏即清空组合与候选，否则旧菜单会留到下一次输入里。
        self.engine.context_mut().clear_menu();
        let formatted = self.format_commit_text(text);
        self.append_commit_buffer(&formatted);
        self.last_committed = Some(formatted);
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.last_commit_type = Some(commit_type.to_string());
        self.push_commit_history(text, commit_type);
        self.encode_commit_history();
        self.run_lua_memorize(text);
        self.refresh_prediction();
    }

    pub fn commit(&mut self) -> Option<String> {
        let input = self.engine.context().input().to_string();
        if input.is_empty() {
            return None;
        }
        let text = input
            .split_once('`')
            .map_or(input.clone(), |(prefix, _)| prefix.to_string());
        self.page_no = 0;
        // 同 `commit_text_typed`：commit 信号先于 Clear 的 update。
        self.engine.context_mut().set_commit_notify_text(&text);
        self.engine.context_mut().notify_commit();
        self.engine.set_input("");
        self.engine.context_mut().clear_menu();
        let formatted = self.format_commit_text(&text);
        self.append_commit_buffer(&formatted);
        self.last_committed = Some(formatted);
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.last_commit_type = Some("raw".to_string());
        self.push_commit_history(&text, "raw");
        self.run_lua_memorize(&text);
        self.refresh_prediction();
        Some(text)
    }
}
