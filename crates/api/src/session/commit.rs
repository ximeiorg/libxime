use super::Session;
use crate::userdb::{UserDbOp, UserDbWriter, sync_tabledb};
use crate::*;

impl Session {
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
        if self.user_db.is_none() {
            self.user_db = UserDbWriter::spawn(&path);
        }
        if let Some(writer) = self.user_db.as_mut() {
            writer.push(user_dict.take_dirty_entries());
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
            self.user_db = UserDbWriter::spawn(&path);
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
        let records: Vec<CommitRecord> = self.engine.context().commit_history().to_vec();
        let mut iter = records.iter().rev().peekable();
        if iter
            .peek()
            .is_some_and(|record| record.commit_type == "punct")
        {
            iter.next();
        }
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
            let Some(reverse) = &self.reverse else {
                continue;
            };
            let Some(reverse_code) = reverse.lookup(&phrase) else {
                continue;
            };
            let entry = dict::user_dictionary::DictEntry {
                text: phrase.clone(),
                custom_code: reverse_code,
                ..dict::user_dictionary::DictEntry::default()
            };
            if let Some(user_dict) = &mut self.user_dict {
                user_dict.update_entry_with_prefix(&entry, 0, "\x7fenc\x1f");
            }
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
        if self.engine.context().composition().segments().len() > 1 {
            let earlier = self
                .engine
                .context()
                .composition()
                .segments()
                .iter()
                .take(self.engine.context().composition().segments().len() - 1)
                .filter_map(|segment| segment.get_selected_candidate())
                .map(|candidate| {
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
                    )
                })
                .collect::<Vec<_>>();
            if !self.engine.select(index) {
                return false;
            }
            for (text, code, kind, components) in earlier {
                self.learn_selected_entry(&text, code.as_deref(), &kind, components.as_deref());
            }
            self.last_committed = Some(self.engine.committed_text().to_string());
            self.last_commit_type = Some(candidate_type);
            self.commit_serial = self.commit_serial.wrapping_add(1);
            self.sync_commit_history();
            self.encode_commit_history();
            self.refresh_prediction();
            return true;
        }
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
        self.last_committed = Some(text.to_string());
        self.last_commit_type = Some(candidate_type.to_string());
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.push_commit_history_sync(text, candidate_type, sync_context);
        self.run_lua_memorize(text);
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
        self.last_committed = Some(text.to_string());
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.last_commit_type = Some("raw".to_string());
        self.push_commit_history(text, "raw");
    }

    /// 按 `CommitRecord.type` 记录上屏类型；预测器依赖它判断预测链。
    pub fn commit_text_typed(&mut self, text: &str, commit_type: &str) {
        self.page_no = 0;
        // 提交先发 commit 信号，再 `Clear()` 触发 update。
        self.engine.context_mut().notify_commit();
        self.engine.set_input("");
        // 上屏即清空组合与候选，否则旧菜单会留到下一次输入里。
        self.engine.context_mut().clear_menu();
        self.last_committed = Some(text.to_string());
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
        self.engine.context_mut().notify_commit();
        self.engine.set_input("");
        self.engine.context_mut().clear_menu();
        self.last_committed = Some(text.clone());
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.last_commit_type = Some("raw".to_string());
        self.push_commit_history(&text, "raw");
        self.run_lua_memorize(&text);
        self.refresh_prediction();
        Some(text)
    }
}
