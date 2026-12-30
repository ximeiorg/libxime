//! 用户词典
//! tick 计数与 `CreateDictEntry` 语义。
//!
//! 用户词权重与系统词一样处于 log 域：
//! `weight = log(formula_p(...)) + credibility`。
//! 衰减使用 `formula_d(d, t, da, ta) = d + da * exp((ta - t) / 200)`。

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::user_db::UserDbValue;

/// 已衰减到该权重以下的历史词不再进候选。
const DISCARD_THRESHOLD: f64 = 1e-200;

/// `algo::formula_d`。
pub fn formula_d(d: f64, t: f64, da: f64, ta: f64) -> f64 {
    d + da * ((ta - t) / 200.0).exp()
}

/// `algo::formula_p`。
pub fn formula_p(s: f64, u: f64, t: f64, d: f64) -> f64 {
    let k_m = 1.0 / (1.0 - (-0.005f64).exp());
    let m = s - (s - u) * (1.0 - (-t / 10000.0).exp()).powi(10);
    if d < 20.0 {
        m + (0.5 - m) * (d / k_m)
    } else {
        m + (1.0 - m) * (4f64.powf(d / k_m) - 1.0) / 3.0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DictEntry {
    pub text: String,
    pub code: Vec<i32>,
    pub weight: f64,
    pub commit_count: i32,
    pub custom_code: String,
    pub quality_len: f64,
    pub remaining_code_length: usize,
    /// 补全时合成 `~` + 剩余码。
    pub comment: String,
    pub preedit: String,
    pub matching_code_size: usize,
    /// 来自 `\x7fenc\x1f` 前缀的 UnityTableEncoder 派生词（C++ `is_constructed`）。
    pub constructed: bool,
}

impl DictEntry {
    /// 精确匹配：未标记或全部音节命中。
    pub fn is_exact_match(&self) -> bool {
        self.matching_code_size == 0 || self.matching_code_size == self.code.len()
    }

    /// 预测匹配：命中数大于 0 且小于完整编码。
    pub fn is_predictive_match(&self) -> bool {
        self.matching_code_size != 0 && self.matching_code_size < self.code.len()
    }
}

impl From<&DictEntry> for engine::candidate::PhraseEntry {
    fn from(entry: &DictEntry) -> Self {
        Self {
            text: entry.text.clone(),
            comment: entry.comment.clone(),
            preedit: entry.preedit.clone(),
            code: entry.code.clone(),
            custom_code: entry.custom_code.clone(),
            weight: entry.weight,
            quality_len: entry.quality_len,
            commit_count: entry.commit_count,
            remaining_code_length: entry.remaining_code_length,
            matching_code_size: entry.matching_code_size,
        }
    }
}

impl From<DictEntry> for engine::candidate::PhraseEntry {
    fn from(entry: DictEntry) -> Self {
        Self::from(&entry)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct StoredEntry {
    code: String,
    text: String,
    commits: i32,
    dee: f64,
    tick: u64,
}

/// 进行中的事务：记录被修改键的原值（`None` 表示事务开始前不存在）。
struct Transaction {
    changes: BTreeMap<String, Option<StoredEntry>>,
    tick: u64,
    started: Instant,
}

/// 事务回滚窗口（秒），与参考实现 `time(NULL) - transaction_time_ > 3` 对齐。
const TRANSACTION_WINDOW: Duration = Duration::from_secs(3);

#[derive(Default, Clone)]
pub struct UserDictionary {
    entries: Arc<Mutex<BTreeMap<String, StoredEntry>>>,
    loaded: Arc<AtomicBool>,
    scans: Arc<AtomicUsize>,
    transactions: Arc<Mutex<Vec<Transaction>>>,
    tick: Arc<AtomicU64>,
    /// syllable id -> spelling；由 API 在加载 table 后注入。
    syllabary: Arc<Mutex<Option<Arc<Vec<String>>>>>,
    /// 自上次落盘以来改过的 key，`sync_to_leveldb` 只写这些（全量写要几百毫秒）。
    dirty: Arc<Mutex<std::collections::BTreeSet<String>>>,
    readonly: Arc<AtomicBool>,
    disabled: Arc<AtomicBool>,
}

impl UserDictionary {
    pub fn new() -> Self {
        Self::default()
    }

    /// 共享同一份 userdb 内存状态；模拟多个 UserDictionary 实例。
    pub fn shared_clone(&self) -> Self {
        Self {
            entries: Arc::clone(&self.entries),
            loaded: Arc::clone(&self.loaded),
            scans: Arc::clone(&self.scans),
            transactions: Arc::clone(&self.transactions),
            tick: Arc::clone(&self.tick),
            syllabary: Arc::clone(&self.syllabary),
            dirty: Arc::clone(&self.dirty),
            readonly: Arc::clone(&self.readonly),
            disabled: Arc::clone(&self.disabled),
        }
    }

    pub fn set_syllabary(&mut self, syllables: Vec<String>) {
        *self
            .syllabary
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(syllables));
    }

    pub fn tick(&self) -> u64 {
        self.tick.load(Ordering::SeqCst)
    }

    pub fn set_tick(&self, tick: u64) {
        self.tick.store(tick, Ordering::SeqCst);
    }

    pub fn loaded(&self) -> bool {
        self.loaded.load(Ordering::SeqCst) && !self.disabled.load(Ordering::SeqCst)
    }

    pub fn readonly(&self) -> bool {
        self.readonly.load(Ordering::SeqCst)
    }

    pub fn set_readonly(&self, readonly: bool) {
        self.readonly.store(readonly, Ordering::SeqCst);
    }

    pub fn disabled(&self) -> bool {
        self.disabled.load(Ordering::SeqCst)
    }

    pub fn disable(&self) {
        self.disabled.store(true, Ordering::SeqCst);
    }

    pub fn enable(&self) {
        self.disabled.store(false, Ordering::SeqCst);
    }

    /// 是否有尚未落盘的改动（供 Lua 更新后的落盘调度判断）。
    pub fn has_dirty(&self) -> bool {
        !self
            .dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_empty()
    }

    /// 加载用户词典；同一底层 store 只全量扫描一次。
    pub fn load(&mut self) -> bool {
        if self.disabled() {
            return false;
        }
        if !self.loaded.swap(true, Ordering::SeqCst) {
            self.scans.fetch_add(1, Ordering::SeqCst);
        }
        true
    }

    pub fn load_scans(&self) -> usize {
        self.scans.load(Ordering::SeqCst)
    }

    pub fn new_transaction(&mut self) -> bool {
        let mut transactions = self
            .transactions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        transactions.clear();
        transactions.push(Transaction {
            changes: BTreeMap::new(),
            tick: self.tick(),
            started: Instant::now(),
        });
        true
    }

    /// 记录事务中首次被改写键的原值；必须在持有 `entries` 锁时调用。
    fn record_transaction_change(&self, key: &str, previous: Option<StoredEntry>) {
        let mut transactions = self
            .transactions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(transaction) = transactions.last_mut() {
            transaction
                .changes
                .entry(key.to_string())
                .or_insert(previous);
        }
    }

    pub fn revert_recent_transaction(&mut self) -> bool {
        let mut transactions = self
            .transactions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(transaction) = transactions.last() else {
            return false;
        };
        if transaction.started.elapsed() > TRANSACTION_WINDOW {
            return false;
        }
        let Some(transaction) = transactions.pop() else {
            return false;
        };
        drop(transactions);
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut dirty = self
            .dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for (key, previous) in transaction.changes {
            match previous {
                Some(previous) => {
                    if entries.get(&key) != Some(&previous) {
                        dirty.insert(key.clone());
                        entries.insert(key, previous);
                    }
                }
                None => {
                    if entries.remove(&key).is_some() {
                        dirty.remove(&key);
                    }
                }
            }
        }
        self.set_tick(transaction.tick);
        true
    }

    pub fn commit_pending_transaction(&mut self) -> bool {
        self.transactions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .pop()
            .is_some()
    }

    /// 直接写入一条 userdb 记录（测试/导入路径）。
    pub fn add_raw(&mut self, key: &str, value: &str) -> bool {
        self.insert_raw(key, value, true)
    }

    fn insert_raw(&mut self, key: &str, value: &str, mark_dirty: bool) -> bool {
        let Some((code, text)) = key.split_once('\t') else {
            return false;
        };
        let mut user_value = UserDbValue::default();
        if !user_value.unpack(value) {
            return false;
        }
        let tick = user_value.tick;
        if mark_dirty {
            self.dirty
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(key.to_string());
        }
        let stored_code = code.trim_end();
        let stored_code = stored_code
            .strip_prefix("\u{7f}enc\u{1f}")
            .unwrap_or(stored_code);
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let previous = entries.get(key).cloned();
        self.record_transaction_change(key, previous);
        entries.insert(
            key.to_string(),
            StoredEntry {
                code: stored_code.to_string(),
                text: text.to_string(),
                commits: user_value.commits,
                dee: user_value.dee,
                tick,
            },
        );
        let current = self.tick();
        if tick > current {
            self.set_tick(tick);
        }
        true
    }

    pub fn reload(&mut self) -> bool {
        self.load()
    }

    /// 从 LevelDB userdb 导入，读取 `/tick` 元数据。
    pub fn load_from_leveldb(&mut self, db: &mut crate::user_db::LevelDbUserDb) -> usize {
        if !db.loaded() {
            db.open();
        }
        if let Some(tick) = db
            .meta_fetch("/tick")
            .and_then(|value| value.trim().parse::<u64>().ok())
        {
            self.set_tick(tick.max(self.tick()));
        }
        let mut imported = 0;
        for (key, value) in db.query_all() {
            // 跳过 `\x01` 元数据键。
            if key.starts_with('\u{1}') {
                continue;
            }
            if self.insert_raw(&key, &value, false) {
                imported += 1;
            }
        }
        imported
    }

    /// 同步全部条目到 LevelDB userdb，并写入 `/tick` 元数据。
    /// 取走自上次落盘以来改过的词条（`key -> 打包后的 value`）。
    ///
    /// 供后台写线程使用：主线程只负责取走并投递，不同步等 LevelDB。
    pub fn take_dirty_entries(&self) -> Vec<(String, String)> {
        let keys: Vec<String> = {
            let mut dirty = self
                .dirty
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            std::mem::take(&mut *dirty).into_iter().collect()
        };
        self.packed_for_keys(keys)
    }

    /// 不改动 dirty 集合地读取当前脏词条（后台写线程落盘成功后确认清除）。
    pub fn drain_dirty_entries(&self) -> Vec<(String, String)> {
        let keys: Vec<String> = self
            .dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .cloned()
            .collect();
        self.packed_for_keys(keys)
    }

    fn packed_for_keys(&self, keys: Vec<String>) -> Vec<(String, String)> {
        if keys.is_empty() {
            return Vec::new();
        }
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        keys.into_iter()
            .filter_map(|key| {
                entries.get(&key).map(|entry| {
                    let value = UserDbValue {
                        commits: entry.commits,
                        dee: entry.dee,
                        tick: entry.tick,
                    }
                    .pack();
                    (key, value)
                })
            })
            .collect()
    }

    /// 后台写线程确认落盘成功后清除对应 dirty。
    ///
    /// 只有当前内存值仍等于已落盘值时才清除，避免清除期间新发生的修改。
    pub fn confirm_dirty_entries(&self, persisted: &[(String, String)]) {
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut dirty = self
            .dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for (key, persisted_value) in persisted {
            let current = entries.get(key).map(|entry| {
                UserDbValue {
                    commits: entry.commits,
                    dee: entry.dee,
                    tick: entry.tick,
                }
                .pack()
            });
            if current.as_deref() == Some(persisted_value.as_str()) {
                dirty.remove(key);
            }
        }
    }

    pub fn sync_to_leveldb(&self, db: &mut crate::user_db::LevelDbUserDb) -> bool {
        if !db.loaded() && !db.open() {
            return false;
        }
        let tick = self.tick();
        // 只写自上次落盘以来改过的词条。成功落盘后才清除 dirty；
        // 失败时保留 dirty 以便下次重试。
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let keys: Vec<String> = self
            .dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .cloned()
            .collect();
        let mut persisted = Vec::with_capacity(keys.len());
        for key in keys {
            let Some(entry) = entries.get(&key) else {
                continue;
            };
            let value = UserDbValue {
                commits: entry.commits,
                dee: entry.dee,
                tick: entry.tick,
            }
            .pack();
            persisted.push((key, value));
        }
        drop(entries);
        let mut puts = persisted.clone();
        puts.push(("\u{1}/tick".to_string(), tick.to_string()));
        let ok = db.write_batch(&puts, &[]);
        if ok {
            self.confirm_dirty_entries(&persisted);
        }
        ok
    }

    /// 导出为 `key\tvalue` 文本，一行一条；tick 随 value 保存。
    pub fn export_text(&self) -> String {
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut text = String::new();
        for (key, entry) in entries.iter() {
            text.push_str(key);
            text.push('\t');
            text.push_str(
                &UserDbValue {
                    commits: entry.commits,
                    dee: entry.dee,
                    tick: entry.tick,
                }
                .pack(),
            );
            text.push('\n');
        }
        text
    }

    /// `UserDictManager::Export` 的 TSV 格式：`text\tcode\tcommits`。
    pub fn export_tsv(&self, name: &str) -> String {
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut text = String::from("# Rime user dictionary export\n");
        text.push_str(&format!("#@/db_name\t{name}\n"));
        text.push_str("#@/rime_version\t1.18.0\n");
        text.push_str(&format!("#@/tick\t{}\n", self.tick()));
        for entry in entries.values() {
            if entry.commits < 0 {
                continue;
            }
            text.push_str(&entry.text);
            text.push('\t');
            text.push_str(entry.code.trim_end());
            text.push('\t');
            text.push_str(&entry.commits.to_string());
            text.push('\n');
        }
        text
    }

    /// plain userdb（`.userdb.txt`）格式导出（UniformBackup）。
    pub fn export_plain_tsv(&self, name: &str, user_id: Option<&str>) -> String {
        let mut metadata = BTreeMap::new();
        metadata.insert("/db_name".to_string(), name.to_string());
        metadata.insert("/db_type".to_string(), "userdb".to_string());
        metadata.insert(
            "/rime_version".to_string(),
            crate::user_db::RIME_VERSION.to_string(),
        );
        metadata.insert("/tick".to_string(), self.tick().to_string());
        if let Some(user_id) = user_id {
            metadata.insert("/user_id".to_string(), user_id.to_string());
        }
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let rows: Vec<(String, String)> = entries
            .iter()
            .map(|(key, entry)| {
                (
                    key.clone(),
                    UserDbValue {
                        commits: entry.commits,
                        dee: entry.dee,
                        tick: entry.tick,
                    }
                    .pack(),
                )
            })
            .collect();
        crate::user_db::write_plain_userdb_text(&metadata, &rows)
    }

    /// 导入 plain userdb 并按 `UserDbMerger` 规则合并。
    pub fn import_plain_tsv(&mut self, text: &str) -> usize {
        let (metadata, rows) = crate::user_db::parse_plain_userdb_text(text);
        let their_tick = metadata
            .get("/tick")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let our_tick = self.tick();
        let max_tick = our_tick.max(their_tick);
        let mut imported = 0usize;
        for (key, raw_value) in rows {
            let Some((code, phrase)) = key.split_once('\t') else {
                continue;
            };
            let mut incoming = UserDbValue::new(&raw_value);
            if incoming.tick < their_tick {
                incoming.dee =
                    formula_d(0.0, their_tick as f64, incoming.dee, incoming.tick as f64);
            }
            let mut existing = self
                .entries
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&key)
                .map(|entry| UserDbValue {
                    commits: entry.commits,
                    dee: entry.dee,
                    tick: entry.tick,
                })
                .unwrap_or_default();
            if existing.tick < our_tick {
                existing.dee = formula_d(0.0, our_tick as f64, existing.dee, existing.tick as f64);
            }
            if existing.commits.unsigned_abs() < incoming.commits.unsigned_abs() {
                existing.commits = incoming.commits;
            }
            existing.dee = existing.dee.max(incoming.dee);
            existing.tick = max_tick;
            let stored_code = code
                .trim_end()
                .strip_prefix("\u{7f}enc\u{1f}")
                .unwrap_or(code.trim_end())
                .to_string();
            let phrase = phrase.to_string();
            self.dirty
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(key.clone());
            let mut entries = self
                .entries
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let previous = entries.get(&key).cloned();
            self.record_transaction_change(&key, previous);
            entries.insert(
                key,
                StoredEntry {
                    code: stored_code,
                    text: phrase,
                    commits: existing.commits,
                    dee: existing.dee,
                    tick: existing.tick,
                },
            );
            imported += 1;
        }
        if imported > 0 {
            self.set_tick(max_tick);
        }
        imported
    }

    /// 导入 `UserDictManager::Export` 的 TSV 格式（`词<TAB>码[<TAB>commits]`）。
    ///
    /// 合并口径同参考 `UserDbImporter`：正 `commits` 取较大值与较大 `dee`，
    /// 负 `commits` 作为删除标记保留；元数据行忽略。
    pub fn import_tsv(&mut self, text: &str) -> usize {
        let mut imported = 0;
        for line in text.lines() {
            let line = line.trim_end_matches(['\r', ' ', '\t']);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut columns = line.split('\t');
            let (Some(phrase), Some(code)) = (columns.next(), columns.next()) else {
                continue;
            };
            if phrase.is_empty() || code.is_empty() {
                continue;
            }
            let mut incoming = UserDbValue::default();
            if let Some(weight) = columns.next().filter(|value| !value.is_empty())
                && let Ok(commits) = weight.trim().parse::<i32>()
            {
                incoming.commits = commits;
                incoming.dee = (commits + 1) as f64 / 1e8;
            }
            let key = format!("{} \t{}", code.trim_end(), phrase);
            let mut merged = self
                .entries
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&key)
                .map(|entry| UserDbValue {
                    commits: entry.commits,
                    dee: entry.dee,
                    tick: entry.tick,
                })
                .unwrap_or_default();
            if incoming.commits > 0 {
                merged.commits = merged.commits.max(incoming.commits);
                merged.dee = merged.dee.max(incoming.dee);
            } else if incoming.commits < 0 {
                merged.commits = merged.commits.min(-merged.commits.abs());
            }
            if self.add_raw(&key, &merged.pack()) {
                imported += 1;
            }
        }
        imported
    }

    /// 从 `key\tvalue` 文本导入，返回导入条数。
    pub fn import_text(&mut self, text: &str) -> usize {
        let mut imported = 0;
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.rsplit_once('\t') else {
                continue;
            };
            if self.add_raw(key, value) {
                imported += 1;
            }
        }
        imported
    }

    /// 按输入查询用户词；返回的 weight 为 log 域。
    pub fn lookup_words(&self, input: &str, predictive: bool) -> Vec<DictEntry> {
        if self.disabled() {
            return Vec::new();
        }
        let present_tick = self.tick() + 1;
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // C++ `LazyTableTranslation::FetchUserPhrases` 对编码派生词只做
        // 精确查询（`encoder->LookupPhrases(input, false)`），不会把派生词当
        // 补全候选返回；预测查询（`LookupWords(input, true)`）只扫普通条目。
        const ENTRY_PREFIXES: [&str; 1] = ["\u{7f}enc\u{1f}"];
        let prefixes: &[&str] = if predictive { &[] } else { &ENTRY_PREFIXES };
        let mut collected: Vec<(&String, &StoredEntry, bool)> = Vec::new();
        for prefix in std::iter::once("").chain(prefixes.iter().copied()) {
            let start = format!("{prefix}{input}");
            for (key, entry) in entries.range(start.clone()..) {
                if !key.starts_with(&start) {
                    break;
                }
                collected.push((key, entry, !prefix.is_empty()));
            }
        }
        let mut normal = Vec::new();
        let mut encoded = Vec::new();
        for (key, entry, constructed) in collected {
            if entry.commits < 0 {
                continue;
            }
            let matched = if predictive {
                entry.code.starts_with(input)
            } else {
                entry.code.trim_end() == input
            };
            if !matched {
                continue;
            }
            let _ = key;
            // 保持一致：先按当前 tick 衰减。
            let mut dee = entry.dee;
            if entry.tick < present_tick {
                dee = formula_d(0.0, present_tick as f64, dee, entry.tick as f64);
            }
            if entry.tick != 0 && dee <= DISCARD_THRESHOLD {
                continue;
            }
            let u = entry.commits as f64 / present_tick.max(1) as f64;
            let weight = formula_p(0.0, u, present_tick as f64, dee)
                .max(f64::EPSILON)
                .ln()
                + 1.0;
            let full_code = entry.code.trim_end();
            let remaining = full_code.len().saturating_sub(input.len());
            let candidate = DictEntry {
                text: entry.text.clone(),
                custom_code: full_code.to_string(),
                commit_count: entry.commits,
                weight,
                quality_len: input.len() as f64,
                remaining_code_length: remaining,
                // 未完成条目合成 `~` + 剩余码；构造词条在 C++ 由
                // `TableTranslation::Peek` 的 `is_constructed` 改成 `☯`。
                comment: if constructed {
                    " \u{262f} ".to_string()
                } else if remaining > 0 {
                    format!("~{}", full_code.get(input.len()..).unwrap_or_default())
                } else {
                    String::new()
                },
                constructed,
                ..DictEntry::default()
            };
            if constructed {
                encoded.push(candidate);
            } else {
                normal.push(candidate);
            }
        }
        let by_weight = |a: &DictEntry, b: &DictEntry| {
            b.weight
                .partial_cmp(&a.weight)
                .unwrap_or(std::cmp::Ordering::Equal)
        };
        normal.sort_by(by_weight);
        encoded.sort_by(by_weight);
        normal.extend(encoded);
        normal
    }

    /// 对齐 C++ `UserDictionary::LookupWords`（`lua Memory:user_lookup` /
    /// `UserDictionary:lookup_words` 的数据源）：按 DB 键前缀扫描，`is_exact_match`
    /// 看 `key[len] == ' '`，非预测遇非精确即停；`limit` 仅限制非精确条目数
    /// （0 不限）；精确前缀段按权重降序稳定排序；`custom_code` 保留键里的尾空格。
    pub fn lookup_words_cpp(&self, input: &str, predictive: bool, limit: usize) -> Vec<DictEntry> {
        if self.disabled() {
            return Vec::new();
        }
        let present_tick = self.tick() + 1;
        let len = input.len();
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut result = Vec::new();
        let mut count = 0usize;
        let mut exact_match_count = 0usize;
        for (key, stored) in entries.range(input.to_string()..) {
            if !key.starts_with(input) {
                break;
            }
            let is_exact_match = len < key.len() && key.as_bytes()[len] == b' ';
            if !is_exact_match && !predictive {
                break;
            }
            let Some(separator) = key.find('\t') else {
                continue;
            };
            let mut value = UserDbValue {
                commits: stored.commits,
                dee: stored.dee,
                tick: stored.tick,
            };
            if value.commits < 0 {
                continue;
            }
            if value.tick < present_tick {
                value.dee = formula_d(0.0, present_tick as f64, value.dee, value.tick as f64);
            }
            if value.tick != 0 && value.dee <= DISCARD_THRESHOLD {
                continue;
            }
            let u = value.commits as f64 / present_tick.max(1) as f64;
            let weight = formula_p(0.0, u, present_tick as f64, value.dee)
                .max(f64::EPSILON)
                .ln()
                + 1.0;
            let full_code = &key[..separator];
            let trimmed = full_code.trim_end();
            let mut entry = DictEntry {
                text: key[separator + 1..].to_string(),
                commit_count: value.commits,
                weight,
                quality_len: len as f64,
                custom_code: full_code.to_string(),
                ..DictEntry::default()
            };
            if trimmed.len() > len {
                entry.comment = format!("~{}", trimmed.get(len..).unwrap_or_default());
                entry.remaining_code_length = trimmed.len() - len;
            }
            result.push(entry);
            count += 1;
            if is_exact_match {
                exact_match_count += 1;
            } else if limit != 0 && count >= limit {
                break;
            }
        }
        if exact_match_count > 0 {
            result[..exact_match_count].sort_by(|a, b| {
                b.weight
                    .partial_cmp(&a.weight)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        result
    }
}

/// 音节图查询命中的用户词条。
#[derive(Clone, Debug)]
pub struct UserPhraseMatch {
    pub text: String,
    /// 去掉尾部空格的存储编码（如 `nihao` / `ni hao`），用作候选 `code`。
    pub code: String,
    /// 在输入中的匹配终点（字节位置）。
    pub end_pos: usize,
    /// 权重（log 域，含拼写 credibility）。
    pub weight: f64,
    /// 全拼覆盖长度积分（由 normal spelling 累加）。
    pub quality_len: f64,
    /// 预测匹配：只匹配了词条编码的前若干音节。
    pub predictive: bool,
    /// 原始 preedit（音节切片按分隔符拼接，未套 `preedit_format`）。
    pub preedit_raw: String,
    /// 匹配路径上的音节 id（供候选结构化 `code` 与音节 spans 使用）。
    pub code_ids: Vec<i32>,
    /// 匹配路径的音节边界顶点（供 Phrase 候选 spans 使用）。
    pub vertices: Vec<usize>,
}

impl UserDictionary {
    /// 音节图查询用户词。
    ///
    /// 返回 `end_pos -> 条目`，每组按权重降序；`predict_from_depth != 0` 时把
    /// 精确匹配条目旋转到组首。
    pub fn lookup_phrases(
        &self,
        graph: &engine::syllable::SyllableGraph,
        input: &str,
        start_pos: usize,
        depth_limit: usize,
        predict_from_depth: usize,
        delimiters: &str,
    ) -> BTreeMap<usize, Vec<UserPhraseMatch>> {
        self.lookup_phrases_with_options(
            graph,
            input,
            start_pos,
            depth_limit,
            predict_from_depth,
            0.0,
            0,
            delimiters,
        )
    }

    /// 完整查询选项：`initial_credibility` 叠加到所有命中权重，
    /// `min_end_pos` 只收终点不小于该值的桶（0 为不限）。
    #[allow(clippy::too_many_arguments)]
    pub fn lookup_phrases_with_options(
        &self,
        graph: &engine::syllable::SyllableGraph,
        input: &str,
        start_pos: usize,
        depth_limit: usize,
        predict_from_depth: usize,
        initial_credibility: f64,
        min_end_pos: usize,
        delimiters: &str,
    ) -> BTreeMap<usize, Vec<UserPhraseMatch>> {
        self.lookup_phrases_with_key_prefix(
            graph,
            input,
            start_pos,
            depth_limit,
            predict_from_depth,
            initial_credibility,
            min_end_pos,
            delimiters,
            "",
        )
    }

    /// 查询 UnityTableEncoder 写入的 `\x7fenc\x1f` 前缀派生词。
    #[allow(clippy::too_many_arguments)]
    pub fn lookup_encoded_phrases(
        &self,
        graph: &engine::syllable::SyllableGraph,
        input: &str,
        start_pos: usize,
        depth_limit: usize,
        predict_from_depth: usize,
        delimiters: &str,
    ) -> BTreeMap<usize, Vec<UserPhraseMatch>> {
        self.lookup_phrases_with_key_prefix(
            graph,
            input,
            start_pos,
            depth_limit,
            predict_from_depth,
            0.0,
            0,
            delimiters,
            "\u{7f}enc\u{1f}",
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn lookup_phrases_with_key_prefix(
        &self,
        graph: &engine::syllable::SyllableGraph,
        input: &str,
        start_pos: usize,
        depth_limit: usize,
        predict_from_depth: usize,
        initial_credibility: f64,
        min_end_pos: usize,
        delimiters: &str,
        key_prefix: &str,
    ) -> BTreeMap<usize, Vec<UserPhraseMatch>> {
        let mut result: BTreeMap<usize, Vec<UserPhraseMatch>> = BTreeMap::new();
        if self.disabled() || start_pos >= graph.interpreted_length {
            return result;
        }
        let present_tick = self.tick() + 1;
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let syllabary = self
            .syllabary
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(syllabary) = syllabary.as_ref() else {
            return result;
        };
        let mut prefix = key_prefix.to_string();
        let mut spans: Vec<(usize, usize)> = Vec::new();
        let mut code_ids: Vec<i32> = Vec::new();
        Self::lookup_phrases_dfs(
            &entries,
            syllabary,
            graph,
            input,
            start_pos,
            0,
            depth_limit,
            predict_from_depth,
            min_end_pos,
            present_tick,
            delimiters,
            &mut prefix,
            &mut spans,
            &mut code_ids,
            initial_credibility,
            0.0,
            &mut result,
        );
        for list in result.values_mut() {
            list.sort_by(|a, b| {
                b.weight
                    .partial_cmp(&a.weight)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            if predict_from_depth != 0
                && list.first().is_some_and(|entry| entry.predictive)
                && let Some(index) = list.iter().position(|entry| !entry.predictive)
            {
                let exact = list.remove(index);
                list.insert(0, exact);
            }
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn lookup_phrases_dfs(
        entries: &BTreeMap<String, StoredEntry>,
        syllabary: &[String],
        graph: &engine::syllable::SyllableGraph,
        input: &str,
        pos: usize,
        depth: usize,
        depth_limit: usize,
        predict_from_depth: usize,
        min_end_pos: usize,
        present_tick: u64,
        delimiters: &str,
        prefix: &mut String,
        spans: &mut Vec<(usize, usize)>,
        code_ids: &mut Vec<i32>,
        credibility: f64,
        quality_len: f64,
        result: &mut BTreeMap<usize, Vec<UserPhraseMatch>>,
    ) {
        use engine::syllable::SpellingType;
        let Some(index) = graph.indices.get(&pos) else {
            return;
        };
        for (syllable_id, props_list) in index {
            let Some(syllable) = syllabary.get(*syllable_id as usize) else {
                continue;
            };
            if syllable.is_empty() {
                continue;
            }
            let old_len = prefix.len();
            prefix.push_str(syllable);
            prefix.push(' ');
            code_ids.push(*syllable_id);
            for (i, props) in props_list.iter().enumerate() {
                if i > 0 && props.spelling_type >= SpellingType::Abbreviation {
                    continue;
                }
                let end_pos = props.end_pos;
                if end_pos <= pos {
                    continue;
                }
                let next_credibility = credibility + props.credibility;
                let next_quality_len = quality_len
                    + if props.spelling_type == SpellingType::NormalSpelling {
                        (end_pos - pos) as f64
                    } else {
                        0.0
                    };
                spans.push((pos, end_pos));
                let preedit = join_preedit(input, spans, delimiters);
                let vertices: Vec<usize> = spans
                    .first()
                    .map(|&(start, _)| {
                        std::iter::once(start)
                            .chain(spans.iter().map(|&(_, end)| end))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut exact = Vec::new();
                let mut longer = Vec::new();
                for (key, stored) in entries.range(prefix.clone()..) {
                    if !key.starts_with(prefix.as_str()) {
                        break;
                    }
                    let code_part = key.split_once('\t').map_or(key.as_str(), |(code, _)| code);
                    if code_part == prefix.as_str() {
                        exact.push(stored);
                    } else {
                        longer.push(stored);
                    }
                }
                for stored in exact {
                    if min_end_pos != 0 && end_pos < min_end_pos {
                        continue;
                    }
                    if let Some(matched) = recruit_phrase(
                        stored,
                        present_tick,
                        next_credibility,
                        next_quality_len,
                        end_pos,
                        false,
                        preedit.clone(),
                        code_ids.clone(),
                        vertices.clone(),
                    ) {
                        result.entry(end_pos).or_default().push(matched);
                    }
                }
                let new_depth = depth + 1;
                if !longer.is_empty() {
                    let has_next = graph.indices.contains_key(&end_pos);
                    if has_next {
                        if depth_limit == 0 || new_depth < depth_limit {
                            Self::lookup_phrases_dfs(
                                entries,
                                syllabary,
                                graph,
                                input,
                                end_pos,
                                new_depth,
                                depth_limit,
                                predict_from_depth,
                                min_end_pos,
                                present_tick,
                                delimiters,
                                prefix,
                                spans,
                                code_ids,
                                next_credibility,
                                next_quality_len,
                                result,
                            );
                        }
                    } else if predict_from_depth != 0
                        && new_depth >= predict_from_depth
                        && (min_end_pos == 0 || end_pos >= min_end_pos)
                    {
                        for stored in longer {
                            if let Some(matched) = recruit_phrase(
                                stored,
                                present_tick,
                                next_credibility,
                                next_quality_len,
                                end_pos,
                                true,
                                preedit.clone(),
                                code_ids.clone(),
                                vertices.clone(),
                            ) {
                                result.entry(end_pos).or_default().push(matched);
                            }
                        }
                    }
                }
                spans.pop();
            }
            prefix.truncate(old_len);
            code_ids.pop();
        }
    }
}

fn join_preedit(input: &str, spans: &[(usize, usize)], delimiters: &str) -> String {
    let mut out = String::new();
    let separator = delimiters.chars().next().unwrap_or(' ');
    for &(start, end) in spans {
        if !out.is_empty()
            && !out
                .chars()
                .last()
                .is_some_and(|last| delimiters.contains(last))
        {
            out.push(separator);
        }
        if let Some(slice) = input.get(start..end) {
            out.push_str(slice);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn recruit_phrase(
    stored: &StoredEntry,
    present_tick: u64,
    credibility: f64,
    quality_len: f64,
    end_pos: usize,
    predictive: bool,
    preedit_raw: String,
    code_ids: Vec<i32>,
    vertices: Vec<usize>,
) -> Option<UserPhraseMatch> {
    if stored.commits < 0 {
        return None;
    }
    let mut dee = stored.dee;
    if stored.tick < present_tick {
        dee = formula_d(0.0, present_tick as f64, dee, stored.tick as f64);
    }
    if stored.tick != 0 && dee <= DISCARD_THRESHOLD {
        return None;
    }
    let u = stored.commits as f64 / present_tick.max(1) as f64;
    let weight = formula_p(0.0, u, present_tick as f64, dee)
        .max(f64::EPSILON)
        .ln()
        + credibility;
    Some(UserPhraseMatch {
        text: stored.text.clone(),
        code: stored.code.clone(),
        end_pos,
        weight,
        quality_len,
        predictive,
        preedit_raw,
        code_ids,
        vertices,
    })
}

impl UserDictionary {
    fn translate_code(&self, code: &[i32]) -> Option<String> {
        let syllabary = self
            .syllabary
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let syllabary = syllabary.as_ref()?;
        let mut result = String::new();
        for id in code {
            if *id < 0 {
                return None;
            }
            let syllable = syllabary.get(*id as usize)?;
            if syllable.is_empty() {
                return None;
            }
            result.push_str(syllable);
            result.push(' ');
        }
        Some(result)
    }

    /// 计算 `UpdateEntry` 将写入的完整内存/LevelDB 键（`code\ttext`）。
    pub fn raw_key(&self, entry: &DictEntry) -> Option<String> {
        let mut code_str = entry.custom_code.clone();
        if code_str.is_empty() {
            code_str = self.translate_code(&entry.code)?;
        } else if !code_str.ends_with(' ') {
            code_str.push(' ');
        }
        Some(format!("{code_str}\t{}", entry.text))
    }

    /// 读取当前内存条目的打包值（回滚后用于恢复 LevelDB）。
    pub fn packed_entry(&self, key: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(key)
            .map(|entry| {
                UserDbValue {
                    commits: entry.commits,
                    dee: entry.dee,
                    tick: entry.tick,
                }
                .pack()
            })
    }

    /// 更新用户词；`commits` >0 上屏，0 仅衰减，<0 删除。
    pub fn update_entry(&mut self, entry: &DictEntry, commits: i32) -> bool {
        self.update_entry_with_prefix(entry, commits, "")
    }

    pub fn update_entry_with_prefix(
        &mut self,
        entry: &DictEntry,
        commits: i32,
        new_entry_prefix: &str,
    ) -> bool {
        if self.readonly() || self.disabled() {
            return false;
        }
        let mut code_str = entry.custom_code.clone();
        if code_str.is_empty() {
            let Some(translated) = self.translate_code(&entry.code) else {
                return false;
            };
            code_str = translated;
        } else if !code_str.ends_with(' ') {
            code_str.push(' ');
        }
        let mut key = format!("{code_str}\t{}", entry.text);
        let (existed, mut value) = {
            let entries = self
                .entries
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match entries.get(&key) {
                Some(entry) => (
                    true,
                    UserDbValue {
                        commits: entry.commits,
                        dee: entry.dee,
                        tick: entry.tick,
                    },
                ),
                None => (false, UserDbValue::default()),
            }
        };
        if existed && value.tick > self.tick() {
            value.tick = self.tick();
        } else if !existed && !new_entry_prefix.is_empty() {
            key.insert_str(0, new_entry_prefix);
        }
        let previous_tick = self.tick();
        let tick = previous_tick + 1;
        self.set_tick(tick);
        if commits > 0 {
            if value.commits < 0 {
                value.commits = -value.commits;
            }
            value.commits += commits;
            value.dee = formula_d(commits as f64, tick as f64, value.dee, value.tick as f64);
        } else if commits == 0 {
            value.dee = formula_d(0.1, tick as f64, value.dee, value.tick as f64);
        } else {
            value.commits = (-value.commits).min(-1);
            value.dee = formula_d(0.0, tick as f64, value.dee, value.tick as f64);
        }
        value.tick = tick;
        let stored = StoredEntry {
            code: code_str,
            text: entry.text.clone(),
            commits: value.commits,
            dee: value.dee,
            tick: value.tick,
        };
        self.dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(key.clone());
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let previous = entries.get(&key).cloned();
        self.record_transaction_change(&key, previous);
        entries.insert(key, stored);
        // 保留 previous_tick 的语义：在写库失败时回滚 tick；内存后端
        // 没有写失败路径，因此这里不回滚。
        let _ = previous_tick;
        true
    }
}

impl UserDictionary {
    /// `key` 形如 `"code \ttext"`；`value` 是 `c= d= t=`。
    pub fn create_dict_entry(
        key: &str,
        value: &str,
        present_tick: u64,
        credibility: f64,
        quality_len: f64,
        full_code: Option<&mut String>,
    ) -> Option<DictEntry> {
        let separator = key.find('\t')?;
        let mut user_value = UserDbValue::default();
        if !user_value.unpack(value) {
            return None;
        }
        if user_value.commits < 0 {
            return None;
        }
        if user_value.tick < present_tick {
            user_value.dee = formula_d(
                0.0,
                present_tick as f64,
                user_value.dee,
                user_value.tick as f64,
            );
        }
        // tick==0 是 table/stabledb 短语，不参与用户历史衰减。
        if user_value.tick != 0 && user_value.dee <= DISCARD_THRESHOLD {
            return None;
        }
        let u = user_value.commits as f64 / present_tick.max(1) as f64;
        let weight = formula_p(0.0, u, present_tick as f64, user_value.dee)
            .max(f64::EPSILON)
            .ln()
            + credibility;
        if let Some(full_code) = full_code {
            *full_code = key[..separator].to_string();
        }
        Some(DictEntry {
            text: key[separator + 1..].to_string(),
            commit_count: user_value.commits,
            weight,
            quality_len,
            ..DictEntry::default()
        })
    }
}
