//! C++ `Switcher`（热键唤出的方案选单）的 Rust 实现。
//!
//! Switcher 是挂在引擎最前面的处理器 + 独立子引擎：有自己的 `Context`
//! （0..0 提示段 + 菜单）与默认 Schema（`default.yaml` 的 `switcher:` 段
//! 配置），激活期间 `Session::active_context()` 指向它。菜单由
//! `schema_list`（当前方案置首、`case` 条件、按 `schema_access_time` 倒序）
//! 与 `switches`（toggle/radio/折叠摘要）按 C++ `Compare` 规则交错拼成。

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use config::{Config, ConfigItem, ConfigMap};
use engine::candidate::{CandidatePtr, ShadowCandidate, SimpleCandidate};
use engine::context::Context;
use engine::key_event::KeyEvent;

use crate::*;

const K_SPACE: u32 = 0x20;
const K_RETURN: u32 = 0xff0d;
const K_ESCAPE: u32 = 0xff1b;
const K_HOME: u32 = 0xff50;
const K_UP: u32 = 0xff52;
const K_DOWN: u32 = 0xff54;
const K_PRIOR: u32 = 0xff55;
const K_NEXT: u32 = 0xff56;
const K_END: u32 = 0xff57;
const K_KP_HOME: u32 = 0xff95;
const K_KP_UP: u32 = 0xff97;
const K_KP_DOWN: u32 = 0xff99;
const K_KP_PRIOR: u32 = 0xff9a;
const K_KP_NEXT: u32 = 0xff9b;
const K_KP_END: u32 = 0xff9c;
const K_KP_0: u32 = 0xffb0;
const K_KP_9: u32 = 0xffb9;

const RIGHT_ARROW: &str = "→ ";
const RADIO_SELECTED: &str = " ✓";

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// `default.yaml` 顶层 `switcher:` 段的设置（C++ `Switcher::LoadSettings`）。
#[derive(Clone)]
pub struct SwitcherSettings {
    pub caption: String,
    pub hotkeys: Vec<KeyEvent>,
    pub save_options: BTreeSet<String>,
    pub fold_options: bool,
    pub fix_schema_list_order: bool,
    pub option_list_prefix: String,
    pub option_list_suffix: String,
    pub option_list_separator: String,
    pub abbreviate_options: bool,
    /// 默认 Schema（`.default`）的 `menu/page_size`（缺省 5）。
    pub page_size: usize,
    /// `menu/page_down_cycle`：末页再 Page_Down 时回到页首。
    pub page_down_cycle: bool,
    /// `menu/alternative_select_keys`：非空时替代数字选词键。
    pub alternative_select_keys: String,
}

impl Default for SwitcherSettings {
    fn default() -> Self {
        Self {
            caption: ":-)".to_string(),
            hotkeys: Vec::new(),
            save_options: BTreeSet::new(),
            fold_options: false,
            fix_schema_list_order: false,
            option_list_prefix: String::new(),
            option_list_suffix: String::new(),
            option_list_separator: " ".to_string(),
            abbreviate_options: false,
            page_size: 5,
            page_down_cycle: false,
            alternative_select_keys: String::new(),
        }
    }
}

impl SwitcherSettings {
    pub fn from_default_config(config: &Config) -> Self {
        let mut settings = Self::default();
        if let Some(caption) = config.get_string("switcher/caption")
            && !caption.is_empty()
        {
            settings.caption = caption;
        }
        if let Some(list) = config.get_list("switcher/hotkeys") {
            for item in list.iter() {
                let Some(repr) = item.as_value().map(|value| value.to_string_value()) else {
                    continue;
                };
                let mut key = KeyEvent::new(0, 0);
                if key.parse(&repr) {
                    settings.hotkeys.push(key);
                }
            }
        }
        if let Some(list) = config.get_list("switcher/save_options") {
            for item in list.iter() {
                if let Some(name) = item.as_value().map(|value| value.to_string_value()) {
                    settings.save_options.insert(name);
                }
            }
        }
        settings.fold_options = config.get_bool("switcher/fold_options").unwrap_or(false);
        settings.fix_schema_list_order = config
            .get_bool("switcher/fix_schema_list_order")
            .unwrap_or(false);
        if let Some(value) = config.get_string("switcher/option_list_prefix") {
            settings.option_list_prefix = value;
        }
        if let Some(value) = config.get_string("switcher/option_list_suffix") {
            settings.option_list_suffix = value;
        }
        if let Some(value) = config.get_string("switcher/option_list_separator") {
            settings.option_list_separator = value;
        }
        settings.abbreviate_options = config
            .get_bool("switcher/abbreviate_options")
            .unwrap_or(false);
        settings.page_size = config.get_int("menu/page_size").unwrap_or(5).max(1) as usize;
        settings.page_down_cycle = config.get_bool("menu/page_down_cycle").unwrap_or(false);
        settings.alternative_select_keys = config
            .get_string("menu/alternative_select_keys")
            .unwrap_or_default();
        settings
    }
}

/// 选中候选后要执行的命令（C++ `SwitcherCommand::Apply` 的四种分支）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitcherAction {
    /// 切换方案（`SchemaSelection::Apply`）。
    Schema(String),
    /// toggle 开关（`Switch::Apply`）。
    Option { name: String, target: bool },
    /// radio 单选组（`RadioOption::Apply` → `RadioGroup::SelectOption`）。
    Radio {
        options: Vec<String>,
        selected: String,
    },
    /// 展开折叠的开关摘要（`FoldedOptions::Apply`）。
    Unfold,
}

/// Switcher 状态：独立 Context + 设置 + 与菜单下标对齐的动作表。
pub struct Switcher {
    pub active: bool,
    pub context: Context,
    pub settings: SwitcherSettings,
    pub actions: Vec<SwitcherAction>,
}

impl Default for Switcher {
    fn default() -> Self {
        let mut context = Context::new();
        // C++ `Switcher::Switcher`：`context_->set_option("dumb", true)`，
        // 选单阶段不提交任何内容。
        context.set_option("dumb", true);
        Self {
            active: false,
            context,
            settings: SwitcherSettings::default(),
            actions: Vec::new(),
        }
    }
}

/// `schema_list` 条目（支持 map 形态 `{schema, case}`，`case` 条件全部为真才显示）。
fn schema_entries_from_default(config: &Config, dir: &Path) -> Vec<(String, String)> {
    let Some(list) = config.get_list("schema_list") else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in list.iter() {
        let id = if let Some(value) = item.as_value() {
            value.to_string_value()
        } else if let Some(map) = item.as_map() {
            let Some(id) = map.get_value("schema").map(|value| value.to_string_value()) else {
                continue;
            };
            let conditions_met =
                map.get("case")
                    .and_then(ConfigItem::as_list)
                    .is_none_or(|conditions| {
                        conditions.iter().all(|condition| {
                            condition
                                .as_value()
                                .map(|value| value.to_string_value())
                                .is_some_and(|name| config.get_bool(&name).unwrap_or(false))
                        })
                    });
            if !conditions_met {
                continue;
            }
            id
        } else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        let name = Config::load_from_file(dir.join(format!("{id}.schema.yaml")))
            .ok()
            .and_then(|schema| schema.get_string("schema/name"))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| id.clone());
        entries.push((id, name));
    }
    entries
}

/// 方案 `switches[]` 的一项（C++ `Switches::SwitchOption` 的简化模型）。
enum SwitchDef {
    Toggle {
        name: String,
        states: Vec<String>,
        abbrev: Vec<String>,
    },
    Radio {
        options: Vec<String>,
        states: Vec<String>,
        abbrev: Vec<String>,
    },
}

impl SwitchDef {
    fn states(&self) -> (&[String], &[String]) {
        match self {
            Self::Toggle { states, abbrev, .. } | Self::Radio { states, abbrev, .. } => {
                (states, abbrev)
            }
        }
    }
}

fn string_list(map: &ConfigMap, key: &str) -> Vec<String> {
    map.get(key)
        .and_then(ConfigItem::as_list)
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_switches(config: &Config) -> Vec<SwitchDef> {
    let Some(list) = config.get_list("switches") else {
        return Vec::new();
    };
    let mut switches = Vec::new();
    for item in list.iter() {
        let Some(map) = item.as_map() else {
            continue;
        };
        let states = string_list(map, "states");
        let abbrev = string_list(map, "abbrev");
        if let Some(name) = map.get_value("name").map(|value| value.to_string_value()) {
            switches.push(SwitchDef::Toggle {
                name,
                states,
                abbrev,
            });
        } else if let Some(options) = map.get("options").and_then(ConfigItem::as_list) {
            let options: Vec<String> = options
                .iter()
                .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                .collect();
            if !options.is_empty() {
                switches.push(SwitchDef::Radio {
                    options,
                    states,
                    abbrev,
                });
            }
        }
    }
    switches
}

/// C++ `Switches::GetStateLabel`：越界/缺标签返回 `None`；abbreviated 时优先
/// `abbrev`，否则取 `states` 的首个 UTF-8 字符。
fn state_label(
    states: &[String],
    abbrev: &[String],
    state_index: usize,
    abbreviated: bool,
) -> Option<String> {
    let state = states.get(state_index)?;
    if abbreviated {
        if let Some(short) = abbrev.get(state_index) {
            return Some(short.clone());
        }
        return state.chars().next().map(|ch| ch.to_string());
    }
    if state.is_empty() {
        return None;
    }
    Some(state.clone())
}

fn has_state_label(states: &[String], state_index: usize) -> bool {
    states
        .get(state_index)
        .is_some_and(|label| !label.is_empty())
}

impl Session {
    /// 绑定数据目录：读取 `user.yaml`、`default.yaml` 的 Switcher 设置与
    /// `schema_list` 条目。
    pub(crate) fn bind_switcher_data_dir(&mut self, dir: &Path) {
        self.user_config.bind_dir(dir);
        let default_config = Config::load_from_file(dir.join("default.yaml")).unwrap_or_default();
        self.switcher.settings = SwitcherSettings::from_default_config(&default_config);
        self.switcher_schema_entries = schema_entries_from_default(&default_config, dir);
    }

    /// C++ `Switcher::RestoreSavedOptions`：引擎创建时把 `var/option/*` 中
    /// `save_options` 列出的开关读回上下文（只读不写）。
    pub(crate) fn restore_saved_options(&mut self) {
        let names: Vec<String> = self
            .switcher
            .settings
            .save_options
            .iter()
            .cloned()
            .collect();
        for name in names {
            if let Some(value) = self.user_config.get_bool(&format!("var/option/{name}")) {
                self.engine.context_mut().set_option(&name, value);
            }
        }
    }

    /// C++ `Switcher::CreateSchema`：`.default` 引擎按 `user.yaml` 的
    /// `var/previously_selected_schema` 选回上次方案；缺失/不在列表或
    /// `fix_schema_list_order` 开启时回退 schema_list 首项。
    pub(crate) fn create_default_schema_id(&self) -> Option<String> {
        let previous = if self.switcher.settings.fix_schema_list_order {
            None
        } else {
            self.user_config
                .get_string("var/previously_selected_schema")
                .filter(|id| !id.is_empty())
        };
        if let Some(previous) = previous
            && self
                .switcher_schema_entries
                .iter()
                .any(|(id, _)| *id == previous)
        {
            return Some(previous);
        }
        self.switcher_schema_entries
            .first()
            .map(|(id, _)| id.clone())
    }

    /// 激活 Switcher（C++ `Switcher::Activate`）。
    fn switcher_activate(&mut self) {
        let fold_options = self.switcher.settings.fold_options;
        self.switcher
            .context
            .set_option_without_refresh("_fold_options", fold_options);
        self.page_no = 0;
        self.switcher_refresh();
        self.switcher.active = true;
    }

    /// 退出激活态并清空自身 context（C++ `Deactivate` / `DeactivateAndApply` 的前半）。
    fn switcher_leave(&mut self) {
        self.switcher.active = false;
        self.switcher.context.clear();
        self.switcher.actions.clear();
    }

    /// 重建 Switcher 菜单（C++ `Switcher::RefreshMenu` + 两个翻译器与
    /// `SchemaListTranslation::Compare` 的交错顺序）。
    fn switcher_refresh(&mut self) {
        let fix_order = self.switcher.settings.fix_schema_list_order;
        let current_id = self.schema_id.clone();
        let now = now_seconds();

        // 1) 方案列表：当前方案置首（quality 0），其余按访问时间倒序。
        let current_name = self
            .engine
            .schema()
            .config()
            .get_string("schema/name")
            .filter(|name| !name.is_empty())
            .or_else(|| {
                self.switcher_schema_entries
                    .iter()
                    .find(|(id, _)| *id == current_id)
                    .map(|(_, name)| name.clone())
            })
            .unwrap_or_else(|| current_id.clone());
        let mut rest: Vec<(String, String, f64)> = Vec::new();
        for (id, name) in self.switcher_schema_entries.clone() {
            if id == current_id {
                continue;
            }
            let quality = self
                .user_config
                .get_int(&format!("var/schema_access_time/{id}"))
                .filter(|timestamp| *timestamp <= now)
                .map(|timestamp| timestamp as f64)
                .unwrap_or(0.0);
            rest.push((id, name, quality));
        }
        if !fix_order {
            // 同 C++ `stable_sort(quality 降序)`。
            rest.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        }
        let mut schema_cands: Vec<(CandidatePtr, SwitcherAction)> = Vec::new();
        schema_cands.push((
            Arc::new(SimpleCandidate::new("schema", 0, 0, current_name)),
            SwitcherAction::Schema(current_id.clone()),
        ));
        for (id, name, quality) in rest {
            schema_cands.push((
                Arc::new(SimpleCandidate::new("schema", 0, 0, name).with_quality(quality)),
                SwitcherAction::Schema(id),
            ));
        }

        // 2) 开关：radio 组先按当前选项归一（可能触发 attached engine 的
        //    option 通知与 `var/option/*` 持久化，同 C++ `SelectOption`）。
        let config = self.engine.schema().config().clone();
        let switches = parse_switches(&config);
        let save_options = self.switcher.settings.save_options.clone();
        for switch in &switches {
            if let SwitchDef::Radio { options, .. } = switch {
                let selected = options
                    .iter()
                    .find(|option| self.engine.context().get_option(option))
                    .cloned()
                    .or_else(|| options.first().cloned())
                    .unwrap_or_default();
                for option in options {
                    let want = *option == selected;
                    if self.engine.context().get_option(option) != want {
                        self.engine.context_mut().set_option(option, want);
                        if save_options.contains(option) {
                            self.user_config
                                .set_bool(&format!("var/option/{option}"), want);
                            self.user_config.save();
                        }
                    }
                }
            }
        }
        let mut switch_cands: Vec<(CandidatePtr, SwitcherAction)> = Vec::new();
        for switch in &switches {
            let (states, abbrev) = switch.states();
            if !has_state_label(states, 0) {
                continue;
            }
            match switch {
                SwitchDef::Toggle { name, .. } => {
                    let current = self.engine.context().get_option(name);
                    let text = state_label(states, abbrev, usize::from(current), false)
                        .unwrap_or_default();
                    let next_text = state_label(states, abbrev, usize::from(!current), false)
                        .unwrap_or_default();
                    let comment = format!("{RIGHT_ARROW}{next_text}");
                    switch_cands.push((
                        Arc::new(
                            SimpleCandidate::new("switch", 0, 0, text)
                                .with_code(name.clone())
                                .with_comment(comment),
                        ),
                        SwitcherAction::Option {
                            name: name.clone(),
                            target: !current,
                        },
                    ));
                }
                SwitchDef::Radio { options, .. } => {
                    let selected = options
                        .iter()
                        .find(|option| self.engine.context().get_option(option))
                        .cloned()
                        .or_else(|| options.first().cloned())
                        .unwrap_or_default();
                    for (index, option) in options.iter().enumerate() {
                        let text = state_label(states, abbrev, index, false).unwrap_or_default();
                        let comment = if *option == selected {
                            RADIO_SELECTED
                        } else {
                            ""
                        };
                        switch_cands.push((
                            Arc::new(
                                SimpleCandidate::new("switch", 0, 0, text)
                                    .with_code(option.clone())
                                    .with_comment(comment),
                            ),
                            SwitcherAction::Radio {
                                options: options.clone(),
                                selected: option.clone(),
                            },
                        ));
                    }
                }
            }
        }

        // 3) 折叠：`_fold_options` 打开且摘要标签多于一个时，替换为单个
        //    `unfold` 候选（C++ `FoldedOptions`）。
        let mut folded: Option<CandidatePtr> = None;
        if self.switcher.context.get_option("_fold_options") {
            let abbreviated = self.switcher.settings.abbreviate_options;
            let mut labels: Vec<String> = Vec::new();
            for switch in &switches {
                let (states, abbrev) = switch.states();
                match switch {
                    SwitchDef::Toggle { name, .. } => {
                        let current = self.engine.context().get_option(name);
                        if has_state_label(states, usize::from(current))
                            && let Some(label) =
                                state_label(states, abbrev, usize::from(current), abbreviated)
                        {
                            labels.push(label);
                        }
                    }
                    SwitchDef::Radio { options, .. } => {
                        for (index, option) in options.iter().enumerate() {
                            if self.engine.context().get_option(option)
                                && has_state_label(states, index)
                                && let Some(label) = state_label(states, abbrev, index, abbreviated)
                            {
                                labels.push(label);
                            }
                        }
                    }
                }
            }
            if labels.len() > 1 {
                let text = format!(
                    "{}{}{}",
                    self.switcher.settings.option_list_prefix,
                    labels.join(&self.switcher.settings.option_list_separator),
                    self.switcher.settings.option_list_suffix
                );
                folded = Some(Arc::new(SimpleCandidate::new("unfold", 0, 0, text)));
            }
        }

        // 4) 交错：当前方案置首；开关紧跟其后；折叠态下首项包成 SchemaAction
        //    （type 变 `unfold`，命令仍是方案选择），第二项是折叠摘要。
        let mut candidates: Vec<CandidatePtr> = Vec::with_capacity(schema_cands.len() + 2);
        let mut actions: Vec<SwitcherAction> = Vec::with_capacity(schema_cands.len() + 2);
        if let Some(fold) = folded {
            let Some((first, _first_action)) = schema_cands.first().cloned() else {
                return;
            };
            // C++ `SchemaAction`：折叠态首项显示当前方案名（type 变 `unfold`），
            // 命令仍是折叠候选的 `unfold`（选中展开开关而非切方案）。
            candidates.push(Arc::new(ShadowCandidate::new(first, "unfold")));
            actions.push(SwitcherAction::Unfold);
            candidates.push(fold);
            actions.push(SwitcherAction::Unfold);
            for (candidate, action) in schema_cands.into_iter().skip(1) {
                candidates.push(candidate);
                actions.push(action);
            }
        } else {
            let mut schema_iter = schema_cands.into_iter();
            if let Some((first, first_action)) = schema_iter.next() {
                candidates.push(first);
                actions.push(first_action);
            }
            for (candidate, action) in switch_cands {
                candidates.push(candidate);
                actions.push(action);
            }
            for (candidate, action) in schema_iter {
                candidates.push(candidate);
                actions.push(action);
            }
        }
        if self.switcher.context.composition().is_empty() {
            let caption = self.switcher.settings.caption.clone();
            self.switcher
                .context
                .set_switcher_prompt(&caption, candidates);
        } else {
            self.switcher.context.replace_switcher_menu(candidates);
        }
        let page_size = self.switcher.settings.page_size.max(1);
        if let Some(menu) = self.switcher.context.menu_mut() {
            menu.prepare(page_size);
        }
        self.switcher.actions = actions;
    }

    /// C++ `Switcher::HighlightNextSchema`：跳到下一个 type 为 `schema` 的候选
    /// （循环回头），打 `paging` 标签。
    fn switcher_highlight_next_schema(&mut self) {
        let count = self.switcher.actions.len();
        if count == 0 {
            return;
        }
        let mut index = self.switcher.context.highlighted_index();
        for _ in 0..=count {
            index += 1;
            if index >= count {
                index = 0;
                break;
            }
            if matches!(
                self.switcher.actions.get(index),
                Some(SwitcherAction::Schema(_))
            ) {
                break;
            }
        }
        let _ = self.switcher.context.highlight_silent(index);
        if let Some(segment) = self
            .switcher
            .context
            .composition_mut()
            .segments_mut()
            .last_mut()
        {
            segment.tags.insert("paging".to_string());
        }
    }

    /// 执行第 `index` 个候选的命令（C++ `OnSelect` → `SwitcherCommand::Apply`）。
    fn switcher_apply_at(&mut self, index: usize) {
        let Some(action) = self.switcher.actions.get(index).cloned() else {
            return;
        };
        match action {
            SwitcherAction::Unfold => {
                // `FoldedOptions::Apply`：不退出，只展开并刷新菜单。
                self.switcher
                    .context
                    .set_option_without_refresh("_fold_options", false);
                self.switcher_refresh();
            }
            other => {
                // `DeactivateAndApply`：先退出激活态，再应用命令，最后清 context。
                self.switcher_leave();
                self.switcher_apply(other);
            }
        }
    }

    /// 标记当前候选已被选中（C++ `ConfirmCurrentSelection` / `Select` 先把
    /// 末段状态置为 `Selected` 再发出 select 通知）。
    fn switcher_mark_selected(&mut self) {
        if let Some(segment) = self
            .switcher
            .context
            .composition_mut()
            .segments_mut()
            .last_mut()
        {
            segment.status = engine::segmentation::SegmentStatus::Selected;
        }
    }

    fn switcher_apply(&mut self, action: SwitcherAction) {
        match action {
            SwitcherAction::Schema(id) => {
                if id != self.schema_id {
                    self.pending_switch_schema = Some(id);
                }
            }
            SwitcherAction::Option { name, target } => {
                self.engine.context_mut().set_option(&name, target);
                if self.switcher.settings.save_options.contains(&name) {
                    self.user_config
                        .set_bool(&format!("var/option/{name}"), target);
                    self.user_config.save();
                }
            }
            SwitcherAction::Radio { options, selected } => {
                for option in options {
                    let want = option == selected;
                    if self.engine.context().get_option(&option) != want {
                        self.engine.context_mut().set_option(&option, want);
                        if self.switcher.settings.save_options.contains(&option) {
                            self.user_config
                                .set_bool(&format!("var/option/{option}"), want);
                            self.user_config.save();
                        }
                    }
                }
            }
            SwitcherAction::Unfold => {}
        }
    }

    fn switcher_selected_index(&self) -> usize {
        self.switcher
            .context
            .composition()
            .segments()
            .last()
            .map(|segment| segment.selected_index)
            .unwrap_or_else(|| self.switcher.context.highlighted_index())
    }

    fn switcher_highlight_with_tag(&mut self, index: usize) {
        let _ = self.switcher.context.highlight_silent(index);
        if let Some(segment) = self
            .switcher
            .context
            .composition_mut()
            .segments_mut()
            .last_mut()
        {
            segment.tags.insert("paging".to_string());
        }
    }

    /// 默认 `selector`（Horizontal|Stacked 键位）按键处理。
    /// 返回 true 表示已消费（C++ `Selector::ProcessKeyEvent` 的 `kAccepted`）。
    fn switcher_selector_key(&mut self, key: &KeyEvent) -> bool {
        if key.release() || key.alt() || key.super_key() {
            return false;
        }
        if self.switcher.context.composition().is_empty() {
            return false;
        }
        let count = self.switcher.actions.len();
        let page_size = self.switcher.settings.page_size.max(1);
        let selected = self.switcher_selected_index();
        match key.keycode() {
            K_UP | K_KP_UP => {
                // PreviousCandidate
                if selected > 0 {
                    self.switcher_highlight_with_tag(selected - 1);
                }
                true
            }
            K_DOWN | K_KP_DOWN => {
                // NextCandidate
                let index = selected + 1;
                if count > index {
                    self.switcher_highlight_with_tag(index);
                }
                true
            }
            K_PRIOR | K_KP_PRIOR => {
                // PreviousPage（不足一页回到 0）
                let index = selected.saturating_sub(page_size);
                self.switcher_highlight_with_tag(index);
                true
            }
            K_NEXT | K_KP_NEXT => {
                // NextPage（menu/page_down_cycle 为真时末页回卷到页首）
                let mut index = selected + page_size;
                let page_start = (index / page_size) * page_size;
                if let Some(menu) = self.switcher.context.menu_mut() {
                    menu.prepare(page_start + page_size);
                }
                if count <= page_start {
                    if !self.switcher.settings.page_down_cycle {
                        return true;
                    }
                    index = 0;
                } else if index >= count {
                    index = count.saturating_sub(1);
                }
                self.switcher_highlight_with_tag(index);
                true
            }
            K_HOME | K_KP_HOME | K_END | K_KP_END => {
                // End 在 caret 位于末尾时等价 Home
                if selected > 0 {
                    let _ = self.switcher.context.highlight_silent(0);
                }
                // Home 未命中时 C++ 返回 false 落到外层吞掉，等价消费。
                true
            }
            _ => {
                // alternative_select_keys 非空且非 ctrl 时只按其字符映射，
                // 否则数字 `1..9` → 下标 0..8，`0` → 下标 9。
                let code = key.keycode();
                let select_keys = &self.switcher.settings.alternative_select_keys;
                let index = if !select_keys.is_empty() && !key.ctrl() {
                    if (0x20..0x7f).contains(&code) {
                        char::from_u32(code).and_then(|ch| {
                            select_keys.chars().position(|candidate| candidate == ch)
                        })
                    } else {
                        None
                    }
                } else {
                    let digit = if (0x30..=0x39).contains(&code) {
                        Some((code - 0x30) as usize)
                    } else if (K_KP_0..=K_KP_9).contains(&code) {
                        Some((code - K_KP_0) as usize)
                    } else {
                        None
                    };
                    digit.map(|digit| (digit + 9) % 10)
                };
                if let Some(index) = index {
                    if index >= page_size {
                        return false;
                    }
                    let page_start = (selected / page_size) * page_size;
                    let target = page_start + index;
                    if target < count {
                        let _ = self.switcher.context.highlight_silent(target);
                        let _ = self.switcher.context.set_segment_selected_index(target);
                        self.switcher_mark_selected();
                        self.switcher_apply_at(target);
                    }
                    return true;
                }
                false
            }
        }
    }

    /// Switcher 作为引擎最前处理器的按键入口。返回 true 表示按键已被消费
    /// （不再进入常规输入管线）。
    pub(crate) fn process_switcher_key(&mut self, key: &KeyEvent) -> bool {
        if self
            .switcher
            .settings
            .hotkeys
            .iter()
            .any(|hotkey| hotkey == key)
        {
            if !self.switcher.active {
                self.switcher_activate();
            } else {
                self.switcher_highlight_next_schema();
            }
            return true;
        }
        if !self.switcher.active {
            return false;
        }
        if self.switcher_selector_key(key) {
            return true;
        }
        if key.release() || key.ctrl() || key.alt() {
            return true;
        }
        match key.keycode() {
            K_SPACE | K_RETURN => {
                let index = self.switcher_selected_index();
                self.switcher_mark_selected();
                self.switcher_apply_at(index);
            }
            K_ESCAPE => self.switcher_leave(),
            _ => {}
        }
        true
    }

    /// 激活状态下给 API 层的上下文视图（Switcher 自己的 Context + `.default`）。
    pub(crate) fn switcher_view_context(&mut self) -> crate::XimeContext {
        let page_size = self.switcher.settings.page_size.max(1);
        let mut candidates = Vec::new();
        let mut comments = Vec::new();
        let mut preedits = Vec::new();
        if let Some(menu) = self.switcher.context.menu_mut()
            && let Some(page) = menu.create_page(page_size, 0)
        {
            for candidate in &page.candidates {
                candidates.push(candidate.text().to_string());
                comments.push(candidate.comment());
                preedits.push(candidate.preedit());
            }
        }
        let highlighted = self
            .switcher
            .context
            .highlighted_index()
            .min(candidates.len().saturating_sub(1));
        let preedit = self
            .switcher
            .context
            .composition()
            .segments()
            .last()
            .map(|segment| segment.prompt.clone())
            .unwrap_or_default();
        crate::XimeContext {
            candidates,
            candidate_comments: comments,
            candidate_preedits: preedits,
            composition: String::new(),
            preedit,
            committed_text: self.last_committed.clone().unwrap_or_default(),
            has_menu: true,
            caret_pos: 0,
            highlighted_candidate: highlighted,
        }
    }
}
