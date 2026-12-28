yield = coroutine.yield

-- 流式过滤器向 Rust 要更多上游候选的 yield 标记（定义置前，供 Translation
-- 影子对象引用）。
local FILTER_NEED_INPUT = {}

-- 集合：对应参考实现运行时注册的全局 `Set`（`+` 并、`-` 差、`*` 交、
-- `:empty()` 判空）。方案脚本用它拼 `segment.tags`，缺了这个全局会直接报错。
local set_mt = {}
set_mt.__index = function(set, key)
  if key == "empty" then
    return function(self)
      return next(self) == nil
    end
  end
  return nil
end

local function make_set(list)
  local set = {}
  if type(list) == "table" then
    -- 两种写法都收：`{ "a", "b" }`（列表）和 `{ ["a"] = true }`（集合）。
    for key, value in pairs(list) do
      if type(key) == "number" then
        set[value] = true
      else
        set[key] = true
      end
    end
  end
  return setmetatable(set, set_mt)
end

function Set(values)
  return make_set(values)
end

set_mt.__add = function(left, right)
  local out = make_set()
  for key in pairs(left) do out[key] = true end
  for key in pairs(right) do out[key] = true end
  return out
end

set_mt.__sub = function(left, right)
  local out = make_set()
  for key in pairs(left) do
    if right[key] == nil then out[key] = true end
  end
  return out
end

set_mt.__mul = function(left, right)
  local out = make_set()
  for key in pairs(left) do
    if right[key] ~= nil then out[key] = true end
  end
  return out
end

-- 方案脚本里也常直接写 `{ "a", "b" }` 形式的 tags：统一转成集合。
function __xime_tag_set(tags)
  if type(tags) == "table" then
    if getmetatable(tags) == set_mt then return tags end
    return make_set(tags)
  end
  return make_set()
end

-- W3.3：复制一个 Set（C++ `Segment.tags` 读取是按值返回的副本，脚本修改
-- 副本不会回流到段；`seg.tags = ...` 赋值才写回）。
function __xime_copy_set(tags)
  local copy = make_set()
  if type(tags) == "table" then
    for key in pairs(tags) do copy[key] = true end
  end
  return copy
end

-- W3.3：Code / DictEntry / Candidate / Phrase / Sentence 影子对象，对齐
-- C++ `types.cc` 的 `CodeReg`/`DictEntryReg`/`CandidateReg`/`PhraseReg`/
-- `SentenceReg` 与 candidate.h / translator_commons.h 的真实语义。
-- 候选采用 C++ userdata 的「视图」模型：同一底层状态可经 Candidate /
-- Phrase / Sentence 视图暴露，各自只挂对应 metatable 的方法与属性；
-- to_phrase()/to_sentence()/toCandidate() 返回对应视图。

local function __xime_to_float(value)
  return (tonumber(value) or 0.0) + 0.0
end

-- ---- Code ----
local code_mt = {}
code_mt.__index = function(self, key)
  if key == "push" then
    return function(code, value)
      local items = rawget(code, "_items")
      items[#items + 1] = math.floor(tonumber(value) or 0)
    end
  end
  if key == "print" then
    return function(code)
      local items = rawget(code, "_items")
      local parts = {}
      for index, value in ipairs(items) do parts[index] = tostring(value) end
      return table.concat(parts, ",")
    end
  end
  return nil
end
code_mt.__newindex = function() end

local function __xime_new_code(items)
  return setmetatable({ _class = "Code", _items = items or {} }, code_mt)
end

local function __xime_copy_code(code)
  local items = {}
  if type(code) == "table" then
    local source = rawget(code, "_items")
    if type(source) == "table" then
      for index, value in ipairs(source) do items[index] = value end
    end
  end
  return __xime_new_code(items)
end

function Code()
  return __xime_new_code({})
end

-- ---- DictEntry ----
local entry_mt = {}
local ENTRY_FIELDS = {
  text = true, comment = true, preedit = true, weight = true,
  commit_count = true, custom_code = true, remaining_code_length = true,
  code = true,
}
function entry_mt.__index(self, key)
  if key == "text" then return rawget(self, "_text") end
  if key == "comment" then return rawget(self, "_comment") end
  if key == "preedit" then return rawget(self, "_preedit") end
  if key == "weight" then return rawget(self, "_weight") end
  if key == "commit_count" then return rawget(self, "_commit_count") end
  if key == "custom_code" then return rawget(self, "_custom_code") end
  if key == "remaining_code_length" then return rawget(self, "_remaining_code_length") end
  if key == "code" then return __xime_copy_code(rawget(self, "_code")) end
  return nil
end
function entry_mt.__newindex(self, key, value)
  if key == "text" then rawset(self, "_text", tostring(value or ""))
  elseif key == "comment" then rawset(self, "_comment", tostring(value or ""))
  elseif key == "preedit" then rawset(self, "_preedit", tostring(value or ""))
  elseif key == "weight" then rawset(self, "_weight", __xime_to_float(value))
  elseif key == "commit_count" then rawset(self, "_commit_count", math.floor(tonumber(value) or 0))
  elseif key == "custom_code" then rawset(self, "_custom_code", tostring(value or ""))
  elseif key == "remaining_code_length" then
    rawset(self, "_remaining_code_length", math.floor(tonumber(value) or 0))
  elseif key == "code" then
    if type(value) == "table" and getmetatable(value) == code_mt then
      rawset(self, "_code", __xime_copy_code(value))
    end
  end
end

local function __xime_new_entry()
  return setmetatable({
    _class = "DictEntry",
    _text = "", _comment = "", _preedit = "",
    _weight = 0.0, _quality_len = 0.0,
    _commit_count = 0, _custom_code = "",
    _remaining_code_length = 0, _matching_code_size = 0,
    _code = __xime_new_code({}),
  }, entry_mt)
end

local function __xime_copy_entry(entry)
  local out = __xime_new_entry()
  rawset(out, "_text", rawget(entry, "_text") or "")
  rawset(out, "_comment", rawget(entry, "_comment") or "")
  rawset(out, "_preedit", rawget(entry, "_preedit") or "")
  rawset(out, "_weight", rawget(entry, "_weight") or 0.0)
  rawset(out, "_quality_len", rawget(entry, "_quality_len") or 0.0)
  rawset(out, "_commit_count", rawget(entry, "_commit_count") or 0)
  rawset(out, "_custom_code", rawget(entry, "_custom_code") or "")
  rawset(out, "_remaining_code_length", rawget(entry, "_remaining_code_length") or 0)
  rawset(out, "_matching_code_size", rawget(entry, "_matching_code_size") or 0)
  rawset(out, "_code", __xime_copy_code(rawget(entry, "_code")))
  return out
end

local function __xime_ensure_entry(value)
  if type(value) ~= "table" then return __xime_new_entry() end
  if getmetatable(value) == entry_mt then return value end
  if value._class == "DictEntry" then return __xime_copy_entry(value) end
  local entry = __xime_new_entry()
  if value.text ~= nil then entry.text = value.text end
  if value.comment ~= nil then entry.comment = value.comment end
  if value.preedit ~= nil then entry.preedit = value.preedit end
  if value.weight ~= nil then entry.weight = value.weight end
  if value.commit_count ~= nil then entry.commit_count = value.commit_count end
  if value.custom_code ~= nil then entry.custom_code = value.custom_code end
  if value.remaining_code_length ~= nil then
    entry.remaining_code_length = value.remaining_code_length
  end
  if value.code ~= nil then
    if type(value.code) == "table" and getmetatable(value.code) == code_mt then
      entry.code = value.code
    elseif type(value.code) == "table" then
      local items = {}
      for index, item in ipairs(value.code) do
        items[index] = math.floor(tonumber(item) or 0)
      end
      rawset(entry, "_code", __xime_new_code(items))
    elseif type(value.code) == "string" and value.custom_code == nil then
      -- 兼容旧测试/脚本的扁平表：字符串 code 视作用户自定义码。
      entry.custom_code = value.code
    end
  end
  return entry
end

function DictEntry(other)
  if other == nil then return __xime_new_entry() end
  return __xime_copy_entry(__xime_ensure_entry(other))
end

-- ---- Candidate / Phrase / Sentence ----
local function __xime_cand_state(class)
  return { _class = class, _type = "", _cstart = 0, _cend = 0, _quality = 0.0 }
end

local function __xime_state_of(view)
  if type(view) ~= "table" then return nil end
  return rawget(view, "__state")
end

-- 把任意候选表述（视图 / 旧扁平表）归一成状态表。
local function __xime_candidate_state(value)
  local state = __xime_state_of(value)
  if state ~= nil then return state end
  if type(value) == "table" then
    local simple = __xime_cand_state("Simple")
    simple._type = tostring(value.type or value.kind or "")
    simple._cstart = math.floor(tonumber(value.start) or 0)
    simple._cend = math.floor(tonumber(value._end or value["end"]) or 0)
    simple._quality = __xime_to_float(value.quality)
    simple._text = tostring(value.text or "")
    simple._comment = tostring(value.comment or "")
    simple._preedit = tostring(value.preedit or "")
    return simple
  end
  return __xime_cand_state("Simple")
end

local function __xime_text_of_state(state)
  local class = state._class
  if class == "Phrase" or class == "Sentence" then
    return rawget(state._entry, "_text") or ""
  end
  if class == "Shadow" then
    local own = state._text or ""
    if own ~= "" then return own end
    local item = state._shadow_item
    return item and __xime_text_of_state(item) or ""
  end
  if class == "Uniquified" then
    local own = state._text or ""
    if own ~= "" then return own end
    local first = state._items and state._items[1]
    return first and __xime_text_of_state(first) or ""
  end
  return state._text or ""
end

local function __xime_comment_of_state(state)
  local class = state._class
  if class == "Phrase" or class == "Sentence" then
    return rawget(state._entry, "_comment") or ""
  end
  if class == "Shadow" then
    local own = state._comment or ""
    if own == "" and state._inherit ~= false then
      local item = state._shadow_item
      return item and __xime_comment_of_state(item) or ""
    end
    return own
  end
  if class == "Uniquified" then
    local own = state._comment or ""
    if own ~= "" then return own end
    local first = state._items and state._items[1]
    return first and __xime_comment_of_state(first) or ""
  end
  return state._comment or ""
end

local function __xime_preedit_of_state(state)
  local class = state._class
  if class == "Phrase" or class == "Sentence" then
    return rawget(state._entry, "_preedit") or ""
  end
  if class == "Shadow" then
    local item = state._shadow_item
    return item and __xime_preedit_of_state(item) or ""
  end
  if class == "Uniquified" then
    local first = state._items and state._items[1]
    return first and __xime_preedit_of_state(first) or ""
  end
  return state._preedit or ""
end

local function __xime_unpack_shadow_state(state)
  while state ~= nil and state._class == "Shadow" do
    state = state._shadow_item
  end
  return state
end

-- C++ `Candidate::GetGenuineCandidate`：Uniquified 取首项，再递归剥 Shadow。
local function __xime_genuine_state(state)
  if state == nil then return nil end
  local base = state
  if state._class == "Uniquified" then
    base = (state._items and state._items[1]) or state
  end
  return __xime_unpack_shadow_state(base) or state
end

local function __xime_genuine_states(state)
  local out = {}
  if state._class == "Uniquified" then
    for _, item in ipairs(state._items or {}) do
      out[#out + 1] = __xime_unpack_shadow_state(item) or item
    end
  else
    out[1] = __xime_unpack_shadow_state(state) or state
  end
  return out
end

local cand_view_mt = {}
local phrase_view_mt = {}
local sentence_view_mt = {}
__xime_candidate_mt = cand_view_mt

local function __xime_canonical_view(state, view_kind)
  local views = rawget(state, "_views")
  if views == nil then
    views = {}
    rawset(state, "_views", views)
  end
  local existing = views[view_kind]
  if existing ~= nil then return existing end
  local mt = cand_view_mt
  if view_kind == "phrase" then mt = phrase_view_mt
  elseif view_kind == "sentence" then mt = sentence_view_mt end
  local view = setmetatable({ __state = state }, mt)
  views[view_kind] = view
  return view
end

local function __xime_view(state, view_kind)
  return __xime_canonical_view(state, view_kind or "cand")
end

-- 属性读写表
local CANDIDATE_PROP_GET = {}
local CANDIDATE_PROP_SET = {}
local PHRASE_PROP_GET = {}
local PHRASE_PROP_SET = {}
local SENTENCE_PROP_GET = {}

CANDIDATE_PROP_GET.type = function(state) return state._type end
CANDIDATE_PROP_GET.start = function(state) return state._cstart end
CANDIDATE_PROP_GET._start = CANDIDATE_PROP_GET.start
CANDIDATE_PROP_GET._end = function(state) return state._cend end
CANDIDATE_PROP_GET.quality = function(state) return state._quality end
CANDIDATE_PROP_GET.text = __xime_text_of_state
CANDIDATE_PROP_GET.comment = __xime_comment_of_state
CANDIDATE_PROP_GET.preedit = __xime_preedit_of_state

CANDIDATE_PROP_SET.type = function(state, value) state._type = tostring(value or "") end
CANDIDATE_PROP_SET.start = function(state, value) state._cstart = math.floor(tonumber(value) or 0) end
CANDIDATE_PROP_SET._start = CANDIDATE_PROP_SET.start
CANDIDATE_PROP_SET._end = function(state, value) state._cend = math.floor(tonumber(value) or 0) end
CANDIDATE_PROP_SET.quality = function(state, value) state._quality = __xime_to_float(value) end

local function __xime_set_text(state, value)
  -- C++ `CandidateReg::set_text` 只对 SimpleCandidate 生效（dynamic_cast）。
  if state._class == "Simple" then
    state._text = tostring(value or "")
  end
end
local function __xime_set_comment(state, value)
  -- 只对 Phrase（含 Sentence）或 SimpleCandidate 生效。
  local class = state._class
  if class == "Simple" then
    state._comment = tostring(value or "")
  elseif class == "Phrase" or class == "Sentence" then
    rawset(state._entry, "_comment", tostring(value or ""))
  end
end
local function __xime_set_preedit(state, value)
  local class = state._class
  if class == "Simple" then
    state._preedit = tostring(value or "")
  elseif class == "Phrase" or class == "Sentence" then
    rawset(state._entry, "_preedit", tostring(value or ""))
  end
end
CANDIDATE_PROP_SET.text = __xime_set_text
CANDIDATE_PROP_SET.comment = __xime_set_comment
CANDIDATE_PROP_SET.preedit = __xime_set_preedit

-- Phrase 属性：在 Candidate 基础上多 weight / code / entry / lang_name /
-- language；text/comment/preedit 等沿用 Candidate 的取值口径。
for key, getter in pairs(CANDIDATE_PROP_GET) do
  PHRASE_PROP_GET[key] = getter
end
PHRASE_PROP_GET.weight = function(state) return rawget(state._entry, "_weight") or 0.0 end
PHRASE_PROP_GET.code = function(state) return rawget(state._entry, "_code") end
PHRASE_PROP_GET.entry = function(state) return state._entry end
PHRASE_PROP_GET.lang_name = function(state) return state._lang or "" end
PHRASE_PROP_GET.language = function() return nil end

for _, key in ipairs({ "type", "start", "_start", "_end", "quality" }) do
  PHRASE_PROP_SET[key] = CANDIDATE_PROP_SET[key]
end
PHRASE_PROP_SET.comment = __xime_set_comment
PHRASE_PROP_SET.preedit = __xime_set_preedit
PHRASE_PROP_SET.weight = function(state, value)
  rawset(state._entry, "_weight", __xime_to_float(value))
end

for key, getter in pairs(PHRASE_PROP_GET) do
  SENTENCE_PROP_GET[key] = getter
end
SENTENCE_PROP_GET.word_lengths = function(state)
  local out = {}
  for index, value in ipairs(state._word_lengths or {}) do out[index] = value end
  return out
end
SENTENCE_PROP_GET.entrys = function(state)
  local out = {}
  for index, entry in ipairs(state._components or {}) do
    out[index] = __xime_copy_entry(entry)
  end
  return out
end
SENTENCE_PROP_GET.entrys_size = function(state)
  return #(state._components or {})
end
SENTENCE_PROP_GET.entrys_empty = function(state)
  return #(state._components or {}) == 0
end

-- 方法表（按视图挂载；C++ 各 Reg 互不继承，这里各自只暴露自己的方法）。
local candidate_methods = {}
local phrase_methods = {}
local sentence_methods = {}

local function __xime_make_shadow_state(cand_state, kind, text, comment, inherit)
  local state = __xime_cand_state("Shadow")
  state._type = tostring(kind or "Shadow")
  state._cstart = cand_state._cstart
  state._cend = cand_state._cend
  state._quality = cand_state._quality
  state._text = tostring(text or "")
  state._comment = tostring(comment or "")
  state._inherit = inherit
  state._shadow_item = cand_state
  return state
end

local function __xime_make_uniquified_state(cand_state, kind, text, comment)
  local state = __xime_cand_state("Uniquified")
  state._type = tostring(kind or "Uniquified")
  state._cstart = cand_state._cstart
  state._cend = cand_state._cend
  state._quality = cand_state._quality
  state._text = tostring(text or "")
  state._comment = tostring(comment or "")
  state._items = { cand_state }
  return state
end

function candidate_methods:get_dynamic_type()
  return __xime_state_of(self)._class
end
function candidate_methods:get_genuine()
  local state = __xime_state_of(self)
  return __xime_canonical_view(__xime_genuine_state(state), "cand")
end
function candidate_methods:get_genuines()
  local state = __xime_state_of(self)
  local out = {}
  for index, item in ipairs(__xime_genuine_states(state)) do
    out[index] = __xime_canonical_view(item, "cand")
  end
  return out
end
-- 兼容旧影子名（非 C++ 接口）。
candidate_methods.get_genuiness = candidate_methods.get_genuine
candidate_methods.get_genuine_candidates = candidate_methods.get_genuines
function candidate_methods:to_phrase()
  local state = __xime_state_of(self)
  if state._class == "Phrase" or state._class == "Sentence" then
    return __xime_canonical_view(state, "phrase")
  end
  return nil
end
function candidate_methods:to_sentence()
  local state = __xime_state_of(self)
  if state._class == "Sentence" then
    return __xime_canonical_view(state, "sentence")
  end
  return nil
end
function candidate_methods:to_shadow_candidate(kind, text, comment)
  local state = __xime_make_shadow_state(__xime_state_of(self), kind, text, comment, true)
  return __xime_canonical_view(state, "cand")
end
function candidate_methods:to_uniquified_candidate(kind, text, comment)
  local state = __xime_make_uniquified_state(__xime_state_of(self), kind, text, comment)
  return __xime_canonical_view(state, "cand")
end
function candidate_methods:append(other)
  local state = __xime_state_of(self)
  if state._class ~= "Uniquified" then return false end
  local other_state = __xime_candidate_state(other)
  state._items[#state._items + 1] = other_state
  if state._quality < other_state._quality then
    state._quality = other_state._quality
  end
  return true
end
function candidate_methods:spans()
  local state = __xime_state_of(self)
  local genuine = __xime_genuine_state(state)
  local out = Spans()
  if genuine ~= nil and (genuine._class == "Phrase" or genuine._class == "Sentence") then
    for _, vertex in ipairs(genuine._spans or {}) do out:add_vertex(vertex) end
    return out
  end
  out:add_span(state._cstart, state._cend)
  return out
end

function phrase_methods:toCandidate()
  return __xime_canonical_view(__xime_state_of(self), "cand")
end
function phrase_methods:spans()
  local state = __xime_state_of(self)
  local out = Spans()
  for _, vertex in ipairs(state._spans or {}) do out:add_vertex(vertex) end
  return out
end

function sentence_methods:toCandidate()
  return __xime_canonical_view(__xime_state_of(self), "cand")
end

local function __xime_prop_index(props, methods, self, key)
  local state = rawget(self, "__state")
  local getter = props[key]
  if getter ~= nil then return getter(state) end
  local method = methods[key]
  if method ~= nil then return method end
  return nil
end

local function __xime_prop_newindex(props_set, self, key, value)
  local state = rawget(self, "__state")
  local setter = props_set[key]
  if setter ~= nil then setter(state, value) end
  -- 未知字段同 C++ userdata：静默忽略。
end

cand_view_mt.__index = function(self, key)
  return __xime_prop_index(CANDIDATE_PROP_GET, candidate_methods, self, key)
end
cand_view_mt.__newindex = function(self, key, value)
  __xime_prop_newindex(CANDIDATE_PROP_SET, self, key, value)
end
phrase_view_mt.__index = function(self, key)
  return __xime_prop_index(PHRASE_PROP_GET, phrase_methods, self, key)
end
phrase_view_mt.__newindex = function(self, key, value)
  __xime_prop_newindex(PHRASE_PROP_SET, self, key, value)
end
sentence_view_mt.__index = function(self, key)
  return __xime_prop_index(SENTENCE_PROP_GET, sentence_methods, self, key)
end
sentence_view_mt.__newindex = function(self, key, value)
  __xime_prop_newindex(PHRASE_PROP_SET, self, key, value)
end

local function __xime_make_simple_state(kind, start, end_, text, comment, preedit)
  local state = __xime_cand_state("Simple")
  state._type = tostring(kind or "Simple")
  state._cstart = math.floor(tonumber(start) or 0)
  state._cend = math.floor(tonumber(end_) or 0)
  state._quality = 0.0
  state._text = tostring(text or "")
  state._comment = tostring(comment or "")
  state._preedit = tostring(preedit or "")
  return state
end

function Candidate(kind, start, end_, text, comment)
  local state = __xime_make_simple_state(kind, start, end_, text, comment)
  return __xime_canonical_view(state, "cand")
end
SimpleCandidate = Candidate

function ShadowCandidate(cand, kind, text, comment, inherit_comment)
  local cand_state = __xime_candidate_state(cand)
  -- C++ `CandidateReg::shadow_candidate` 忽略 inherit_comment 实参，永远按
  -- 默认 true 构造 ShadowCandidate（types.cc）。
  local state = __xime_make_shadow_state(cand_state, kind, text, comment, true)
  return __xime_canonical_view(state, "cand")
end

function UniquifiedCandidate(cand, kind, text, comment)
  local cand_state = __xime_candidate_state(cand)
  local state = __xime_make_uniquified_state(cand_state, kind, text, comment)
  return __xime_canonical_view(state, "cand")
end

function Phrase(memory, kind, start, end_, entry)
  local entry_table = __xime_ensure_entry(entry)
  local state = __xime_cand_state("Phrase")
  state._type = tostring(kind or "")
  state._cstart = math.floor(tonumber(start) or 0)
  state._cend = math.floor(tonumber(end_) or 0)
  state._quality = 0.0
  state._entry = entry_table
  state._lang = ""
  if type(memory) == "table" and type(memory.lang_name) == "string" then
    state._lang = memory.lang_name
  end
  state._spans = nil
  return __xime_canonical_view(state, "phrase")
end

-- 内部工厂：Sentence 在 C++ 没有 Lua 构造器，只由引擎候选（或探针/测试
-- 夹具）经 wire 解码构造。
function __xime_make_sentence(kind, start, end_, entry, components, word_lengths, spans, lang)
  local state = __xime_cand_state("Sentence")
  state._type = tostring(kind or "sentence")
  state._cstart = math.floor(tonumber(start) or 0)
  state._cend = math.floor(tonumber(end_) or 0)
  state._quality = 0.0
  state._entry = __xime_ensure_entry(entry)
  local normalized_components = {}
  for index, component in ipairs(components or {}) do
    normalized_components[index] = __xime_ensure_entry(component)
  end
  state._components = normalized_components
  state._word_lengths = word_lengths or {}
  state._spans = spans
  state._lang = tostring(lang or "")
  return __xime_canonical_view(state, "sentence")
end

-- 旧接口：把扁平候选表包装成 Candidate 视图（内部与兼容路径用）。
function __xime_candidate(t)
  if __xime_state_of(t) ~= nil then return t end
  if rawget(t, "_class") == "Phrase" or rawget(t, "_class") == "Sentence" then
    return t
  end
  local state = __xime_candidate_state(t)
  return __xime_canonical_view(state, "cand")
end

-- ---- wire 解码（Rust 侧候选 → Lua 视图） ----
local function __xime_wire_tokens(blob)
  local tokens = {}
  local pos = 1
  local length = #blob
  while pos <= length do
    local colon = string.find(blob, ":", pos, true)
    if colon == nil then break end
    local count = tonumber(string.sub(blob, pos, colon - 1))
    if count == nil then break end
    tokens[#tokens + 1] = string.sub(blob, colon + 1, colon + count)
    pos = colon + count + 1
  end
  return tokens
end

local function __xime_csv_numbers(text)
  local out = {}
  if text == nil or text == "" then return out end
  for part in string.gmatch(text, "[^,]+") do
    local value = tonumber(part)
    if value ~= nil then out[#out + 1] = value end
  end
  return out
end

local function __xime_decode_entry_at(tokens, index)
  local entry = __xime_new_entry()
  rawset(entry, "_text", tokens[index] or "")
  rawset(entry, "_comment", tokens[index + 1] or "")
  rawset(entry, "_preedit", tokens[index + 2] or "")
  rawset(entry, "_weight", __xime_to_float(tokens[index + 3]))
  rawset(entry, "_quality_len", __xime_to_float(tokens[index + 4]))
  rawset(entry, "_commit_count", math.floor(tonumber(tokens[index + 5]) or 0))
  rawset(entry, "_custom_code", tokens[index + 6] or "")
  rawset(entry, "_remaining_code_length", math.floor(tonumber(tokens[index + 7]) or 0))
  rawset(entry, "_matching_code_size", math.floor(tonumber(tokens[index + 8]) or 0))
  rawset(entry, "_code", __xime_new_code(__xime_csv_numbers(tokens[index + 9])))
  return entry, index + 10
end

local function __xime_decode_optional_code(tokens, index, state)
  rawset(state, "_has_code", (tokens[index] or "0") == "1")
  rawset(state, "_code_string", tokens[index + 1] or "")
  return index + 2
end

local function __xime_decode_candidate_at(tokens, index)
  local class = tokens[index] or "Simple"
  local cand_type = tokens[index + 1] or ""
  local start = math.floor(tonumber(tokens[index + 2]) or 0)
  local end_ = math.floor(tonumber(tokens[index + 3]) or 0)
  local quality = __xime_to_float(tokens[index + 4])
  local preedit = tokens[index + 5] or ""
  index = index + 6
  local state = __xime_cand_state(class)
  state._type = cand_type
  state._cstart = start
  state._cend = end_
  state._quality = quality
  if class == "Phrase" or class == "Sentence" then
    local entry
    entry, index = __xime_decode_entry_at(tokens, index)
    state._entry = entry
    state._spans = __xime_csv_numbers(tokens[index])
    index = index + 1
    state._lang = __xime_language_name or ""
    if class == "Sentence" then
      state._word_lengths = __xime_csv_numbers(tokens[index])
      index = index + 1
      local count = math.floor(tonumber(tokens[index]) or 0)
      index = index + 1
      local components = {}
      for i = 1, count do
        local component
        component, index = __xime_decode_entry_at(tokens, index)
        components[i] = component
      end
      state._components = components
    end
    index = __xime_decode_optional_code(tokens, index, state)
    return __xime_canonical_view(state, "cand"), index
  elseif class == "Shadow" then
    state._text = tokens[index] or ""
    state._comment = tokens[index + 1] or ""
    state._inherit = (tokens[index + 2] or "1") ~= "0"
    index = index + 3
    local item, next_index = __xime_decode_candidate_at(tokens, index)
    state._shadow_item = __xime_state_of(item) or __xime_candidate_state(item)
    return __xime_canonical_view(state, "cand"), next_index
  elseif class == "Uniquified" then
    state._text = tokens[index] or ""
    state._comment = tokens[index + 1] or ""
    local count = math.floor(tonumber(tokens[index + 2]) or 0)
    index = index + 3
    local items = {}
    for i = 1, count do
      local item
      item, index = __xime_decode_candidate_at(tokens, index)
      items[i] = __xime_state_of(item) or __xime_candidate_state(item)
    end
    state._items = items
    return __xime_canonical_view(state, "cand"), index
  end
  state._text = tokens[index] or ""
  state._comment = tokens[index + 1] or ""
  state._preedit = preedit
  index = __xime_decode_optional_code(tokens, index + 2, state)
  return __xime_canonical_view(state, "cand"), index
end

function __xime_decode_candidate_blob(blob)
  local tokens = __xime_wire_tokens(tostring(blob or ""))
  local view = __xime_decode_candidate_at(tokens, 1)
  return view
end

-- ---- Translation ----
-- C++ `TranslationReg`：`Translation(func, ...)` 以协程驱动，构造时先
-- 预取首个候选（LuaTranslation 构造即 Next()）；`iter()` 返回迭代函数；
-- `exhausted` 是属性。内部保留 get/peek/next/empty/set_exhausted/compare
-- 等旧影子方法供 prelude 自身与旧脚本使用。
local translation_mt = {}
local translation_methods = {}

local function __xime_translation_advance_coro(self)
  local state = self
  if state._exhausted then return false end
  local co = state._co
  if co == nil or coroutine.status(co) == "dead" then
    state._exhausted = true
    return false
  end
  local ok, value = coroutine.resume(co)
  if not ok then
    if log and log.error then
      log.error("LuaTranslation::Next error(2): " .. tostring(value))
    end
    state._exhausted = true
    state._current = nil
    return false
  end
  if coroutine.status(co) == "dead" then
    state._exhausted = true
    state._current = nil
    return false
  end
  if type(value) ~= "table" or __xime_state_of(value) == nil then
    -- C++ `resume<an<Candidate>>` 对非 Candidate 值失败 → 视为耗尽。
    if log and log.error then
      log.error("LuaTranslation::Next error(2): bad yield (candidate expected)")
    end
    state._exhausted = true
    state._current = nil
    return false
  end
  state._current = value
  return true
end

local function __xime_translation_new_coro(fn, ...)
  local args = { n = select("#", ...), ... }
  local co = coroutine.create(function()
    return fn(table.unpack(args, 1, args.n))
  end)
  local self = setmetatable({
    _kind = "coro", _exhausted = false, _current = nil, _co = co,
  }, translation_mt)
  -- 构造即预取（LuaTranslation 构造函数调 Next()）。
  __xime_translation_advance_coro(self)
  return self
end

local function __xime_translation_new_fifo(cands)
  local candidates = {}
  if type(cands) == "table" then
    for index, item in ipairs(cands) do
      candidates[index] = __xime_candidate(item)
    end
  end
  return setmetatable({
    _kind = "fifo", _candidates = candidates, _index = 0,
    _exhausted = #candidates == 0,
  }, translation_mt)
end

local function __xime_translation_advance_stream(self)
  local stream = rawget(self, "_stream")
  if stream == nil then
    self._exhausted = true
    return false
  end
  stream.index = stream.index + 1
  local next_item = stream.candidates[stream.index + 1]
  if next_item == nil and stream.input_done then
    self._exhausted = true
  end
  return true
end

local function __xime_translation_peek(self)
  local kind = rawget(self, "_kind")
  if kind == "coro" then
    if rawget(self, "_exhausted") then return nil end
    return rawget(self, "_current")
  elseif kind == "fifo" then
    if rawget(self, "_exhausted") then return nil end
    local index = rawget(self, "_index")
    return (rawget(self, "_candidates") or {})[index + 1]
  end
  -- stream：需要时向 Rust 要下一批候选（协程里 yield 特殊标记）。
  local stream = rawget(self, "_stream")
  if stream == nil then return nil end
  local function ensure(position)
    while stream.candidates[position] == nil do
      if stream.input_done then return false end
      coroutine.yield(FILTER_NEED_INPUT)
    end
    return true
  end
  local position = stream.index + 1
  if stream.candidates[position] ~= nil then return stream.candidates[position] end
  if stream.input_done then return nil end
  if not ensure(position) then return nil end
  return stream.candidates[position]
end

local function __xime_translation_next(self)
  local kind = rawget(self, "_kind")
  if kind == "coro" then
    if rawget(self, "_exhausted") then return false end
    __xime_translation_advance_coro(self)
    return true
  elseif kind == "fifo" then
    if rawget(self, "_exhausted") then return false end
    local index = (rawget(self, "_index") or 0) + 1
    rawset(self, "_index", index)
    if index >= #(rawget(self, "_candidates") or {}) then
      rawset(self, "_exhausted", true)
    end
    return true
  end
  return __xime_translation_advance_stream(self)
end

local function __xime_translation_is_exhausted(self)
  local kind = rawget(self, "_kind")
  if kind == "stream" then
    local stream = rawget(self, "_stream")
    if stream == nil then return true end
    if stream.candidates[stream.index + 1] ~= nil then return false end
    return stream.input_done == true or rawget(self, "_exhausted") == true
  end
  return rawget(self, "_exhausted") == true
end

local function __xime_translation_iter(self)
  return function()
    if __xime_translation_is_exhausted(self) then return nil end
    local candidate = __xime_translation_peek(self)
    if candidate == nil then return nil end
    __xime_translation_next(self)
    return candidate
  end
end

translation_mt.__index = function(self, key)
  if key == "exhausted" then return __xime_translation_is_exhausted(self) end
  return translation_methods[key]
end
translation_mt.__newindex = function(self, key, value)
  rawset(self, key, value)
end

function translation_methods:iter()
  return __xime_translation_iter(self)
end
function translation_methods:get()
  return __xime_translation_peek(self)
end
translation_methods.peek = translation_methods.get
function translation_methods:next()
  return __xime_translation_next(self)
end
function translation_methods:empty()
  return __xime_translation_is_exhausted(self)
end
function translation_methods:set_exhausted(value)
  if value then
    rawset(self, "_exhausted", true)
    if rawget(self, "_kind") == "stream" then
      local stream = rawget(self, "_stream")
      if stream then stream.index = #stream.candidates; stream.input_done = true end
    end
  end
end
function translation_methods:compare(other)
  if other == nil or __xime_translation_is_exhausted(other) then return -1 end
  if __xime_translation_is_exhausted(self) then return 1 end
  local ours = __xime_translation_peek(self)
  local theirs = __xime_translation_peek(other)
  if ours == nil or theirs == nil then return 1 end
  local a = __xime_state_of(ours) or __xime_candidate_state(ours)
  local b = __xime_state_of(theirs) or __xime_candidate_state(theirs)
  -- C++ `Candidate::compare`：起点小者先、长者先、quality 高者先。
  local delta = a._cstart - b._cstart
  if delta ~= 0 then return delta < 0 and -1 or 1 end
  delta = a._cend - b._cend
  if delta ~= 0 then return delta > 0 and -1 or 1 end
  local qdiff = a._quality - b._quality
  if qdiff ~= 0 then return qdiff > 0 and -1 or 1 end
  return 0
end

function Translation(first, ...)
  if type(first) == "function" then
    return __xime_translation_new_coro(first, ...)
  end
  -- 兼容旧内部调用：Translation(cands) 构造 Fifo 翻译。
  return __xime_translation_new_fifo(first)
end

function __xime_translation(cands)
  return __xime_translation_new_fifo(cands or {})
end

function __xime_quote(s)
  s = tostring(s or "")
  s = s:gsub("\\", "\\\\")
  s = s:gsub("\"", "\\\"")
  s = s:gsub("\n", "\\n")
  s = s:gsub("\r", "\\r")
  s = s:gsub("\t", "\\t")
  return "\"" .. s .. "\""
end

local function __xime_wire_number(value)
  value = tonumber(value) or 0
  if value ~= value then return "nan" end
  if value == math.huge then return "inf" end
  if value == -math.huge then return "-inf" end
  return string.format("%.17g", value)
end

local function __xime_encode_push(parts, value)
  value = tostring(value or "")
  parts[#parts + 1] = tostring(#value) .. ":" .. value
end

local function __xime_encode_code_csv(entry)
  local code = rawget(entry, "_code")
  local items = code and rawget(code, "_items") or {}
  local out = {}
  for index, value in ipairs(items) do
    out[index] = tostring(math.floor(tonumber(value) or 0))
  end
  return table.concat(out, ",")
end

local function __xime_encode_entry(parts, entry)
  __xime_encode_push(parts, rawget(entry, "_text") or "")
  __xime_encode_push(parts, rawget(entry, "_comment") or "")
  __xime_encode_push(parts, rawget(entry, "_preedit") or "")
  __xime_encode_push(parts, __xime_wire_number(rawget(entry, "_weight")))
  __xime_encode_push(parts, __xime_wire_number(rawget(entry, "_quality_len")))
  __xime_encode_push(parts, math.floor(tonumber(rawget(entry, "_commit_count")) or 0))
  __xime_encode_push(parts, rawget(entry, "_custom_code") or "")
  __xime_encode_push(parts, math.floor(tonumber(rawget(entry, "_remaining_code_length")) or 0))
  __xime_encode_push(parts, math.floor(tonumber(rawget(entry, "_matching_code_size")) or 0))
  __xime_encode_push(parts, __xime_encode_code_csv(entry))
end

local function __xime_encode_spans(parts, spans)
  local out = {}
  for index, value in ipairs(spans or {}) do
    out[index] = tostring(math.floor(tonumber(value) or 0))
  end
  __xime_encode_push(parts, table.concat(out, ","))
end

local function __xime_encode_csv(parts, values)
  local out = {}
  for index, value in ipairs(values or {}) do
    out[index] = tostring(math.floor(tonumber(value) or 0))
  end
  __xime_encode_push(parts, table.concat(out, ","))
end

local function __xime_encode_optional_code(parts, state)
  __xime_encode_push(parts, rawget(state, "_has_code") and "1" or "0")
  __xime_encode_push(parts, rawget(state, "_code_string") or "")
end

local function __xime_encode_candidate_state(parts, state)
  local class = state._class
  local text = __xime_text_of_state(state)
  local preedit = __xime_preedit_of_state(state)
  __xime_encode_push(parts, class)
  __xime_encode_push(parts, state._type or "")
  __xime_encode_push(parts, math.floor(tonumber(state._cstart) or 0))
  __xime_encode_push(parts, math.floor(tonumber(state._cend) or 0))
  __xime_encode_push(parts, __xime_wire_number(state._quality))
  __xime_encode_push(parts, preedit)
  if class == "Sentence" or class == "Phrase" then
    __xime_encode_entry(parts, state._entry)
    __xime_encode_spans(parts, state._spans)
    if class == "Sentence" then
      __xime_encode_csv(parts, state._word_lengths)
      local components = state._components or {}
      __xime_encode_push(parts, #components)
      for _, component in ipairs(components) do
        __xime_encode_entry(parts, component)
      end
    end
    __xime_encode_optional_code(parts, state)
  elseif class == "Shadow" then
    __xime_encode_push(parts, state._text or "")
    __xime_encode_push(parts, state._comment or "")
    __xime_encode_push(parts, state._inherit == false and "0" or "1")
    __xime_encode_candidate_state(parts, state._shadow_item)
  elseif class == "Uniquified" then
    __xime_encode_push(parts, state._text or "")
    __xime_encode_push(parts, state._comment or "")
    local items = state._items or {}
    __xime_encode_push(parts, #items)
    for _, item in ipairs(items) do
      __xime_encode_candidate_state(parts, item)
    end
  else
    __xime_encode_push(parts, state._text or text)
    __xime_encode_push(parts, state._comment or "")
    __xime_encode_optional_code(parts, state)
  end
end

function __xime_encode_candidate_wire(candidate)
  local state = __xime_candidate_state(candidate)
  local parts = {}
  __xime_encode_candidate_state(parts, state)
  return table.concat(parts)
end

function __xime_encode(out)
  local parts = {}
  for _, candidate in ipairs(out or {}) do
    local state = __xime_candidate_state(candidate)
    __xime_encode_candidate_state(parts, state)
  end
  return table.concat(parts)
end

-- W3.4：Config 对象族（Rust arena 后端，经 `__xime_config_call` 单入口）。
-- 对齐 C++ `types.cc` 的 ConfigReg/ConfigItemReg/ConfigValueReg/ConfigListReg/
-- ConfigMapReg：不同静态类型各有 metatable 视图（C++ pushdata 按静态类型挂
-- metatable），`element` / `get_*` 产生对应视图；每次返回新包装表（C++ 每次
-- pushdata 生成新 userdata，`==` 恒 false）。

local config_item_mt = {}
local config_value_mt = {}
local config_list_mt = {}
local config_map_mt = {}
local config_mt = {}

local function __xime_cfg_node(self)
  return rawget(self, "__xime_node")
end

local function __xime_cfg_view(node, kind)
  if node == nil then return nil end
  local mt = config_item_mt
  if kind == "value" then mt = config_value_mt
  elseif kind == "list" then mt = config_list_mt
  elseif kind == "map" then mt = config_map_mt end
  return setmetatable({ __xime_node = node }, mt)
end

local function __xime_cfg_object(id)
  return setmetatable({ __xime_id = id }, config_mt)
end

-- 参数检查对齐 luaL_checkstring / checknumber / checkinteger。
local function __xime_cfg_arg_text(value, argn)
  local kind = type(value)
  if kind == "string" then return value end
  if kind == "number" then return tostring(value) end
  error("bad argument #" .. tostring(argn) .. " (string expected, got " .. kind .. ")")
end

local function __xime_cfg_arg_number(value, argn)
  local n = tonumber(value)
  if n == nil then
    error("bad argument #" .. tostring(argn) ..
      " (number expected, got " .. type(value) .. ")")
  end
  return n + 0.0
end

local function __xime_cfg_toint(n)
  if math.tointeger then return math.tointeger(n) end
  if type(n) ~= "number" then return nil end
  if n == math.floor(n) and math.abs(n) < 2 ^ 53 then return math.floor(n) end
  return nil
end

local function __xime_cfg_arg_int(value, argn)
  local n = tonumber(value)
  if n == nil then
    error("bad argument #" .. tostring(argn) ..
      " (number expected, got " .. type(value) .. ")")
  end
  local i = __xime_cfg_toint(n)
  if i == nil then
    error("bad argument #" .. tostring(argn) .. " (number has no integer representation)")
  end
  return i
end

local function __xime_cfg_arg_item(value, argn, expected_mt, label)
  if type(value) == "table" and getmetatable(value) == expected_mt then
    return rawget(value, "__xime_node")
  end
  error("bad argument #" .. tostring(argn) .. " (" .. label .. " expected)")
end

-- ---- Config ----
local config_methods = {}

function config_methods:load_from_file(path)
  return __xime_config_call("load_from_file", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:save_to_file(path)
  return __xime_config_call("save_to_file", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:is_null(path)
  return __xime_config_call("is_null", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:is_value(path)
  return __xime_config_call("is_value", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:is_list(path)
  return __xime_config_call("is_list", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:is_map(path)
  return __xime_config_call("is_map", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:get_bool(path)
  return __xime_config_call("get_bool", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:get_int(path)
  return __xime_config_call("get_int", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:get_double(path)
  return __xime_config_call("get_double", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:get_string(path)
  return __xime_config_call("get_string", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

function config_methods:set_bool(path, value)
  return __xime_config_call("set_bool", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2), value and true or false)
end

function config_methods:set_int(path, value)
  return __xime_config_call("set_int", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2), __xime_cfg_arg_int(value, 3))
end

function config_methods:set_double(path, value)
  return __xime_config_call("set_double", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2), __xime_cfg_arg_number(value, 3))
end

function config_methods:set_string(path, value)
  return __xime_config_call("set_string", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2), __xime_cfg_arg_text(value, 3))
end

function config_methods:get_item(path)
  local node = __xime_config_call("get_item", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
  return __xime_cfg_view(node, "item")
end

function config_methods:set_item(path, item)
  local child = __xime_cfg_arg_item(item, 3, config_item_mt, "ConfigItem")
  return __xime_config_call("set_item", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2), child)
end

function config_methods:get_value(path)
  local node = __xime_config_call("get_value", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
  return __xime_cfg_view(node, "value")
end

function config_methods:get_list(path)
  local node = __xime_config_call("get_list", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
  return __xime_cfg_view(node, "list")
end

function config_methods:get_map(path)
  local node = __xime_config_call("get_map", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
  return __xime_cfg_view(node, "map")
end

function config_methods:set_value(path, value)
  local child = __xime_cfg_arg_item(value, 3, config_value_mt, "ConfigValue")
  return __xime_config_call("set_item", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2), child)
end

function config_methods:set_list(path, value)
  local child = __xime_cfg_arg_item(value, 3, config_list_mt, "ConfigList")
  return __xime_config_call("set_item", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2), child)
end

function config_methods:set_map(path, value)
  local child = __xime_cfg_arg_item(value, 3, config_map_mt, "ConfigMap")
  return __xime_config_call("set_item", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2), child)
end

function config_methods:get_list_size(path)
  return __xime_config_call("get_list_size", rawget(self, "__xime_id"),
    __xime_cfg_arg_text(path, 2))
end

config_mt.__index = config_methods
config_mt.__newindex = function() end

-- ---- ConfigItem ----
local item_methods = {}

local function __xime_cfg_item_as(self, kind)
  local node = __xime_cfg_node(self)
  local result = __xime_config_call("node_as", node, kind)
  return __xime_cfg_view(result, kind)
end

function item_methods:get_value() return __xime_cfg_item_as(self, "value") end
function item_methods:get_list() return __xime_cfg_item_as(self, "list") end
function item_methods:get_map() return __xime_cfg_item_as(self, "map") end
function item_methods:get_obj()
  local node = __xime_cfg_node(self)
  local kind = __xime_config_call("node_type", node)
  if kind == "kScalar" then return __xime_cfg_view(node, "value") end
  if kind == "kList" then return __xime_cfg_view(node, "list") end
  if kind == "kMap" then return __xime_cfg_view(node, "map") end
  return nil
end

config_item_mt.__index = function(self, key)
  if key == "type" then
    return __xime_config_call("node_type", __xime_cfg_node(self))
  elseif key == "empty" then
    return __xime_config_call("node_empty", __xime_cfg_node(self))
  end
  return item_methods[key]
end
config_item_mt.__newindex = function() end

-- ---- ConfigValue ----
local value_methods = {}

function value_methods:get_bool()
  return __xime_config_call("value_get_bool", __xime_cfg_node(self))
end

function value_methods:get_int()
  return __xime_config_call("value_get_int", __xime_cfg_node(self))
end

function value_methods:get_double()
  return __xime_config_call("value_get_double", __xime_cfg_node(self))
end

function value_methods:get_string()
  return __xime_config_call("value_get_string", __xime_cfg_node(self))
end

function value_methods:set_bool(value)
  return __xime_config_call("value_set_bool", __xime_cfg_node(self),
    value and true or false)
end

function value_methods:set_int(value)
  return __xime_config_call("value_set_int", __xime_cfg_node(self),
    __xime_cfg_arg_int(value, 2))
end

function value_methods:set_double(value)
  return __xime_config_call("value_set_double", __xime_cfg_node(self),
    __xime_cfg_arg_number(value, 2))
end

function value_methods:set_string(value)
  return __xime_config_call("value_set_string", __xime_cfg_node(self),
    __xime_cfg_arg_text(value, 2))
end

config_value_mt.__index = function(self, key)
  local node = __xime_cfg_node(self)
  if key == "value" then
    return __xime_config_call("value_get_string", node)
  elseif key == "type" then
    return __xime_config_call("node_type", node)
  elseif key == "element" then
    return __xime_cfg_view(node, "item")
  end
  return value_methods[key]
end
config_value_mt.__newindex = function(self, key, value)
  if key == "value" then
    if type(value) ~= "string" and type(value) ~= "number" then
      error("bad argument #3 to 'value' (string expected, got " .. type(value) .. ")")
    end
    __xime_config_call("value_set_string", __xime_cfg_node(self), tostring(value))
  end
end

-- ---- ConfigList ----
local list_methods = {}

function list_methods:get_at(index)
  local node = __xime_config_call("list_get_at", __xime_cfg_node(self),
    __xime_cfg_arg_int(index, 2))
  return __xime_cfg_view(node, "item")
end

function list_methods:get_value_at(index)
  local node = __xime_config_call("list_get_value_at", __xime_cfg_node(self),
    __xime_cfg_arg_int(index, 2))
  return __xime_cfg_view(node, "value")
end

function list_methods:set_at(index, item)
  local child = __xime_cfg_arg_item(item, 3, config_item_mt, "ConfigItem")
  return __xime_config_call("list_set_at", __xime_cfg_node(self),
    __xime_cfg_arg_int(index, 2), child)
end

function list_methods:append(item)
  local child = __xime_cfg_arg_item(item, 2, config_item_mt, "ConfigItem")
  return __xime_config_call("list_append", __xime_cfg_node(self), child)
end

function list_methods:insert(index, item)
  local child = __xime_cfg_arg_item(item, 3, config_item_mt, "ConfigItem")
  return __xime_config_call("list_insert", __xime_cfg_node(self),
    __xime_cfg_arg_int(index, 2), child)
end

function list_methods:clear()
  return __xime_config_call("list_clear", __xime_cfg_node(self))
end

function list_methods:empty()
  return __xime_config_call("node_empty", __xime_cfg_node(self))
end

function list_methods:resize(size)
  return __xime_config_call("list_resize", __xime_cfg_node(self),
    __xime_cfg_arg_int(size, 2))
end

config_list_mt.__index = function(self, key)
  local node = __xime_cfg_node(self)
  if key == "size" then
    return __xime_config_call("list_size", node)
  elseif key == "type" then
    return __xime_config_call("node_type", node)
  elseif key == "element" then
    return __xime_cfg_view(node, "item")
  end
  return list_methods[key]
end
config_list_mt.__newindex = function() end

-- ---- ConfigMap ----
local map_methods = {}

function map_methods:set(key, item)
  local child = __xime_cfg_arg_item(item, 3, config_item_mt, "ConfigItem")
  return __xime_config_call("map_set", __xime_cfg_node(self),
    __xime_cfg_arg_text(key, 2), child)
end

function map_methods:get(key)
  local node = __xime_config_call("map_get", __xime_cfg_node(self),
    __xime_cfg_arg_text(key, 2))
  return __xime_cfg_view(node, "item")
end

function map_methods:get_value(key)
  local node = __xime_config_call("map_get_value", __xime_cfg_node(self),
    __xime_cfg_arg_text(key, 2))
  return __xime_cfg_view(node, "value")
end

function map_methods:has_key(key)
  return __xime_config_call("map_has_key", __xime_cfg_node(self),
    __xime_cfg_arg_text(key, 2))
end

function map_methods:clear()
  return __xime_config_call("map_clear", __xime_cfg_node(self))
end

function map_methods:empty()
  return __xime_config_call("node_empty", __xime_cfg_node(self))
end

function map_methods:keys()
  return __xime_config_call("map_keys", __xime_cfg_node(self))
end

config_map_mt.__index = function(self, key)
  local node = __xime_cfg_node(self)
  if key == "size" then
    return __xime_config_call("map_size", node)
  elseif key == "type" then
    return __xime_config_call("node_type", node)
  elseif key == "element" then
    return __xime_cfg_view(node, "item")
  end
  return map_methods[key]
end
config_map_mt.__newindex = function() end

-- ---- 全局构造器 ----
function Config(path)
  local value = nil
  local kind = type(path)
  if kind == "string" or kind == "number" then value = tostring(path) end
  return __xime_cfg_object(__xime_config_call("config_new", 0, value))
end

function ConfigValue(value)
  local text = ""
  local kind = type(value)
  if kind == "string" then text = value
  elseif kind == "number" then text = tostring(value)
  elseif kind == "boolean" then text = value and "true" or "false" end
  return __xime_cfg_view(__xime_config_call("value_new", 0, text), "value")
end

function ConfigList()
  return __xime_cfg_view(__xime_config_call("list_new", 0), "list")
end

function ConfigMap()
  return __xime_cfg_view(__xime_config_call("map_new", 0), "map")
end

function __xime_set_config(id)
  __xime_config = __xime_cfg_object(tonumber(id) or 0)
end

-- C++ `Schema::FetchUsefulConfigItems`：schema_name 缺省回落 schema_id，
-- page_size 缺省/小于 1 回落 5，select_keys 取 menu/alternative_select_keys。
local function __xime_schema_props(cfg_id, schema_id)
  local schema_name = __xime_config_call("get_string", cfg_id, "schema/name")
  if schema_name == nil then schema_name = schema_id end
  local page_size = __xime_config_call("get_int", cfg_id, "menu/page_size")
  if page_size == nil or page_size < 1 then page_size = 5 end
  local select_keys =
    __xime_config_call("get_string", cfg_id, "menu/alternative_select_keys") or ""
  return schema_name, page_size, select_keys
end

-- C++ `SchemaReg` 对象：属性只读（config/select_keys 可写，写 config 因
-- 原始指针类型不匹配报参数错误；其余未知字段静默忽略）。
local schema_proxy_mt = {}
schema_proxy_mt.__index = function(self, key)
  return rawget(self, "__fields")[key]
end
schema_proxy_mt.__newindex = function(self, key, value)
  local fields = rawget(self, "__fields")
  if key == "config" then
    error("bad argument #3 to 'config' (Config* expected)")
  elseif key == "select_keys" then
    local kind = type(value)
    if kind ~= "string" and kind ~= "number" then
      error("bad argument #3 to 'select_keys' (string expected, got " .. kind .. ")")
    end
    fields.select_keys = tostring(value)
  end
end

local function __xime_schema_object(schema_id, cfg_id)
  local schema_name, page_size, select_keys = __xime_schema_props(cfg_id, schema_id)
  local fields = {
    schema_id = schema_id,
    schema_name = schema_name,
    name = schema_name,
    config = __xime_cfg_object(cfg_id),
    page_size = page_size,
    select_keys = select_keys,
  }
  fields.get_id = function() return fields.schema_id end
  fields.get_name = function() return fields.schema_name end
  return setmetatable({ __fields = fields }, schema_proxy_mt)
end

local projection_mt = {}
projection_mt.__index = projection_mt
function projection_mt:load(rules)
  local lines = {}
  for _, rule in ipairs(rules or {}) do
    lines[#lines + 1] = tostring(rule)
  end
  return __xime_projection_load(self.id, table.concat(lines, "\n"))
end
function projection_mt:apply(text, full)
  return __xime_projection_apply(self.id, tostring(text or ""), full ~= false)
end
function Projection()
  return setmetatable({ id = __xime_projection_new() }, projection_mt)
end

-- W3.3：Menu 影子对象，对齐 C++ `MenuReg` / menu.cc。
-- 内部与 C++ 一致：translations 列表 + MergedTranslation 选举（按当前
-- 候选列表比较起点/长度/quality）+ 已准备候选列表；`candidate_count()`
-- 返回「已准备」数量（C++ 语义），`prepare(n)` 按需从翻译流拉取。
local menu_mt = {}
local menu_methods = {}
local function __xime_state_compare(a, b)
  local delta = a._cstart - b._cstart
  if delta ~= 0 then return delta < 0 and -1 or 1 end
  delta = a._cend - b._cend
  if delta ~= 0 then return delta > 0 and -1 or 1 end
  local qdiff = a._quality - b._quality
  if qdiff ~= 0 then return qdiff > 0 and -1 or 1 end
  return 0
end

local function __xime_translation_compare(current, other)
  if other == nil or __xime_translation_is_exhausted(other) then return -1 end
  if __xime_translation_is_exhausted(current) then return 1 end
  local ours = __xime_translation_peek(current)
  local theirs = __xime_translation_peek(other)
  if ours == nil or theirs == nil then return 1 end
  local a = __xime_state_of(ours) or __xime_candidate_state(ours)
  local b = __xime_state_of(theirs) or __xime_candidate_state(theirs)
  return __xime_state_compare(a, b)
end

local function __xime_menu_elect(menu)
  local translations = rawget(menu, "_translations")
  if #translations == 0 then
    rawset(menu, "_elected", nil)
    rawset(menu, "_exhausted", true)
    return
  end
  local size = #translations
  local k = 1 -- 0-based k=0
  while k <= size do
    local current = translations[k]
    local nxt = (k + 1 <= size) and translations[k + 1] or nil
    if __xime_translation_compare(current, nxt) <= 0 then
      if __xime_translation_is_exhausted(current) then
        table.remove(translations, k)
        -- 对齐 C++ `for (...; ...; ++k) { ... k = 0; continue; }` 的
        -- 递增语义（删除后从下标 1 继续）。
        size = #translations
        k = 2
      else
        break
      end
    else
      k = k + 1
    end
  end
  if k > #translations then
    rawset(menu, "_elected", nil)
    rawset(menu, "_exhausted", true)
  else
    rawset(menu, "_elected", k)
    rawset(menu, "_exhausted", false)
  end
end

menu_mt.__index = function(menu, key)
  return menu_methods[key]
end

local function __xime_new_menu()
  return setmetatable({
    _class = "Menu",
    _candidates = {},
    _translations = {},
    _elected = nil,
    _exhausted = true,
  }, menu_mt)
end

function Menu()
  return __xime_new_menu()
end

function menu_methods:add_translation(translation)
  if translation == nil then return end
  if __xime_translation_is_exhausted(translation) then return end
  local translations = rawget(self, "_translations")
  translations[#translations + 1] = translation
  __xime_menu_elect(self)
end

function menu_methods:prepare(requested)
  local count = math.floor(tonumber(requested) or 0)
  local candidates = rawget(self, "_candidates")
  local translations = rawget(self, "_translations")
  while #candidates < count and not rawget(self, "_exhausted") do
    local elected = rawget(self, "_elected")
    local current = elected and translations[elected] or nil
    local candidate = current and __xime_translation_peek(current) or nil
    if candidate ~= nil then candidates[candidates and (#candidates + 1) or 1] = candidate end
    if current ~= nil then __xime_translation_next(current) end
    __xime_menu_elect(self)
  end
  return #candidates
end

function menu_methods:get_candidate_at(index)
  local position = math.floor(tonumber(index) or 0)
  if position < 0 then return nil end
  local candidates = rawget(self, "_candidates")
  local lazy = rawget(self, "_lazy_count")
  if lazy ~= nil then
    if position >= lazy then return nil end
    local cached = candidates[position + 1]
    if cached ~= nil then return cached end
    local blob = __xime_lua_menu_candidate(
      rawget(self, "_lazy_runtime"), rawget(self, "_lazy_slot"), position)
    if type(blob) ~= "string" or blob == "" then return nil end
    local cand = __xime_decode_candidate_blob(blob)
    candidates[position + 1] = cand
    return cand
  end
  if position >= #candidates and position >= self:prepare(position + 1) then
    return nil
  end
  return candidates[position + 1]
end

function menu_methods:candidate_count()
  local lazy = rawget(self, "_lazy_count")
  if lazy ~= nil then return lazy end
  return #rawget(self, "_candidates")
end

function menu_methods:empty()
  local lazy = rawget(self, "_lazy_count")
  if lazy ~= nil then return lazy == 0 end
  return #rawget(self, "_candidates") == 0 and rawget(self, "_exhausted") == true
end

-- 非 C++ 扩展：旧影子给 ctx.menu / segment.menu 提供的方法。
function menu_methods:get_selected_candidate()
  local selected = rawget(self, "_selected_index")
  if selected == nil then selected = __xime_selected_index or 0 end
  return self:get_candidate_at(selected)
end

local function __xime_make_menu()
  return __xime_new_menu()
end

local function __xime_context_candidate_list()
  local blobs = __xime_context_candidate_blobs
  local out = {}
  if type(blobs) == "table" and #blobs > 0 then
    for index, blob in ipairs(blobs) do
      out[index] = __xime_decode_candidate_blob(blob)
    end
    return out
  end
  local texts = __xime_context_candidates or {}
  local types = __xime_context_candidate_types or {}
  for index, text in ipairs(texts) do
    local kind = types[index] or "context"
    out[index] = Candidate(kind, 0, #tostring(text), tostring(text), "")
  end
  return out
end

local function __xime_make_static_menu(blobs, texts, types, selected)
  local menu = __xime_new_menu()
  local candidates = {}
  if type(blobs) == "table" and #blobs > 0 then
    for index, blob in ipairs(blobs) do
      candidates[index] = __xime_decode_candidate_blob(blob)
    end
  else
    for index, text in ipairs(texts or {}) do
      local kind = (types and types[index]) or "context"
      candidates[index] = Candidate(kind, 0, #tostring(text), tostring(text), "")
    end
  end
  rawset(menu, "_candidates", candidates)
  rawset(menu, "_exhausted", true)
  rawset(menu, "_selected_index", math.floor(tonumber(selected) or 0))
  return menu
end

local function __xime_make_lazy_menu(runtime_id, slot, count, selected)
  local menu = __xime_new_menu()
  rawset(menu, "_lazy_runtime", runtime_id or 0)
  rawset(menu, "_lazy_slot", slot or 0)
  rawset(menu, "_lazy_count", math.floor(tonumber(count) or 0))
  rawset(menu, "_selected_index", math.floor(tonumber(selected) or 0))
  return menu
end

local function __xime_make_context_menu()
  local menu = __xime_new_menu()
  rawset(menu, "_candidates", __xime_context_candidate_list())
  rawset(menu, "_exhausted", true)
  return menu
end

-- W3.2：KeyEvent/KeySequence 对齐 C++ `KeyEventReg`/`KeySequenceReg`。
-- 修饰键位掩码与 C++ `key_table.h`（X11）同源：Shift=1、Lock=2、
-- Control=4、Alt=8、Super=1<<26、Release=1<<30。谓词与 eq/lt 是纯位
-- 运算；repr/parse 走 native（X11 keysym 全表在 engine::key_table）。
local SHIFT_MASK, LOCK_MASK, CONTROL_MASK, ALT_MASK = 1, 2, 4, 8
local SUPER_MASK, RELEASE_MASK = 1 << 26, 1 << 30

local key_mt = {}
key_mt.__index = key_mt
function key_mt:repr()
  return __xime_key_repr(self.keycode, self.modifier)
end
function key_mt:to_string() return self:repr() end
function key_mt:ascii() return self.keycode end
function key_mt:eq(other)
  return other ~= nil and self.keycode == other.keycode and self.modifier == other.modifier
end
function key_mt:lt(other)
  if other == nil then return false end
  if self.keycode == other.keycode then return self.modifier < other.modifier end
  return self.keycode < other.keycode
end
function key_mt:release() return (self.modifier & RELEASE_MASK) ~= 0 end
function key_mt:ctrl() return (self.modifier & CONTROL_MASK) ~= 0 end
function key_mt:alt() return (self.modifier & ALT_MASK) ~= 0 end
function key_mt:shift() return (self.modifier & SHIFT_MASK) ~= 0 end
function key_mt:caps() return (self.modifier & LOCK_MASK) ~= 0 end
function key_mt:super() return (self.modifier & SUPER_MASK) ~= 0 end
function KeyEvent(first, modifier)
  if type(first) == "number" then
    return setmetatable({ keycode = first, modifier = modifier or 0 }, key_mt)
  end
  -- C++ `KeyEvent(string)`：经 Parse 解析；失败时 (0, 0)。
  local code, mods = __xime_key_from_repr(tostring(first or ""))
  return setmetatable({ keycode = code or 0, modifier = mods or 0 }, key_mt)
end

-- C++ `KeySequence`：vector<KeyEvent>，可打印字符直排、组合键 `{...}`。
local seq_mt = {}
seq_mt.__index = seq_mt
function seq_mt:repr() return __xime_keyseq_repr(self) end
function seq_mt:parse(text)
  local seq = __xime_keyseq_from_repr(tostring(text or ""))
  if not seq then return false end
  for i = #self, 1, -1 do self[i] = nil end
  for i, key in ipairs(seq) do self[i] = key end
  return true
end
-- C++ `toKeyEvent` 返回 KeyEvent 数组。
function seq_mt:toKeyEvent()
  local out = {}
  for i, key in ipairs(self) do
    out[i] = setmetatable({ keycode = key.keycode, modifier = key.modifier }, key_mt)
  end
  return out
end
function KeySequence(first)
  local seq = __xime_keyseq_from_repr(tostring(first or "")) or {}
  for _, key in ipairs(seq) do
    setmetatable(key, key_mt)
  end
  return setmetatable(seq, seq_mt)
end

Component = Component or {}
function Schema(schema_id)
  local id = tostring(schema_id or "")
  local cfg_id = __xime_schema_source(__xime_memory_id or 0, id)
  return __xime_schema_object(id, cfg_id)
end
local function __xime_component_ticket(engine, arg2, arg3, arg4)
  local schema, namespace, klass
  if arg4 ~= nil then
    schema, namespace, klass = arg2, arg3, arg4
  elseif arg3 ~= nil then
    schema, namespace, klass = engine and engine.schema or nil, arg2, arg3
  else
    return nil
  end
  if type(namespace) ~= "string" or type(klass) ~= "string" then return nil end
  local alias = nil
  local at = string.find(klass, "@", 1, true)
  if at ~= nil then
    alias = string.sub(klass, at + 1)
    klass = string.sub(klass, 1, at - 1)
  end
  if alias ~= nil and alias ~= "" then namespace = alias end
  return schema, namespace, klass
end

local function __xime_component_config(engine, schema)
  if type(schema) == "table" and type(schema.config) == "table" then
    return schema.config
  end
  if type(engine) == "table" and type(engine.schema) == "table"
    and type(engine.schema.config) == "table" then
    return engine.schema.config
  end
  return nil
end

local function __xime_component_config_string(config, path)
  if config == nil or type(config.get_string) ~= "function" then return nil end
  local ok, value = pcall(config.get_string, config, path)
  if not ok or value == nil then return nil end
  local text = tostring(value)
  if text == "" then return nil end
  return text
end

local function __xime_component_module_log(kind, klass)
  if log and log.error then
    log.error("error creating " .. tostring(kind) .. ": '" .. tostring(klass) .. "'")
  end
end

local processor_component_names = {
  ascii_composer = true, recognizer = true, key_binder = true, speller = true,
  punctuator = true, selector = true, navigator = true, express_editor = true,
  fluid_editor = true, chord_composer = true, predictor = true,
  t9_processor = true, lua_processor = true, shape_processor = true,
}
local segmentor_component_names = {
  ascii_segmentor = true, matcher = true, abc_segmentor = true,
  punct_segmentor = true, fallback_segmentor = true, affix_segmentor = true,
  t9_segmentor = true, lua_segmentor = true,
}
local filter_component_names = {
  simplifier = true, single_char_filter = true, uniquifier = true,
  reverse_lookup_filter = true, charset_filter = true, lua_filter = true,
  shape_filter = true, t9_filter = true,
}
local translator_component_names = {
  script_translator = true, table_translator = true, history_translator = true,
  reverse_lookup_translator = true, punct_translator = true, echo_translator = true,
  switch_translator = true, lua_translator = true, predict_translator = true,
  table_translator = true,
}

local translator_mt = {}
local translator_methods = {}
translator_mt.__index = function(self, key)
  if key == "namespace" or key == "name_space" then return rawget(self, "_namespace") end
  if key == "lang_name" then return rawget(self, "_dict_name") or "" end
  if key == "memorize_callback" then return rawget(self, "_memorize_callback") end
  if key == "translator" then return self end
  if key == "dict" or key == "user_dict" then
    local memory = rawget(self, "_memory")
    if memory == nil then
      memory = Memory(rawget(self, "_engine"), rawget(self, "_schema"), rawget(self, "_namespace"))
      rawset(self, "_memory", memory)
    end
    if key == "dict" then return rawget(memory, "_dict") end
    return rawget(memory, "_user_dict")
  end
  if key == "preedit_formatter" or key == "comment_formatter" then
    local props = rawget(self, "_props")
    if props[key] == nil then props[key] = Projection() end
    return props[key]
  end
  local method = translator_methods[key]
  if method ~= nil then return method end
  local props = rawget(self, "_props")
  if props[key] ~= nil then return props[key] end
  local defaults = rawget(self, "_defaults")
  return defaults[key]
end
translator_mt.__newindex = function(self, key, value)
  if key == "memorize_callback" then
    rawset(self, "_memorize_callback", value)
    return
  end
  rawget(self, "_props")[key] = value
end

function translator_methods:lookup_entries(code, predictive, limit)
  local id = __xime_memory_id or 0
  local encoded = nil
  local dict_name = rawget(self, "_dict_name")
  if dict_name ~= nil and dict_name ~= "" then
    encoded = __xime_named_dict_entries(id, dict_name, code, predictive and true or false, limit or 100)
  end
  if encoded == nil and (rawget(self, "_namespace") or "") ~= "" then
    encoded = __xime_named_dict_entries(id, rawget(self, "_namespace"), code, predictive and true or false, limit or 100)
  end
  if encoded == nil then
    encoded = __xime_dict_entries(id, code, predictive and true or false, limit or 100)
  end
  return __xime_decode_entries(encoded or "")
end

function translator_methods:query(code, seg)
  local text = tostring(code or "")
  local entries = self:lookup_entries(text, false, 100)
  if #entries == 0 then return nil end
  local start = seg and (seg.start or 0) or 0
  local end_ = seg and (seg._end or #text) or #text
  local kind = rawget(self, "_candidate_type") or "phrase"
  local cands = {}
  for _, entry in ipairs(entries) do
    local cand = Candidate(kind, start, end_, entry.text, entry.comment or "")
    cand.preedit = entry.preedit or ""
    cands[#cands + 1] = cand
  end
  return __xime_translation(cands)
end

function translator_methods:start_session() return true end
function translator_methods:finish_session() return true end
function translator_methods:discard_session() return true end
function translator_methods:disconnect()
  rawset(self, "_memory", nil)
  return true
end
function translator_methods:reload_user_dict_disabling_patterns() return true end
function translator_methods:set_memorize_callback(callback)
  if callback == nil then
    rawset(self, "_memorize_callback", nil)
    return true
  end
  if type(callback) ~= "function" then
    if log and log.warning then log.warning("set_memorize_callback expects a function") end
    return false
  end
  rawset(self, "_memorize_callback", callback)
  return true
end
function translator_methods:update_entry(entry, commits, prefix)
  if type(entry) ~= "table" then return false end
  local text = entry.text or rawget(entry, "_text") or ""
  local custom_code = entry.custom_code or rawget(entry, "_custom_code") or ""
  local code = rawget(entry, "__state") or entry
  local code_csv = ""
  local ok, encoded = pcall(__xime_code_csv, code._code or entry.code)
  if ok and encoded then code_csv = encoded end
  return __xime_user_update(__xime_memory_id or 0, tostring(text),
    tostring(custom_code), code_csv, tonumber(commits) or 0, tostring(prefix or "")) == true
end
function translator_methods:memorize(commit)
  local callback = rawget(self, "_memorize_callback")
  if callback ~= nil then
    local ok, result = pcall(callback, self, commit)
    if not ok then
      if log and log.error then
        log.error("Lua translator of " .. tostring(rawget(self, "_namespace")) .. ": memorize_callback error: " .. tostring(result))
      end
      return false
    end
    return result ~= false
  end
  return true
end

local function __xime_make_translator(engine, schema, namespace, klass)
  local base = klass
  local defaults = {
    max_homophones = 1, spelling_hints = 0, always_show_comments = false,
    enable_correction = false, max_phrase_length = 0, max_homographs = 1,
    enable_charset_filter = false, enable_encoder = false, enable_sentence = false,
    sentence_over_completion = false, encode_commit_history = false,
    delimiters = "'", tag = "abc", enable_completion = true,
    contextual_suggestions = false, strict_spelling = false, initial_quality = 0.0,
  }
  local config = __xime_component_config(engine, schema)
  local dict_name = __xime_component_config_string(config, namespace .. "/dictionary")
  if dict_name == nil and namespace == "translator" then
    dict_name = __xime_component_config_string(config, "translator/dictionary")
  end
  if dict_name == nil then dict_name = namespace end
  local candidate_type = base == "table_translator" and "table" or "phrase"
  return setmetatable({
    _engine = engine, _schema = schema, _namespace = namespace, _klass = base,
    _dict_name = dict_name, _candidate_type = candidate_type,
    _props = {}, _defaults = defaults, _memorize_callback = nil,
  }, translator_mt)
end

function Component.Translator(engine, arg2, arg3, arg4)
  local schema, namespace, klass = __xime_component_ticket(engine, arg2, arg3, arg4)
  if namespace == nil or klass == nil then return nil end
  return __xime_make_translator(engine, schema, namespace, klass)
end
Component.ScriptTranslator = Component.Translator
Component.TableTranslator = Component.Translator

local processor_mt = {}
local processor_methods = {}
processor_mt.__index = function(self, key)
  if key == "name_space" or key == "namespace" then return rawget(self, "_namespace") end
  return processor_methods[key]
end
processor_mt.__newindex = function() end
function processor_methods:process_key_event(key)
  local engine = rawget(self, "_engine")
  local ctx = engine and engine.context or nil
  if ctx == nil or key == nil then return 2 end
  local kc = tonumber(key.keycode) or 0
  local klass = rawget(self, "_klass")
  if klass == "speller" then
    if key:release() or key:ctrl() or key:alt() or key:super() then return 2 end
    if kc >= 0x20 and kc < 0x7f then
      ctx:push_input(string.char(kc))
      return 1
    end
    return 2
  elseif klass == "selector" then
    if key:release() or key:ctrl() or key:alt() or key:super() then return 2 end
    local index = nil
    if kc >= 0x31 and kc <= 0x39 then index = kc - 0x31
    elseif kc == 0x30 then index = 9 end
    if index == nil then return 2 end
    if ctx:select(index) then return 1 end
    return 2
  elseif klass == "express_editor" or klass == "fluid_editor" then
    if key:release() then return 2 end
    if kc == 0x20 then
      if ctx:has_menu() and ctx:confirm_current_selection() then return 1 end
      if ctx:commit() then return 1 end
      return 2
    elseif kc == 0xff0d or kc == 0xff8d then
      if ctx:commit() then return 1 end
      return 2
    elseif kc == 0xff08 then
      if ctx:pop_input(1) then return 1 end
      return 2
    end
    return 2
  end
  return 2
end
function Component.Processor(engine, arg2, arg3, arg4)
  local schema, namespace, klass = __xime_component_ticket(engine, arg2, arg3, arg4)
  if namespace == nil or klass == nil then return nil end
  if not processor_component_names[klass] then
    __xime_component_module_log("Processor", klass)
    return nil
  end
  return setmetatable({
    _engine = engine, _schema = schema, _namespace = namespace, _klass = klass,
  }, processor_mt)
end

local segmentor_mt = {}
local segmentor_methods = {}
segmentor_mt.__index = function(self, key)
  if key == "name_space" or key == "namespace" then return rawget(self, "_namespace") end
  return segmentor_methods[key]
end
segmentor_mt.__newindex = function() end
function segmentor_methods:proceed(segmentation)
  if segmentation == nil then return false end
  return true
end
function Component.Segmentor(engine, arg2, arg3, arg4)
  local schema, namespace, klass = __xime_component_ticket(engine, arg2, arg3, arg4)
  if namespace == nil or klass == nil then return nil end
  if not segmentor_component_names[klass] then
    __xime_component_module_log("Segmentor", klass)
    return nil
  end
  return setmetatable({
    _engine = engine, _schema = schema, _namespace = namespace, _klass = klass,
  }, segmentor_mt)
end

local filter_mt = {}
local filter_methods = {}
filter_mt.__index = function(self, key)
  if key == "name_space" or key == "namespace" then return rawget(self, "_namespace") end
  return filter_methods[key]
end
filter_mt.__newindex = function() end
function filter_methods:applies_to_segment(segment)
  if segment == nil then return false end
  return true
end
function filter_methods:apply(input, candidates)
  if input == nil then return nil end
  local klass = rawget(self, "_klass")
  if klass == "single_char_filter" then
    local leading, trailing = {}, {}
    for cand in input:iter() do
      if utf8.len(cand.text) == 1 then
        leading[#leading + 1] = cand
      else
        trailing[#trailing + 1] = cand
      end
    end
    local out = {}
    for _, cand in ipairs(leading) do out[#out + 1] = cand end
    for _, cand in ipairs(trailing) do out[#out + 1] = cand end
    return __xime_translation(out)
  elseif klass == "uniquifier" then
    local out, seen = {}, {}
    for cand in input:iter() do
      if not seen[cand.text] then
        seen[cand.text] = true
        out[#out + 1] = cand
      end
    end
    return __xime_translation(out)
  end
  return input
end
function Component.Filter(engine, arg2, arg3, arg4)
  local schema, namespace, klass = __xime_component_ticket(engine, arg2, arg3, arg4)
  if namespace == nil or klass == nil then return nil end
  if not filter_component_names[klass] then
    __xime_component_module_log("Filter", klass)
    return nil
  end
  return setmetatable({
    _engine = engine, _schema = schema, _namespace = namespace, _klass = klass,
  }, filter_mt)
end

function Switcher(engine)
  local config = Config()
  local switcher = {
    engine = engine, attached_engine = engine, user_config = config,
    active = false, schema_id = engine and engine.schema and engine.schema.schema_id or nil,
  }
  function switcher:is_auto_save() return true end
  function switcher:process_key() return false end
  function switcher:select_next_schema() end
  function switcher:refresh_menu() end
  function switcher:activate() self.active = true end
  function switcher:deactivate() self.active = false end
  function switcher:switch_schema(schema_id) self.schema_id = schema_id end
  function switcher:get_schema() return Schema(self.schema_id) end
  function switcher:get_schema_list() return {} end
  return switcher
end

function __xime_decode_entries(encoded)
  local tokens = __xime_wire_tokens(tostring(encoded or ""))
  local out = {}
  local index = 1
  while index <= #tokens do
    local entry
    entry, index = __xime_decode_entry_at(tokens, index)
    out[#out + 1] = entry
  end
  return out
end

-- W3.5：C++ `DictEntryIteratorReg` / `UserDictEntryIteratorReg` 影子对象：
-- 只有 `iter()` 方法与 `exhausted`/`size` 属性（无 peek/next 扩展方法）。
-- `iter()` 返回 (next_func, iterator) 两个值，供通用 for 直接使用。
local entry_iterator_mt = {
  __index = function(self, key)
    local iterator = self
    if key == "exhausted" then return rawget(iterator, "_exhausted") end
    if key == "size" then return #(rawget(iterator, "_entries") or {}) end
    if key == "iter" then
      return function(state)
        return function(iterator_state, _control)
          if rawget(iterator_state, "_exhausted") then return nil end
          local entries = rawget(iterator_state, "_entries") or {}
          local index = rawget(iterator_state, "_index") or 1
          local entry = entries[index]
          rawset(iterator_state, "_index", index + 1)
          if index + 1 > #entries then rawset(iterator_state, "_exhausted", true) end
          return entry
        end, state
      end
    end
    return nil
  end,
  __newindex = function() end,
}

function __xime_make_entry_iterator(entries)
  entries = entries or {}
  return setmetatable({
    _entries = entries,
    _index = 1,
    _exhausted = #entries == 0,
  }, entry_iterator_mt)
end

-- ---- Dictionary / UserDictionary 影子对象（W3.5） ----
local dict_mt = {}
local userdict_mt = {}
local function __xime_language_component(name)
  local text = tostring(name or "")
  local dot = string.find(text, ".", 1, true)
  if dot ~= nil and dot ~= 1 then return string.sub(text, 1, dot - 1) end
  return text
end
local function __xime_code_csv(code)
  if type(code) ~= "table" then error("Code expected") end
  local items = rawget(code, "_items")
  if type(items) ~= "table" then error("Code expected") end
  local parts = {}
  for index, value in ipairs(items) do
    parts[index] = tostring(math.floor(tonumber(value) or 0))
  end
  return table.concat(parts, ",")
end
local function __xime_decode_entry_blob(blob)
  return __xime_decode_entries(blob)
end
local function __xime_dict_lookup_entries(id, code, predictive, limit)
  local count, blob = __xime_dict_lookup(id, code, predictive, limit)
  return tonumber(count) or 0, __xime_decode_entry_blob(blob or "")
end
local function __xime_make_dictionary(id, display_name)
  return setmetatable({ _id = id, _name = display_name or "" }, dict_mt)
end
local function __xime_make_user_dict(id, display_name)
  return setmetatable({ _id = id, _name = display_name or "" }, userdict_mt)
end
dict_mt.__index = function(self, key)
  local id = rawget(self, "_id") or 0
  if key == "lookup_words" then
    return function(dictionary, code, predictive, limit)
      local _, entries = __xime_dict_lookup_entries(
        rawget(dictionary, "_id") or 0, tostring(code or ""),
        predictive and true or false, tonumber(limit) or 0)
      return __xime_make_entry_iterator(entries)
    end
  end
  if key == "decode" then
    return function(dictionary, code)
      local csv = __xime_code_csv(code)
      local blob = id ~= 0 and __xime_dict_decode(id, csv) or ""
      return __xime_wire_tokens(tostring(blob or ""))
    end
  end
  if key == "name" then
    local present, info_name = __xime_dict_info(id)
    if present and info_name ~= "" then return info_name end
    return rawget(self, "_name") or ""
  end
  if key == "loaded" then
    local present, _, loaded = __xime_dict_info(id)
    return present == true and loaded == true
  end
  return nil
end
dict_mt.__newindex = function() end
userdict_mt.__index = function(self, key)
  local id = rawget(self, "_id") or 0
  if key == "lookup_words" then
    return function(user_dict, code, predictive, limit)
      local blob = id ~= 0 and __xime_user_lookup(id, tostring(code or ""),
        predictive and true or false, tonumber(limit) or 0) or ""
      return __xime_make_entry_iterator(__xime_decode_entry_blob(blob))
    end
  end
  if key == "update_entry" then
    return function(user_dict, entry, commits, prefix, lang_name)
      if tostring(lang_name or "") ~= user_dict.name then return false end
      return __xime_user_update_entry(user_dict, entry, commits, prefix)
    end
  end
  if key == "name" then
    local present, info_name = __xime_user_info(id)
    if present and info_name ~= "" then return info_name end
    return rawget(self, "_name") or ""
  end
  if key == "loaded" then
    local present, _, loaded = __xime_user_info(id)
    return present == true and loaded == true
  end
  if key == "tick" then
    local present, _, _, tick = __xime_user_info(id)
    if not present then return 0 end
    return tonumber(tick) or 0
  end
  return nil
end
userdict_mt.__newindex = function() end
function __xime_user_update_entry(user_dict, entry, commits, prefix)
  local id = rawget(user_dict, "_id") or 0
  if id == 0 then return false end
  local normalized = __xime_ensure_entry(entry)
  local code_items = rawget(normalized, "_code")
  local code_csv = ""
  if type(code_items) == "table" then
    local items = rawget(code_items, "_items") or {}
    local parts = {}
    for index, value in ipairs(items) do
      parts[index] = tostring(math.floor(tonumber(value) or 0))
    end
    code_csv = table.concat(parts, ",")
  end
  return __xime_user_update(id, tostring(rawget(normalized, "_text") or ""),
    tostring(rawget(normalized, "_custom_code") or ""), code_csv,
    math.floor(tonumber(commits) or 0), tostring(prefix or "")) == true
end
-- W3.5：C++ `MemoryReg` 影子对象。
local memory_mt = {}
memory_mt.__index = function(self, key)
  if key == "lang_name" then
    local user = rawget(self, "_user_dict")
    if user ~= nil then return user.name end
    local dict = rawget(self, "_dict")
    if dict ~= nil then return __xime_language_component(dict.name) end
    return ""
  end
  if key == "dict" then return rawget(self, "_dict") end
  if key == "user_dict" then return rawget(self, "_user_dict") end
  return memory_mt[key]
end
memory_mt.__newindex = function() end
function memory_mt:dict_lookup(code, predictive, limit)
  local dict = rawget(self, "_dict")
  local matched = 0
  local entries = {}
  if dict ~= nil and dict.loaded then
    matched, entries = __xime_dict_lookup_entries(rawget(dict, "_id") or 0,
      tostring(code or ""), predictive and true or false, tonumber(limit) or 0)
  end
  rawset(self, "_iter", __xime_make_entry_iterator(entries))
  return matched > 0
end
function memory_mt:user_lookup(code, predictive)
  local user = rawget(self, "_user_dict")
  local entries = {}
  if user ~= nil and user.loaded then
    local id = rawget(user, "_id") or 0
    local blob = __xime_user_lookup(id, tostring(code or ""),
      predictive and true or false, 0) or ""
    entries = __xime_decode_entry_blob(blob)
  end
  rawset(self, "_uter", __xime_make_entry_iterator(entries))
  return #entries > 0
end
function memory_mt:dictiter_lookup(code, predictive, limit)
  self:dict_lookup(code, predictive, limit)
  return rawget(self, "_iter")
end
function memory_mt:useriter_lookup(code, predictive)
  self:user_lookup(code, predictive)
  return rawget(self, "_uter")
end
function memory_mt:memorize(func)
  rawset(self, "_memorize_callback", func)
end
function memory_mt:decode(code)
  local dict = rawget(self, "_dict")
  if dict == nil or not dict.loaded then return {} end
  local csv = __xime_code_csv(code)
  local blob = __xime_dict_decode(rawget(dict, "_id") or 0, csv)
  return __xime_wire_tokens(tostring(blob or ""))
end
function memory_mt:iter_dict()
  local iterator = rawget(self, "_iter")
  if iterator == nil then return end
  return iterator:iter()
end
function memory_mt:iter_user()
  local iterator = rawget(self, "_uter")
  if iterator == nil then return end
  return iterator:iter()
end
function memory_mt:update_userdict(entry, commits, prefix)
  local user = rawget(self, "_user_dict")
  if user == nil or not user.loaded then return false end
  return __xime_user_update_entry(user, entry, commits, prefix)
end
function memory_mt:update_entry(entry, commits, prefix, lang_name)
  local user = rawget(self, "_user_dict")
  if user == nil or not user.loaded then return false end
  if tostring(lang_name or "") ~= self.lang_name then return false end
  return __xime_user_update_entry(user, entry, commits, prefix)
end
function memory_mt:update_candidate(candidate, commits)
  local user = rawget(self, "_user_dict")
  if user == nil or not user.loaded then return false end
  local state = __xime_state_of(candidate)
  if state == nil then return false end
  local count = tonumber(commits) or 1
  local result = false
  for _, item in ipairs(__xime_genuine_states(state)) do
    if item._class == "Sentence" then
      if tostring(item._lang or "") == self.lang_name then
        -- C++ 原文在 components 循环里更新的是整句 entry（上游怪癖，照抄）。
        for _ in ipairs(item._components or {}) do
          result = __xime_user_update_entry(user, item._entry, count, "")
            or result
        end
      end
    elseif item._class == "Phrase" then
      if tostring(item._lang or "") == self.lang_name then
        result = __xime_user_update_entry(user, item._entry, count, "") or result
      end
    end
  end
  return result
end
function memory_mt:start_session()
  local user = rawget(self, "_user_dict")
  if user == nil then return false end
  return __xime_user_transaction(rawget(user, "_id") or 0, "start") == true
end
function memory_mt:finish_session()
  local user = rawget(self, "_user_dict")
  if user == nil then return false end
  return __xime_user_transaction(rawget(user, "_id") or 0, "finish") == true
end
function memory_mt:discard_session()
  local user = rawget(self, "_user_dict")
  if user == nil then return false end
  return __xime_user_transaction(rawget(user, "_id") or 0, "discard") == true
end
function memory_mt:disconnect()
  rawset(self, "_dict", nil)
  rawset(self, "_user_dict", nil)
end

-- W3.3：Spans 影子对象对齐 C++ `SpansReg`（translator_commons.h 的
-- `Spans`）。内部按升序去重顶点表存储；`count`/`vertices`/`_start`/`_end`
-- 是属性（C++ `vars_get`，原影子写成方法且多出 `iter`）；方法
-- add_span/add_spans/add_vertex/previous_stop/next_stop/has_vertex/
-- count_between/clear。
local spans_mt = {}
local function __xime_spans_vertices(self)
  return rawget(self, "_vertices") or {}
end
local function __xime_spans_add_vertex(vertices, vertex)
  local count = #vertices
  if count == 0 or vertices[count] < vertex then
    vertices[count + 1] = vertex
    return
  end
  -- 升序去重插入（C++ AddVertex：lower_bound 找位置，已存在则忽略）。
  local low, high = 1, count
  while low <= high do
    local middle = (low + high) // 2
    local value = vertices[middle]
    if value < vertex then
      low = middle + 1
    elseif value > vertex then
      high = middle - 1
    else
      return
    end
  end
  table.insert(vertices, low, vertex)
end
function spans_mt.__index(self, key)
  if key == "count" then
    local count = #__xime_spans_vertices(self)
    if count == 0 then return 0 end
    return count - 1
  end
  if key == "_start" then
    local vertices = __xime_spans_vertices(self)
    return vertices[1] or 0
  end
  if key == "_end" then
    local vertices = __xime_spans_vertices(self)
    return vertices[#vertices] or 0
  end
  if key == "vertices" then
    local out = {}
    for index, vertex in ipairs(__xime_spans_vertices(self)) do out[index] = vertex end
    return out
  end
  local method = spans_mt[key]
  if method ~= nil then return method end
  return rawget(self, key)
end
function spans_mt.__newindex(self, key, value)
  if key == "vertices" then
    if type(value) ~= "table" then
      error("bad argument #2 to set_vertices (table expected, got " .. type(value) .. ")")
    end
    local vertices = {}
    for _, vertex in ipairs(value) do
      local number = tonumber(vertex)
      if number ~= nil and number >= 0 then
        __xime_spans_add_vertex(vertices, math.floor(number))
      end
    end
    rawset(self, "_vertices", vertices)
    return
  end
  rawset(self, key, value)
end
function spans_mt:add_vertex(vertex)
  local number = tonumber(vertex)
  if number == nil then return end
  __xime_spans_add_vertex(__xime_spans_vertices(self), math.floor(number))
end
function spans_mt:add_span(start, end_)
  self:add_vertex(start)
  self:add_vertex(end_)
end
function spans_mt:add_spans(other)
  if other == nil then return end
  local source = other
  if type(other) == "table" then
    local internal = rawget(other, "_vertices")
    if internal ~= nil then
      source = internal
    else
      local property = rawget(other, "vertices")
      if type(property) == "table" then source = property end
    end
  end
  for _, vertex in ipairs(source) do self:add_vertex(vertex) end
end
function spans_mt:clear()
  rawset(self, "_vertices", {})
end
function spans_mt:previous_stop(caret_pos)
  local position = math.floor(tonumber(caret_pos) or 0)
  local vertices = __xime_spans_vertices(self)
  for index = #vertices, 1, -1 do
    if vertices[index] < position then return vertices[index] end
  end
  return position
end
function spans_mt:next_stop(caret_pos)
  local position = math.floor(tonumber(caret_pos) or 0)
  for _, vertex in ipairs(__xime_spans_vertices(self)) do
    if vertex > position then return vertex end
  end
  return position
end
function spans_mt:has_vertex(vertex)
  local number = tonumber(vertex)
  if number == nil then return false end
  number = math.floor(number)
  for _, candidate in ipairs(__xime_spans_vertices(self)) do
    if candidate == number then return true end
    if candidate > number then return false end
  end
  return false
end
function spans_mt:count_between(start, end_pos)
  local from = math.floor(tonumber(start) or 0)
  local to = math.floor(tonumber(end_pos) or 0)
  local count = 0
  for _, vertex in ipairs(__xime_spans_vertices(self)) do
    if vertex > from and vertex <= to then count = count + 1 end
  end
  return count
end
function Spans()
  return setmetatable({ _vertices = {} }, spans_mt)
end

local reverse_mt = {}
reverse_mt.__index = reverse_mt
function reverse_mt:lookup(text)
  return __xime_reverse_lookup_db(self._id, tostring(text or ""), false) or ""
end
function reverse_mt:lookup_stems(text)
  return __xime_reverse_lookup_db(self._id, tostring(text or ""), true) or ""
end
local function __xime_make_reverse(id)
  if not id or id == 0 then return nil end
  return setmetatable({ _id = id }, reverse_mt)
end
function ReverseLookup(dict_name)
  return __xime_make_reverse(
    __xime_reverse_lookup_new(__xime_memory_id or 0, tostring(dict_name or "")))
end
function ReverseDb(file)
  return __xime_make_reverse(
    __xime_reverse_db_new(__xime_memory_id or 0, tostring(file or "")))
end

local opencc_mt = {}
opencc_mt.__index = opencc_mt
function opencc_mt:convert(text)
  return __xime_opencc_convert(self._id, tostring(text or ""))
end
function opencc_mt:convert_text(text) return self:convert(text) end
function opencc_mt:random_convert_text(text)
  return __xime_opencc_random_convert_text(self._id, tostring(text or ""))
end
function opencc_mt:convert_word(text)
  return __xime_opencc_convert_word(self._id, tostring(text or ""))
end
function Opencc(filename)
  local id = __xime_opencc_new and
    __xime_opencc_new(__xime_memory_id or 0, tostring(filename or "")) or 0
  if not id or id == 0 then return nil end
  return setmetatable({ _id = id }, opencc_mt)
end
OpenCC = Opencc

local regex_mt = {}
regex_mt.__index = regex_mt
function regex_mt:find(text)
  return __xime_regex_find(self._id, tostring(text or ""))
end
function regex_mt:match(text)
  return self:find(text)
end
function regex_mt:is_match(text)
  return __xime_regex_match(self._id, tostring(text or "")) == true
end
function Regex(pattern)
  local id = __xime_regex_new(tostring(pattern or ""))
  if not id or id == 0 then return nil end
  return setmetatable({ _id = id }, regex_mt)
end

-- W3.6：UserDb / LevelDb / TableDb / DbAccessor 对齐 `types_ext.cc`
-- 的 `UserDbReg` / `DbAccessorReg`（真实 LevelDB / plain_userdb 文件）。
local db_accessor_mt = {}
db_accessor_mt.__index = db_accessor_mt
function db_accessor_mt:reset()
  return __xime_userdb_accessor_reset(self._id) == true
end
function db_accessor_mt:jump(key)
  return __xime_userdb_accessor_jump(self._id, tostring(key or "")) == true
end
function db_accessor_mt:iter()
  local accessor_id = self._id
  local function next_record()
    local key, value = __xime_userdb_accessor_next(accessor_id)
    return key, value
  end
  return next_record, self
end

local userdb_mt = {}
userdb_mt.__index = function(self, key)
  if key == "name" or key == "file_name" or key == "_loaded"
      or key == "read_only" or key == "disabled" then
    local name, file_name, loaded, read_only, disabled =
      __xime_userdb_info(rawget(self, "_id"))
    if key == "name" then return name end
    if key == "file_name" then return file_name end
    if key == "_loaded" then return loaded end
    if key == "read_only" then return read_only end
    return disabled
  end
  return userdb_mt[key]
end
userdb_mt.__newindex = function() end
function userdb_mt:open()
  return __xime_userdb_open(self._id) == true
end
function userdb_mt:open_read_only()
  return __xime_userdb_open_read_only(self._id) == true
end
function userdb_mt:close()
  return __xime_userdb_close(self._id) == true
end
function userdb_mt:query(prefix)
  local accessor_id = __xime_userdb_query(self._id, tostring(prefix or ""))
  if not accessor_id or accessor_id == 0 then return nil end
  return setmetatable({ _id = accessor_id }, db_accessor_mt)
end
function userdb_mt:fetch(key)
  return __xime_userdb_fetch(self._id, tostring(key))
end
function userdb_mt:update(key, value)
  return __xime_userdb_update(self._id, tostring(key), tostring(value)) == true
end
function userdb_mt:erase(key)
  return __xime_userdb_erase(self._id, tostring(key)) == true
end
function userdb_mt:loaded()
  return __xime_userdb_loaded(self._id) == true
end
function userdb_mt:disable()
  __xime_userdb_disable(self._id)
end
function userdb_mt:enable()
  __xime_userdb_enable(self._id)
end

function UserDb(name, db_class)
  if name == nil then
    error("bad argument #1 to 'UserDb' (string expected, got no value)", 2)
  end
  if db_class == nil then
    error("bad argument #2 to 'UserDb' (string expected, got no value)", 2)
  end
  local id = __xime_userdb_new(__xime_memory_id or 0, tostring(name or ""),
    tostring(db_class))
  if not id or id == 0 then return nil end
  return setmetatable({ _id = id }, userdb_mt)
end
function LevelDb(name) return UserDb(name, "userdb") end
function TableDb(name) return UserDb(name, "plain_userdb") end

local commit_notifier_mt = {}
commit_notifier_mt.__index = commit_notifier_mt
function commit_notifier_mt:connect(callback)
  if type(callback) ~= "function" then return nil end
  local entry = { callback = callback, connected = true }
  self._callbacks[#self._callbacks + 1] = entry
  return {
    disconnect = function()
      entry.connected = false
    end,
  }
end
function commit_notifier_mt:call(text)
  for _, entry in ipairs(self._callbacks) do
    if entry.connected then
      local ok, err = pcall(entry.callback, { text = text })
      if not ok and log and log.error then
        log.error("Context::Notifier error(2): " .. tostring(err))
      end
    end
  end
end
function __xime_fire_commit(text)
  for _, notifier in pairs(__xime_commit_notifiers or {}) do
    notifier:call(text)
  end
end

function Memory(engine, schema, namespace)
  local ns = "translator"
  if namespace ~= nil then ns = tostring(namespace) end
  local config = nil
  if type(schema) == "table" and type(schema.config) == "table" then
    config = schema.config
  end
  local function config_string(path)
    if config == nil or type(config.get_string) ~= "function" then return nil end
    local value = config:get_string(path)
    if value == nil then return nil end
    return tostring(value)
  end
  local function config_bool(path)
    if config == nil or type(config.get_bool) ~= "function" then return true end
    local value = config:get_bool(path)
    if value == nil then return true end
    return value == true
  end
  local id = __xime_memory_id or 0
  local dict = nil
  local dict_name = config_string(ns .. "/dictionary")
  if dict_name ~= nil and dict_name ~= "" then
    local present, native_name, loaded = __xime_dict_info(id)
    if present and loaded and (native_name == "" or native_name == dict_name) then
      dict = __xime_make_dictionary(id, dict_name)
    end
  end
  local user = nil
  if config_bool(ns .. "/enable_user_dict") then
    local raw_name = config_string(ns .. "/user_dict")
    if raw_name == nil or raw_name == "" then raw_name = dict_name end
    if raw_name ~= nil and raw_name ~= "" then
      local user_name = __xime_language_component(raw_name)
      local present, native_name = __xime_user_info(id)
      if present and (native_name == "" or native_name == user_name) then
        user = __xime_make_user_dict(id, user_name)
      end
    end
  end
  local m = setmetatable({
    engine = engine, schema = schema, namespace = ns,
    _dict = dict, _user_dict = user, _iter = nil, _uter = nil,
    _memorize_callback = nil,
  }, memory_mt)
  __xime_memories = __xime_memories or {}
  __xime_memories[#__xime_memories + 1] = m
  return m
end

-- W3.3：Segment / Segmentation / Composition 影子对象，对齐 C++
-- `SegmentReg`/`SegmentationReg`/`CompositionReg`（segmentation.h/
-- composition.h）。Composition 继承 Segmentation（C++ `: public
-- Segmentation`），`toSegmentation()` 返回自身即可调 Segmentation 方法。
local SEGMENT_STATUS_RANK = { kVoid = 0, kGuess = 1, kSelected = 2, kConfirmed = 3 }

local segment_mt = {}
function segment_mt.__index(self, key)
  if key == "start" then return rawget(self, "_start") end
  if key == "prompt" then return rawget(self, "_prompt") or "" end
  if key == "tags" then return __xime_copy_set(rawget(self, "_tags")) end
  local method = segment_mt[key]
  if method ~= nil then return method end
  return rawget(self, key)
end
function segment_mt.__newindex(self, key, value)
  if key == "start" then
    rawset(self, "_start", value)
  elseif key == "tags" then
    rawset(self, "_tags", __xime_tag_set(value))
  elseif key == "prompt" then
    local text = tostring(value or "")
    rawset(self, "_prompt", text)
    if __xime_attached and rawget(self, "_attached_segment") then
      local start = rawget(self, "_start") or 0
      local end_ = rawget(self, "_end") or start
      __xime_push_ctx_op("segment_prompt",
        tostring(start) .. ":" .. tostring(end_), text)
    end
  else
    rawset(self, key, value)
  end
end

-- 内部写 tag 用（C++ 侧没有对应方法；影子内部绕过值拷贝语义）。
function __xime_seg_add_tag(segment, tag)
  local tags = rawget(segment, "_tags")
  if tags == nil then
    tags = Set()
    rawset(segment, "_tags", tags)
  end
  tags[tag] = true
end

-- C++ `Segment(start, end)`：status 默认 kVoid、length = end - start。
function __xime_new_segment(start_pos, end_pos, status)
  local start = tonumber(start_pos) or 0
  local end_ = tonumber(end_pos)
  if end_ == nil then end_ = start end
  return setmetatable({
    _start = start,
    _end = end_,
    length = end_ - start,
    status = status or "kVoid",
    _tags = Set(),
    selected_index = 0,
    _prompt = "",
  }, segment_mt)
end

function Segment(start_pos, end_pos)
  return __xime_new_segment(start_pos, end_pos)
end

-- 纯表段（脚本直接塞进 `composition.segments` 的 `{ start = 0, _end = 2 }`）
-- 规范化为 Segment 对象（原位加 metatable）。
function __xime_as_segment(segment)
  if type(segment) ~= "table" then return segment end
  if getmetatable(segment) == segment_mt then return segment end
  local start = rawget(segment, "_start")
  if start == nil then start = rawget(segment, "start") or 0 end
  local end_ = rawget(segment, "_end")
  if end_ == nil then
    local bare = rawget(segment, "end")
    if bare == nil then end_ = start else end_ = bare end
  end
  segment.start = nil
  segment._start = start
  segment._end = end_
  if segment.length == nil then segment.length = end_ - start end
  if segment.status == nil then segment.status = "kGuess" end
  local raw_tags = rawget(segment, "tags")
  segment.tags = nil
  rawset(segment, "_tags", __xime_tag_set(raw_tags))
  if segment.selected_index == nil then segment.selected_index = 0 end
  if segment.prompt == nil then segment.prompt = "" end
  return setmetatable(segment, segment_mt)
end

function __xime_copy_segment(segment)
  local source = __xime_as_segment(segment)
  local copy = __xime_new_segment(source._start or 0, source._end or 0, source.status)
  copy.length = source.length
  copy.selected_index = source.selected_index or 0
  copy.prompt = source.prompt or ""
  copy.menu = rawget(source, "menu")
  rawset(copy, "_tags", __xime_copy_set(rawget(source, "_tags")))
  return copy
end

-- C++ `Segment::Clear`：只清 status/tags/menu/selected_index/prompt。
function segment_mt:clear()
  self.status = "kVoid"
  rawset(self, "_tags", Set())
  self.menu = nil
  self.selected_index = 0
  self.prompt = ""
end
-- C++ `Segment::Close`：选中候选只覆盖部分段时收窄 end 并加 partial 标签。
function segment_mt:close()
  local cand = self:get_selected_candidate()
  if cand ~= nil then
    local cand_end = cand._end
    if cand_end == nil then cand_end = cand["end"] end
    if type(cand_end) == "number" and cand_end < (self._end or 0) then
      self._end = cand_end
      __xime_seg_add_tag(self, "partial")
    end
  end
end
-- C++ `Segment::Reopen(caret_pos)`。
function segment_mt:reopen(caret_pos)
  if (SEGMENT_STATUS_RANK[self.status] or 0) < SEGMENT_STATUS_RANK.kSelected then
    return false
  end
  local original_end_pos = (self._start or 0) + (self.length or 0)
  if original_end_pos == caret_pos then
    if (self._end or 0) < original_end_pos then
      self._end = original_end_pos
      local tags = rawget(self, "_tags")
      if tags ~= nil then tags["partial"] = nil end
    end
    self.status = "kGuess"
  else
    self.status = "kVoid"
  end
  return true
end
function segment_mt:has_tag(tag)
  local tags = rawget(self, "_tags")
  return tags ~= nil and tags[tag] == true
end
-- C++ `Segment::GetCandidateAt`：menu 为空返回 nil；否则查 menu。
function segment_mt:get_candidate_at(index)
  local menu = rawget(self, "menu")
  if menu == nil then return nil end
  if type(menu.get_candidate_at) == "function" then return menu:get_candidate_at(index) end
  return nil
end
function segment_mt:get_selected_candidate()
  return self:get_candidate_at(self.selected_index or 0)
end
function segment_mt:active_text(text)
  local text = tostring(text or "")
  local start = self._start or 0
  local end_ = self._end or 0
  if end_ < start then return "" end
  return string.sub(text, start + 1, end_)
end
-- C++ `SegmentReg::spans`：选中候选的 genuine 是 Phrase（含 Sentence）时
-- 先加 phrase spans，再加本段（非 Phrase 候选不贡献候选 spans）。
function segment_mt:spans()
  local spans = Spans()
  local cand = self:get_selected_candidate()
  if cand ~= nil then
    local genuine = __xime_genuine_state(__xime_candidate_state(cand))
    if genuine ~= nil and (genuine._class == "Phrase" or genuine._class == "Sentence") then
      for _, vertex in ipairs(genuine._spans or {}) do
        spans:add_vertex(vertex)
      end
    end
  end
  for _, vertex in ipairs(rawget(self, "_engine_spans") or {}) do
    spans:add_vertex(vertex)
  end
  spans:add_span(self._start or 0, self._end or 0)
  return spans
end

local segmentation_mt = {}
function segmentation_mt.__index(self, key)
  if key == "input" then return rawget(self, "_input") or "" end
  if key == "size" then return #(rawget(self, "segments") or {}) end
  local method = segmentation_mt[key]
  if method ~= nil then return method end
  return rawget(self, key)
end
function segmentation_mt.__newindex(self, key, value)
  if key == "input" then
    segmentation_mt.reset_input(self, value)
    return
  end
  rawset(self, key, value)
end

function segmentation_mt:empty() return #self.segments == 0 end
function segmentation_mt:back()
  local segment = self.segments[#self.segments]
  if segment == nil then return nil end
  return __xime_as_segment(segment)
end
function segmentation_mt:pop_back()
  if #self.segments > 0 then table.remove(self.segments) end
end
-- C++ `Segmentation::Reset(string)`：保留已确认段，去掉变更位置之后的段。
function segmentation_mt:reset_input(new_input)
  new_input = tostring(new_input or "")
  local old_input = rawget(self, "_input") or ""
  local diff_pos = 0
  local limit = math.min(#old_input, #new_input)
  while diff_pos < limit and
    string.byte(old_input, diff_pos + 1) == string.byte(new_input, diff_pos + 1) do
    diff_pos = diff_pos + 1
  end
  local disposed = 0
  while #self.segments > 0 do
    local last = self.segments[#self.segments]
    local last_end = rawget(last, "_end")
    if last_end == nil then last_end = 0 end
    if last_end > diff_pos then
      self.segments[#self.segments] = nil
      disposed = disposed + 1
    else
      break
    end
  end
  if disposed > 0 then self:forward() end
  rawset(self, "_input", new_input)
end
-- C++ `Segmentation::Reset(size_t)`：只缩减不扩容。
function segmentation_mt:reset_length(length)
  local count = math.floor(tonumber(length) or 0)
  if count < 0 then count = 0 end
  if count >= #self.segments then return end
  for index = #self.segments, count + 1, -1 do self.segments[index] = nil end
end
-- C++ `Segmentation::AddSegment`：左对齐约束 + 长覆盖短 + 等长合并 tags。
-- 兼容旧夹具的简写 `add_segment(start, end, tags)`（直接追加）。
function segmentation_mt:add_segment(segment, end_pos, tags)
  if type(segment) == "number" then
    local start = segment
    local stop = end_pos
    if stop == nil then stop = #(rawget(self, "_input") or "") end
    local created = __xime_new_segment(start, stop, "kVoid")
    created.tags = __xime_tag_set(tags)
    self.segments[#self.segments + 1] = created
    if self._attached_composition and __xime_attached then
      local names = {}
      for key in pairs(rawget(created, "_tags") or {}) do names[#names + 1] = tostring(key) end
      table.sort(names)
      __xime_push_ctx_op("add_segment",
        tostring(start) .. ":" .. tostring(stop), table.concat(names, ","))
    end
    return true
  end
  if type(segment) ~= "table" then return false end
  local incoming = __xime_as_segment(segment)
  if (incoming._start or 0) ~= self:get_current_start_position() then return false end
  if self._attached_composition and __xime_attached then
    local names = {}
    for key in pairs(rawget(incoming, "_tags") or {}) do names[#names + 1] = tostring(key) end
    table.sort(names)
    __xime_push_ctx_op("add_segment",
      tostring(incoming._start or 0) .. ":" .. tostring(incoming._end or 0),
      table.concat(names, ","))
  end
  local last = self.segments[#self.segments]
  if last == nil then
    self.segments[1] = __xime_copy_segment(incoming)
    return true
  end
  last = __xime_as_segment(last)
  local last_end = last._end or 0
  local incoming_end = incoming._end or 0
  if last_end < incoming_end then
    self.segments[#self.segments] = __xime_copy_segment(incoming)
  elseif last_end == incoming_end then
    local merged = Set()
    for key in pairs(last.tags or {}) do merged[key] = true end
    for key in pairs(incoming.tags or {}) do merged[key] = true end
    last.tags = merged
  end
  return true
end
-- C++ `Segmentation::Forward`：为下一轮追加空段。
function segmentation_mt:forward()
  local last = self.segments[#self.segments]
  if last == nil then return false end
  local last_start = last._start or 0
  local last_end = last._end or 0
  if last_start == last_end then return false end
  self.segments[#self.segments + 1] = __xime_new_segment(last_end, last_end, "kVoid")
  return true
end
-- C++ `Segmentation::Trim`：去掉尾空段。
function segmentation_mt:trim()
  local last = self.segments[#self.segments]
  if last == nil then return false end
  if (last._start or 0) == (last._end or 0) then
    self.segments[#self.segments] = nil
    return true
  end
  return false
end
function segmentation_mt:has_finished_segmentation()
  local last_end = 0
  if #self.segments > 0 then
    local last = self.segments[#self.segments]
    last_end = last._end or 0
  end
  return last_end >= #(rawget(self, "_input") or "")
end
function segmentation_mt:get_current_start_position()
  if #self.segments == 0 then return 0 end
  return self.segments[#self.segments]._start or 0
end
function segmentation_mt:get_current_end_position()
  if #self.segments == 0 then return 0 end
  return self.segments[#self.segments]._end or 0
end
function segmentation_mt:get_current_segment_length()
  if #self.segments == 0 then return 0 end
  local last = self.segments[#self.segments]
  return (last._end or 0) - (last._start or 0)
end
function segmentation_mt:get_confirmed_position()
  local position = 0
  for _, segment in ipairs(self.segments) do
    segment = __xime_as_segment(segment)
    if (SEGMENT_STATUS_RANK[segment.status] or 0) >= SEGMENT_STATUS_RANK.kSelected then
      position = segment._end or position
    end
  end
  return position
end
function segmentation_mt:get_segments()
  local out = {}
  for index, segment in ipairs(self.segments) do out[index] = __xime_as_segment(segment) end
  return out
end
-- C++ `SegmentationReg::get_at`：0 基，负索引从尾部数，越界 nil。
function segmentation_mt:get_at(index)
  local size = #self.segments
  local position = math.floor(tonumber(index) or 0)
  if position < 0 then position = size + position end
  if position < 0 or position >= size then return nil end
  return __xime_as_segment(self.segments[position + 1])
end

local composition_mt = {}
function composition_mt.__index(self, key)
  if key == "input" then return rawget(self, "_input") or "" end
  if key == "size" then return #(rawget(self, "segments") or {}) end
  local method = composition_mt[key]
  if method ~= nil then return method end
  return segmentation_mt[key]
end
function composition_mt.__newindex(self, key, value)
  if key == "input" then
    segmentation_mt.reset_input(self, value)
    return
  end
  rawset(self, key, value)
end

function composition_mt:empty() return #self.segments == 0 end
function composition_mt:back()
  local segment = self.segments[#self.segments]
  if segment == nil then return nil end
  return __xime_as_segment(segment)
end
function composition_mt:pop_back()
  if #self.segments > 0 then table.remove(self.segments) end
end
function composition_mt:push_back(segment)
  if type(segment) == "table" then
    self.segments[#self.segments + 1] = __xime_copy_segment(segment)
  end
end
function composition_mt:clear() self.segments = {} end
function composition_mt:toSegmentation() return self end
-- C++ `Composition::HasFinishedComposition`：末尾空段向前退一格，
-- 看该段是否 >= kSelected。
function composition_mt:has_finished_composition()
  local count = #self.segments
  if count == 0 then return false end
  local index = count
  if index > 1 then
    local last = self.segments[index]
    if (last._start or 0) == (last._end or 0) then index = index - 1 end
  end
  local segment = self.segments[index]
  return (SEGMENT_STATUS_RANK[segment.status] or 0) >= SEGMENT_STATUS_RANK.kSelected
end
function composition_mt:get_prompt()
  if #self.segments == 0 then return "" end
  local last = self.segments[#self.segments]
  return last.prompt or ""
end
-- C++ `CompositionReg::spans`：逐段累加 `SegmentReg::spans`。
function composition_mt:spans()
  local spans = Spans()
  for _, segment in ipairs(self.segments) do
    spans:add_spans(__xime_as_segment(segment):spans())
  end
  return spans
end
function composition_mt:get_segments()
  local out = {}
  for index, segment in ipairs(self.segments) do out[index] = __xime_as_segment(segment) end
  return out
end

function __xime_make_segmentation(input_text)
  return setmetatable({
    _input = tostring(input_text or ""),
    segments = {},
  }, segmentation_mt)
end

function __xime_new_composition(input_text)
  return setmetatable({
    _input = tostring(input_text or ""),
    segments = {},
  }, composition_mt)
end

local function __xime_component(module)
  local raw = tostring(module)
  local alias = nil
  local at = string.find(raw, "@", 1, true)
  if at ~= nil then
    alias = string.sub(raw, at + 1)
    raw = string.sub(raw, 1, at - 1)
  end
  local leading_star = raw:sub(1, 1) == "*"
  local parts = {}
  for part in raw:gmatch("[^*]+") do parts[#parts + 1] = part end
  local mode = nil
  if #parts > 1 and parts[#parts]:match("^[PFT]$") then
    mode = parts[#parts]
    parts[#parts] = nil
  end
  local sub = nil
  if #parts > 1 then
    sub = table.concat(parts, "*", 2)
  end
  local first = parts[1] or raw
  local klass = first
  if leading_star then klass = "*" .. first end
  local namespace = alias or raw
  return klass, mode, sub, namespace
end

-- `*name` 走 require，普通名字取 `rime.lua` 里的全局。
local function __xime_resolve(module_name)
  if module_name:sub(1, 1) == "*" then
    return require(module_name:sub(2))
  end
  local global = _G[module_name]
  if global ~= nil then
    return global
  end
  return require(module_name)
end

local function __xime_subtable(mod, sub)
  local node = mod
  if node == nil or sub == nil then return node end
  for part in tostring(sub):gmatch("[^*]+") do
    if type(node) ~= "table" then return nil end
    node = node[part]
  end
  return node
end

local function __xime_component_func(mod, mode, fallback, sub)
  local node = __xime_subtable(mod, sub)
  if type(node) == "function" then return node end
  if node == nil then return nil end
  if mode then
    local component = node[mode]
    if type(component) == "function" then return component end
    if type(component) == "table" then
      return component[fallback] or component.func or component.translate
    end
  end
  return node[fallback] or node.func
end

function __xime_run_segmentor(module, input_text, env_key)
  env_key = env_key or module
  local env = __xime_envs[env_key] or __xime_make_env(input_text)
  local func = rawget(env, "_func")
  if type(func) ~= "function" then
    local module_name, mode, sub = __xime_component(module)
    local mod = __xime_resolve(module_name)
    func = __xime_component_func(mod, mode, "proceed", sub)
  end
  if type(func) ~= "function" then
    error("lua segmentor " .. module .. " has no func/proceed")
  end
  __xime_update_context(env, input_text)
  local segmentation = __xime_make_segmentation(input_text)
  local ok, result = pcall(func, segmentation, env)
  if not ok then error(result) end
  local parts = {}
  for _, segment in ipairs(segmentation.segments) do
    local tags = {}
    for key, value in pairs(segment.tags or {}) do
      if type(key) == "number" and type(value) == "string" then
        tags[#tags + 1] = value
      else
        tags[#tags + 1] = tostring(key)
      end
    end
    table.sort(tags)
    parts[#parts + 1] = string.format("%d:%d:%s", segment.start or 0,
      segment._end or #input_text, table.concat(tags, ","))
  end
  return tostring(result ~= false) .. "|" .. table.concat(parts, ";")
end

-- W3.3：CommitEntry 影子对象，对齐 C++ `CommitEntryReg`（memory.h /
-- types.cc）：只暴露 get/update_entry/update 三个方法（C++ metatable 的
-- vars_get 为空，不直接暴露 DictEntry 字段）。
local commit_entry_mt = {}
local commit_entry_methods = {}
commit_entry_mt.__index = function(self, key)
  return commit_entry_methods[key]
end
commit_entry_mt.__newindex = function() end

function __xime_new_commit_entry(memory, text, entries)
  local elements = {}
  if type(entries) == "table" and #entries > 0 then
    for index, entry in ipairs(entries) do
      elements[index] = __xime_ensure_entry(entry)
    end
  else
    local content = tostring(text or "")
    if content ~= "" then
      local entry = __xime_new_entry()
      rawset(entry, "_text", content)
      elements[1] = entry
    end
  end
  return setmetatable({
    _class = "CommitEntry", _memory = memory, _entries = elements,
  }, commit_entry_mt)
end

function commit_entry_methods:get()
  local out = {}
  for index, entry in ipairs(rawget(self, "_entries") or {}) do out[index] = entry end
  return out
end
function commit_entry_methods:update_entry(entry, commit, prefix)
  local memory = rawget(self, "_memory")
  if memory == nil then return false end
  local user = rawget(memory, "_user_dict")
  if user == nil or not user.loaded then return false end
  return __xime_user_update_entry(user, entry, commit, prefix)
end
function commit_entry_methods:update(commit)
  local memory = rawget(self, "_memory")
  if memory == nil then return false end
  local user = rawget(memory, "_user_dict")
  if user == nil or not user.loaded then return false end
  for _, entry in ipairs(rawget(self, "_entries") or {}) do
    __xime_user_update_entry(user, entry, commit, "")
  end
  return true
end

function __xime_run_memorize(text, entry_blobs)
  local content = tostring(text or "")
  local decoded_entries = {}
  if type(entry_blobs) == "table" then
    for _, blob in ipairs(entry_blobs) do
      local tokens = __xime_wire_tokens(tostring(blob or ""))
      local index = 1
      while index <= #tokens do
        local entry
        entry, index = __xime_decode_entry_at(tokens, index)
        decoded_entries[#decoded_entries + 1] = entry
      end
    end
  end
  if content == "" and #decoded_entries == 0 then return true end
  for _, memory in ipairs(__xime_memories or {}) do
    local callback = rawget(memory, "_memorize_callback")
    if callback ~= nil then
      local commit = __xime_new_commit_entry(memory, content, decoded_entries)
      local ok, result = pcall(callback, commit)
      if not ok and log and log.error then
        log.error("LuaMemory::Memorize error: " .. tostring(result))
      end
    end
  end
  return true
end

local function __xime_new_notifier()
  local notifier = { callbacks = {} }
  function notifier:connect(fn)
    if type(fn) ~= "function" then
      return { disconnect = function() end }
    end
    local entry = { callback = fn, connected = true }
    self.callbacks[#self.callbacks + 1] = entry
    return {
      disconnect = function()
        entry.connected = false
      end,
    }
  end
  function notifier:fire(...)
    local snapshot = {}
    for index, entry in ipairs(self.callbacks) do snapshot[index] = entry end
    for _, entry in ipairs(snapshot) do
      if entry.connected then
        local ok, err = pcall(entry.callback, ...)
        if not ok and log and log.error then
          log.error("Context::Notifier error(2): " .. tostring(err))
        end
      end
    end
  end
  return notifier
end

local function __xime_each_context(fn)
  local seen = {}
  local function visit(env)
    if env == nil or seen[env] then return end
    seen[env] = true
    local ctx = env.engine and env.engine.context
    if ctx ~= nil then fn(ctx, env) end
  end
  __xime_created_envs = __xime_created_envs or {}
  for _, env in pairs(__xime_envs or {}) do visit(env) end
  for _, env in ipairs(__xime_created_envs) do visit(env) end
  visit(__xime_last_env)
end

function __xime_make_env(input_text)
  -- translator 收到的 segment：C++ 是引擎真实段（matcher 阶段 status 已
  -- 是 kGuess，带菜单）。
  local seg = __xime_new_segment(0, #input_text, "kGuess")
  seg.tags = Set()
  local comp = __xime_new_composition(input_text)
  comp.segments = { seg }
  comp.cursor = #input_text
  __xime_options = __xime_options or {}
  __xime_properties = __xime_properties or {}
  local ctx = {
    input = input_text,
    caret_pos = #input_text,
    composition = comp,
    options = __xime_options,
    properties = __xime_properties,
    select_notifier = __xime_new_notifier(),
    commit_notifier = __xime_new_notifier(),
    option_update_notifier = __xime_new_notifier(),
    property_update_notifier = __xime_new_notifier(),
    update_notifier = __xime_new_notifier(),
    unhandled_key_notifier = __xime_new_notifier(),
    delete_notifier = __xime_new_notifier(),
    _attached = __xime_attached == true,
  }
  function ctx:get_preedit()
    return { text = self.input, caret_pos = self.caret_pos or #self.input, sel_start = 0, sel_end = 0 }
  end
  function ctx:get_option(name) return self.options[name] == true end
  function ctx:set_option(name, value)
    local flag = value and true or false
    self.options[name] = flag
    if self._attached then
      __xime_push_ctx_op("option", tostring(name), flag and "1" or "0")
    end
    if self.option_update_notifier then
      self.option_update_notifier:fire(self, tostring(name))
    end
  end
  -- C++ `Context::get_property`：不存在返回空串（不是 nil）。
  function ctx:get_property(name)
    return self.properties and self.properties[name] or ""
  end
  function ctx:set_property(name, value)
    self.properties = self.properties or {}
    self.properties[name] = tostring(value or "")
    if self._attached then
      __xime_push_ctx_op("property", tostring(name), tostring(value or ""))
    end
    if self.property_update_notifier then
      self.property_update_notifier:fire(self, name)
    end
  end
  function ctx:clear()
    self.input = ""
    self.caret_pos = 0
    comp.segments = {}
    if self._attached then
      __xime_push_ctx_op("clear")
    end
    if self.update_notifier then
      self.update_notifier:fire(self)
    end
  end
  -- C++ `Context::IsComposing`：input 非空或有组合。
  function ctx:is_composing() return #self.input > 0 or #comp.segments > 0 end
  function ctx:has_menu()
    local segment = comp.segments[#comp.segments]
    if segment ~= nil then
      local menu = __xime_as_segment(segment).menu
      if menu ~= nil and not menu:empty() then return true end
    end
    return false
  end
  function ctx:get_commit_text()
    if self._callback_commit_text ~= nil then return self._callback_commit_text end
    if self.commit_text_value ~= nil then return self.commit_text_value end
    return __xime_composition_commit_text or ""
  end
  function ctx:commit_text(text) self.commit_text_value = text end
  -- C++ `Composition::GetScriptText`：composition 段覆盖全 input，按段
  -- 拼接结果恒等于 input（影子段集可能不完整，直接取 input）。
  function ctx:get_script_text()
    return self.input
  end
  -- C++ `Context::PushInput(str)`：在 caret 处插入并前进 caret。
  function ctx:push_input(text)
    local str = tostring(text or "")
    local caret = self.caret_pos or #self.input
    self.input = string.sub(self.input, 1, caret) .. str .. string.sub(self.input, caret + 1)
    self.caret_pos = caret + #str
    if self._attached then
      __xime_push_ctx_op("push_input", str)
    end
    if self.update_notifier then
      self.update_notifier:fire(self)
    end
    return true
  end
  -- C++ `Context::PopInput(len)`：删 caret 前 len 字节；不足返回 false。
  function ctx:pop_input(len)
    local count = tonumber(len) or 1
    local caret = self.caret_pos or #self.input
    if caret < count then return false end
    self.input = string.sub(self.input, 1, caret - count) .. string.sub(self.input, caret + 1)
    self.caret_pos = caret - count
    if self._attached then
      __xime_push_ctx_op("pop_input", tostring(count))
    end
    if self.update_notifier then
      self.update_notifier:fire(self)
    end
    return true
  end
  -- C++ `Context::DeleteInput(len)`：删 caret 后 len 字节；越界返回 false。
  function ctx:delete_input(len)
    local count = tonumber(len) or 1
    local caret = self.caret_pos or #self.input
    if caret + count > #self.input then return false end
    self.input = string.sub(self.input, 1, caret) .. string.sub(self.input, caret + count + 1)
    if self._attached then
      __xime_push_ctx_op("delete_input", tostring(count))
    end
    if self.update_notifier then
      self.update_notifier:fire(self)
    end
    return true
  end
  -- C++ `Context::Select(index)`（0 基）：设 back 段选中；无候选或越界
  -- 返回 false（不触发 notifier）。
  function ctx:select(index)
    self.selected_index = index
    __xime_push_action("select", tostring(index))
    local available = #(__xime_context_candidates or {})
    local position = tonumber(index) or 0
    local segment = comp.segments[#comp.segments]
    if not segment or position < 0 or position >= available then return false end
    segment.selected_index = position
    segment.status = "kSelected"
    if not self._attached and self.select_notifier then self.select_notifier:fire(self) end
    if self._attached and self.select_notifier then self.select_notifier:fire(self) end
    return true
  end
  -- C++ `Context::Highlight(index)`：无菜单返回 false；索引钳到最后
  -- 候选；未变化返回 false。
  function ctx:highlight(index)
    local available = #(__xime_context_candidates or {})
    local segment = comp.segments[#comp.segments]
    if not segment or available == 0 then return false end
    local new_index = tonumber(index) or 0
    if new_index >= available then new_index = available - 1 end
    local previous = segment.selected_index or 0
    self.highlighted_index = new_index
    segment.selected_index = new_index
    if previous == new_index then return false end
    if self._attached then
      __xime_push_ctx_op("highlight", tostring(new_index))
    end
    if self.update_notifier then
      self.update_notifier:fire(self)
    end
    return true
  end
  -- C++ `Context::DeleteCurrentSelection`：有组合时标记删除并返回 true。
  function ctx:delete_current_selection()
    __xime_push_action("delete", "0")
    if #comp.segments > 0 then
      if self.delete_notifier then self.delete_notifier:fire(self) end
      return true
    end
    return false
  end
  -- C++ `Context::ConfirmCurrentSelection`：确认 back 段；无候选且是
  -- 空段（fluid 待确认整句）返回 false。
  function ctx:confirm_current_selection()
    local segment = comp.segments[#comp.segments]
    if not segment then return false end
    local available = #(__xime_context_candidates or {})
    if available == 0 and (segment._end or segment["end"] or 0) <= (segment.start or 0) then
      return false
    end
    segment.status = "kSelected"
    __xime_push_action("confirm", "0")
    if self.select_notifier then self.select_notifier:fire(self) end
    return true
  end
  -- C++ `Context::Commit`：可提交时触发 commit_notifier 并清空。
  -- 影子模型提交文本仍走 action（引擎侧 request_commit），此处返回
  -- C++ 的 bool 语义（是否处于可提交状态）。
  function ctx:commit()
    __xime_push_action("commit", "0")
    local composable = #self.input > 0 or #comp.segments > 0
    if composable then
      ctx._callback_commit_text = self.commit_text_value
      if self.commit_notifier then self.commit_notifier:fire(self) end
      ctx._callback_commit_text = nil
      self.input = ""
      self.caret_pos = 0
      comp.segments = {}
      if self.update_notifier then self.update_notifier:fire(self) end
    end
    return composable
  end
  -- C++ `Context::ConfirmPreviousSelection` = BeginEditing：从后往前找
  -- 第一个 kSelected 段打 `kSelectedBeforeEditing` 标签。
  function ctx:confirm_previous_selection()
    for i = #comp.segments, 1, -1 do
      local segment = __xime_as_segment(comp.segments[i])
      if segment.status == "kSelected" then
        __xime_seg_add_tag(segment, "kSelectedBeforeEditing")
        return false
      end
    end
    return false
  end
  -- C++ `Context::ReopenPreviousSelection`：找最后 kSelected 且未经编辑的
  -- 段，丢弃其后的段并重开该段。
  function ctx:reopen_previous_selection()
    local index = nil
    for i = #comp.segments, 1, -1 do
      local segment = comp.segments[i]
      if segment.status == "kSelected" then
        index = i
        break
      end
    end
    if not index then return false end
    local segment = __xime_as_segment(comp.segments[index])
    if segment.tags["kSelectedBeforeEditing"] then return false end
    for i = #comp.segments, index + 1, -1 do comp.segments[i] = nil end
    segment.status = "kGuess"
    self.update_notifier:fire(self)
    return true
  end
  -- C++ `Context::ClearPreviousSegment`：把 input 截断到 back 段起点。
  function ctx:clear_previous_segment()
    local segment = comp.segments[#comp.segments]
    if not segment then return false end
    local where = segment.start or 0
    if where >= #self.input then return false end
    self.input = string.sub(self.input, 1, where)
    if (self.caret_pos or #self.input) > #self.input then self.caret_pos = #self.input end
    return true
  end
  -- C++ `Context::ReopenPreviousSegment`：去掉末尾空段并重开已确认尾段。
  function ctx:reopen_previous_segment()
    local segment = comp.segments[#comp.segments]
    if not segment then return false end
    if (segment._end or segment["end"] or 0) <= (segment.start or 0) then
      comp.segments[#comp.segments] = nil
      segment = comp.segments[#comp.segments]
    end
    if not segment then return false end
    if segment.status == "kSelected" then
      segment.status = "kGuess"
      self.update_notifier:fire(self)
      return true
    end
    return false
  end
  -- C++ `Context::ClearTransientOptions`：清 `_` 前缀的临时选项与属性。
  function ctx:clear_transient_options()
    for name in pairs(self.options or {}) do
      if type(name) == "string" and string.sub(name, 1, 1) == "_" then
        self.options[name] = nil
      end
    end
    for name in pairs(self.properties or {}) do
      if type(name) == "string" and string.sub(name, 1, 1) == "_" then
        self.properties[name] = nil
      end
    end
    if self._attached then __xime_push_ctx_op("clear_transient") end
  end
  local function commit_records()
    local out = {}
    local types = __xime_commit_history_types or {}
    for index, text in ipairs(__xime_commit_history or {}) do
      out[#out + 1] = { type = types[index] or "raw", text = text }
    end
    return out
  end
  function ctx:get_commit_history() return commit_records() end
  -- C++ `Context.commit_history` 是属性（CommitHistory 对象）。
  ctx.commit_history = setmetatable({}, {
    __index = function(_, key)
      if key == "size" then return #commit_records() end
      if key == "push" then
        return function(_, ...)
          local args = {...}
          __xime_commit_history = __xime_commit_history or {}
          __xime_commit_history_types = __xime_commit_history_types or {}
          if type(args[1]) == "string" then
            table.insert(__xime_commit_history, tostring(args[2] or ""))
            table.insert(__xime_commit_history_types, tostring(args[1]))
          elseif type(args[1]) == "table" then
            local text = args[2]
            local kind = "raw"
            if text == nil and type(args[1].text) == "string" then
              text = args[1].text
              kind = tostring(args[1].type or "raw")
            end
            if text ~= nil then
              table.insert(__xime_commit_history, tostring(text))
              table.insert(__xime_commit_history_types, kind)
            end
          end
        end
      elseif key == "iter" then
        return function()
          local records = commit_records()
          local iterator = { _index = #records + 1 }
          local function next_record(_, control)
            local cursor = control or iterator
            cursor._index = cursor._index - 1
            if cursor._index < 1 then return nil end
            return cursor, records[cursor._index]
          end
          return next_record, records, iterator
        end
      elseif key == "back" then
        return function()
          local records = commit_records()
          return records[#records]
        end
      elseif key == "to_table" then
        return function() return commit_records() end
      elseif key == "latest_text" then
        return function()
          local records = commit_records()
          return records[#records] and records[#records].text or ""
        end
      elseif key == "empty" then
        return function() return #commit_records() == 0 end
      elseif key == "clear" then
        return function()
          __xime_commit_history = {}
          __xime_commit_history_types = {}
        end
      elseif key == "pop_back" then
        return function()
          local history = __xime_commit_history
          if history and #history > 0 then return table.remove(history) end
        end
      elseif key == "repr" then
        return function()
          local parts = {}
          for _, record in ipairs(commit_records()) do parts[#parts + 1] = record.text end
          return table.concat(parts, ", ")
        end
      end
      return nil
    end,
  })
  ctx.menu = __xime_make_context_menu()
  __xime_last_ctx = ctx
  function ctx:get_menu() return self.menu end
  function ctx:get_candidate(index)
    local position = math.floor(tonumber(index) or 0)
    return __xime_context_candidate_list()[position + 1]
  end
  function ctx:get_selected_candidate()
    local segment = comp.segments[#comp.segments]
    if segment ~= nil then
      local selected = __xime_as_segment(segment):get_selected_candidate()
      if selected ~= nil then return selected end
    end
    return self:get_candidate(__xime_selected_index or 0)
  end
  function ctx:clear_non_confirmed_composition()
    local removed = false
    while #comp.segments > 0 do
      local segment = comp.segments[#comp.segments]
      local status = segment.status or "kVoid"
      if (SEGMENT_STATUS_RANK[status] or 0) < SEGMENT_STATUS_RANK.kSelected then
        comp.segments[#comp.segments] = nil
        removed = true
      else
        break
      end
    end
    return removed
  end
  function ctx:refresh_non_confirmed_composition()
    local cleared = ctx:clear_non_confirmed_composition()
    if cleared then
      if self._attached then __xime_push_ctx_op("refresh_non_confirmed") end
      if self.update_notifier then self.update_notifier:fire(self) end
    end
    return cleared
  end
  function ctx:get_caret_pos() return self.caret_pos or #self.input end
  -- C++ `SchemaReg`：属性式 `schema_id`/`schema_name`/`config`/`page_size`/
  -- `select_keys`（值取自 schema 配置：`schema/schema_id`、`schema/name`、
  -- `menu/page_size`、`menu/select_keys`；name 缺省回落 schema_id）。
  local schema_config = __xime_config or __xime_cfg_object(__xime_config_call("config_new", 0))
  local schema_cfg_id = rawget(schema_config, "__xime_id") or 0
  local schema_id = __xime_config_call("get_string", schema_cfg_id, "schema/schema_id") or ""
  local schema = __xime_schema_object(schema_id, schema_cfg_id)
  function schema:get_id() return self.schema_id end
  function schema:get_name() return self.schema_name end
  local engine = { context = ctx, schema = schema, active_engine = nil }
  function engine:get_option(name) return ctx:get_option(name) end
  function engine:set_option(name, value) ctx:set_option(name, value) end
  function engine:commit_text(text) ctx.commit_text_value = text end
  function engine:process_key(key)
    if not __xime_attached then return false end
    local keycode = tonumber(key and key.keycode) or 0
    local modifier = tonumber(key and key.modifier) or 0
    __xime_push_ctx_op("process_key", tostring(keycode), tostring(modifier))
    return true
  end
  -- C++ `Engine::Compose`：重建组合（影子模型清空段并通知）。
  function engine:compose()
    comp.segments = {}
    ctx.update_notifier:fire(ctx)
  end
  -- C++ `Engine::ApplySchema`：换用传入的 schema 对象。
  function engine:apply_schema(new_schema)
    if type(new_schema) == "table" then engine.schema = new_schema end
  end
  seg.menu = __xime_make_menu()
  function engine:get_switcher() return Switcher(engine) end
  local env = { engine = engine }
  __xime_created_envs = __xime_created_envs or {}
  __xime_created_envs[#__xime_created_envs + 1] = env
  __xime_last_env = env
  return env, seg
end

function __xime_update_context(env, input_text)
  local ctx = env.engine.context
  local lazy_menu = __xime_context_lazy_menu == true
  local lazy_runtime = __xime_context_lazy_runtime or 0
  local lazy_count = __xime_context_lazy_count or 0
  __xime_context_lazy_menu = nil
  __xime_last_env = env
  ctx._attached = __xime_attached == true
  local input = __xime_context_input
  if input == nil then input = input_text or ctx.input or "" end
  ctx.input = input
  ctx.caret_pos = __xime_context_caret_pos or #input
  -- options/properties：原位刷新共享表，保证已有 ctx 引用看到新值。
  __xime_options = __xime_options or ctx.options or {}
  for name in pairs(__xime_options) do __xime_options[name] = nil end
  for _, name in ipairs(__xime_options_list or {}) do __xime_options[name] = true end
  ctx.options = __xime_options
  __xime_properties = __xime_properties or ctx.properties or {}
  for name in pairs(__xime_properties) do __xime_properties[name] = nil end
  for _, pair in ipairs(__xime_property_entries or {}) do
    __xime_properties[pair[1]] = pair[2]
  end
  ctx.properties = __xime_properties
  local comp = ctx.composition
  comp.input = input
  comp.cursor = #input
  rawset(comp, "_attached_composition", ctx._attached == true)
  local segments = {}
  for _, source in ipairs(__xime_engine_segments or {}) do
    local segment = __xime_new_segment(source.start, source._end, source.status or "kVoid")
    rawset(segment, "_tags", __xime_tag_set(source.tags))
    segment.selected_index = math.floor(tonumber(source.selected_index) or 0)
    rawset(segment, "_prompt", tostring(source.prompt or ""))
    rawset(segment, "_engine_spans", source.spans or {})
    if ctx._attached then rawset(segment, "_attached_segment", true) end
    if source._lazy_menu then
      segment.menu = __xime_make_lazy_menu(
        source._lazy_runtime, source._lazy_slot, source._lazy_count, segment.selected_index)
    elseif source.has_menu then
      segment.menu = __xime_make_static_menu(
        source.menu_blobs, source.menu_texts, source.menu_types, segment.selected_index)
    else
      segment.menu = nil
    end
    segments[#segments + 1] = segment
  end
  if #segments == 0 and input ~= "" then
    local segment = __xime_new_segment(0, #input, "kGuess")
    if ctx._attached then rawset(segment, "_attached_segment", true) end
    if __xime_context_menu_present then
      if lazy_menu then
        segment.menu = __xime_make_lazy_menu(
          lazy_runtime, 0, lazy_count, __xime_context_highlighted_index or 0)
      else
        segment.menu = __xime_make_static_menu(
          __xime_context_menu_blobs, __xime_context_candidates,
          __xime_context_candidate_types, __xime_context_highlighted_index or 0)
      end
    end
    segments[1] = segment
  end
  comp.segments = segments
  local highlighted = __xime_context_highlighted_index
  if highlighted == nil then highlighted = __xime_selected_index or 0 end
  ctx.highlighted_index = highlighted
  __xime_selected_index = highlighted
  if __xime_context_menu_present then
    if lazy_menu then
      ctx.menu = __xime_make_lazy_menu(lazy_runtime, 0, lazy_count, highlighted)
    else
      ctx.menu = __xime_make_static_menu(
        __xime_context_menu_blobs, __xime_context_candidates,
        __xime_context_candidate_types, highlighted)
    end
  else
    ctx.menu = __xime_make_context_menu()
  end
end

-- translator 收到的 `segment` 参数：C++ 是引擎当前段（绝对位置 + 真实
-- status）。从已同步的 `__xime_engine_segments` 里找与段输入内容匹配的
-- 段（优先未翻译的 kVoid 段）。
function __xime_translator_segment(input_text, full_input)
  local full = full_input or input_text
  local found = nil
  for _, source in ipairs(__xime_engine_segments or {}) do
    local content = string.sub(full, (source.start or 0) + 1, source._end or 0)
    if content == input_text then
      if found == nil then found = source end
      if (source.status or "kVoid") == "kVoid" then
        found = source
        break
      end
    end
  end
  if found then
    local segment = __xime_new_segment(found.start, found._end, found.status or "kVoid")
    rawset(segment, "_tags", __xime_copy_set(found.tags))
    rawset(segment, "_prompt", tostring(found.prompt or ""))
    rawset(segment, "_engine_spans", found.spans or {})
    if __xime_attached then rawset(segment, "_attached_segment", true) end
    return segment
  end
  local segment = __xime_new_segment(0, #input_text, "kVoid")
  if __xime_attached then rawset(segment, "_attached_segment", true) end
  return segment
end

function __xime_run_translator(module, input_text, full_input)
  local id, status, blob, err = __xime_translator_begin(module, input_text, full_input)
  if tonumber(id) == 0 then
    error(err ~= "" and err or ("lua translator " .. tostring(module) .. " has no func/translate"))
  end
  local out = {}
  if status == "C" then out[#out + 1] = __xime_decode_candidate_blob(blob) end
  while status == "C" do
    status, blob, err = __xime_translator_step(id)
    if status == "C" then out[#out + 1] = __xime_decode_candidate_blob(blob) end
  end
  __xime_translator_release(id)
  if status == "E" or status == "X" then error(err) end
  return __xime_encode(out)
end

__xime_pending_translations = {}
__xime_next_translator_id = 1

local function __xime_resume_candidate_co(state)
  if state.done then return "D", "", "" end
  local ok, value = coroutine.resume(state.co)
  if not ok then
    state.done = true
    return "E", "", tostring(value)
  end
  if coroutine.status(state.co) == "dead" then
    state.done = true
    return "D", "", ""
  end
  if type(value) == "table" and __xime_state_of(value) ~= nil then
    return "C", __xime_encode_candidate_wire(value), ""
  end
  state.done = true
  return "X", "", "bad yield (candidate expected)"
end

function __xime_translator_begin(module, input_text, full_input, env_key)
  env_key = env_key or module
  local env = __xime_envs[env_key] or __xime_make_env(input_text)
  local func = rawget(env, "_func")
  if type(func) ~= "function" then
    local module_name, mode, sub = __xime_component(module)
    local mod = __xime_resolve(module_name)
    func = __xime_component_func(mod, mode, "translate", sub)
  end
  if type(func) ~= "function" then
    return 0, "X", "", "lua translator " .. tostring(module) .. " has no func/translate"
  end
  __xime_update_context(env, full_input or input_text)
  local segment = __xime_translator_segment(input_text, full_input or input_text)
  for key, value in pairs(env) do
    if segment[key] == nil then segment[key] = value end
  end
  segment.engine = env.engine
  segment.context = env.engine.context
  local id = __xime_next_translator_id
  __xime_next_translator_id = id + 1
  local state = {
    co = coroutine.create(function()
      return func(input_text, segment, env)
    end),
    done = false,
  }
  __xime_pending_translations[id] = state
  local status, blob, err = __xime_resume_candidate_co(state)
  return id, status, blob, err
end

function __xime_translator_step(id)
  local state = __xime_pending_translations[tonumber(id) or 0]
  if state == nil then return "D", "", "" end
  return __xime_resume_candidate_co(state)
end

function __xime_translator_release(id)
  __xime_pending_translations[tonumber(id) or 0] = nil
end

function __xime_gc_tick()
  __xime_gc_counter = (__xime_gc_counter or 0) + 1
  local c = __xime_gc_counter - 1
  if c % 256 == 0 then
    collectgarbage("collect")
  else
    collectgarbage("step", 32)
  end
end

__xime_envs = {}

local function __xime_lua_typename(value)
  local kind = type(value)
  if kind == "nil" then return "nil" end
  if kind == "boolean" then return "boolean" end
  if kind == "number" then return "number" end
  if kind == "string" then return "string" end
  if kind == "table" then return "table" end
  if kind == "function" then return "function" end
  if kind == "thread" then return "thread" end
  return "userdata"
end

local function __xime_component_env_func(env, module, mode, fallback, sub)
  if env ~= nil and type(rawget(env, "_func")) == "function" then
    return rawget(env, "_func")
  end
  local module_name = __xime_component(module)
  local mod = __xime_resolve(module_name)
  return __xime_component_func(mod, mode, fallback, sub)
end

function __xime_init_component(module, env_key)
  env_key = env_key or module
  local module_name, mode, sub, namespace = __xime_component(module)
  local env = __xime_make_env("")
  env.name_space = namespace
  local mod = nil
  if module_name:sub(1, 1) == "*" then
    local ok, result = pcall(require, module_name:sub(2))
    if not ok then
      if log and log.error then
        log.error("Lua Compoment of autoload error:( module: " .. tostring(module)
          .. " name_space: " .. namespace .. " status: 2 ): " .. tostring(result))
      end
    else
      mod = result
    end
  else
    local global = _G[module_name]
    if global ~= nil then
      mod = global
    else
      local ok, result = pcall(require, module_name)
      if not ok then
        if log and log.error then
          log.error("Lua Compoment of autoload error:( module: " .. tostring(module)
            .. " name_space: " .. namespace .. " status: 2 ): " .. tostring(result))
        end
      else
        mod = result
      end
    end
  end
  local component = mod
  if sub ~= nil and component ~= nil then
    local names = {}
    for part in tostring(sub):gmatch("[^*]+") do names[#names + 1] = part end
    for index, name in ipairs(names) do
      local child = (type(component) == "table") and component[name] or nil
      if index < #names and type(child) ~= "table" then
        if log and log.error then
          log.error("Lua Compoment of initialize  error:( klass: " .. tostring(module)
            .. " module: " .. tostring(module_name:gsub("^%*", ""))
            .. ", name_space: " .. namespace
            .. ", sub-table(" .. tostring(index) .. ") \""
            .. tostring(name) .. "\" type: " .. __xime_lua_typename(child)
            .. " ): type error expect table ")
        end
        component = child
        break
      end
      component = child
    end
  end
  if mode and type(component) == "table" then
    component = component[mode] or component
  end
  local func = nil
  if type(component) == "function" then
    func = component
  elseif type(component) == "table" then
    if type(component.func) == "function" then
      func = component.func
    elseif type(component.init) == "function" then
      -- init 用 pcall 包住，失败仅记录（同 raw_init）。
      local ok, err = pcall(component.init, env)
      if not ok then
        env.init_error = tostring(err)
        if log and log.error then
          log.error("Lua Compoment of initialize  error:( module: " .. tostring(module)
            .. " name_space: " .. namespace .. " status: 2 ): " .. tostring(err))
        end
      end
    end
  end
  if type(component) == "table" then
    if type(component.init) == "function" and env.init_error == nil and func ~= nil then
      local ok, err = pcall(component.init, env)
      if not ok then
        env.init_error = tostring(err)
        if log and log.error then
          log.error("Lua Compoment of initialize  error:( module: " .. tostring(module)
            .. " name_space: " .. namespace .. " status: 2 ): " .. tostring(err))
        end
      end
    end
    if type(component.fini) == "function" then
      rawset(env, "_fini", component.fini)
    end
    if type(component.tags_match) == "function" then
      rawset(env, "_tags_match", component.tags_match)
    end
  end
  if type(func) ~= "function" then
    if log and log.error then
      log.error("Lua Compoment of initialize  error:( module: " .. tostring(module)
        .. " name_space: " .. namespace .. " func type: "
        .. __xime_lua_typename(component) .. " ): func type error expect function ")
    end
  end
  rawset(env, "_func", func)
  rawset(env, "_component", component)
  rawset(env, "_env_key", env_key)
  __xime_envs[env_key] = env
  return "ok"
end

function __xime_fini_component(module, env_key)
  env_key = env_key or module
  local env = __xime_envs[env_key]
  if env == nil then return "" end
  __xime_envs[env_key] = nil
  local fini = rawget(env, "_fini")
  if type(fini) ~= "function" then
    local component = rawget(env, "_component")
    if type(component) == "table" and type(component.fini) == "function" then
      fini = component.fini
    end
  end
  if type(fini) == "function" then
    local ok, err = pcall(fini, env)
    if not ok then return tostring(err) end
  end
  return ""
end

function __xime_fini_all()
  local keys = {}
  for key in pairs(__xime_envs) do keys[#keys + 1] = key end
  table.sort(keys)
  for _, key in ipairs(keys) do
    local err = __xime_fini_component(key, key)
    if err ~= "" and log and log.error then
      log.error("Lua component fini error: " .. tostring(err))
    end
  end
  __xime_envs = {}
  return true
end

function __xime_run_processor(module, keycode, modifier, input_text, env_key)
  env_key = env_key or module
  local env = __xime_envs[env_key] or __xime_make_env(input_text)
  local func = rawget(env, "_func")
  if type(func) ~= "function" then
    local module_name, mode, sub = __xime_component(module)
    local mod = __xime_resolve(module_name)
    func = __xime_component_func(mod, mode, "process", sub)
  end
  if type(func) ~= "function" then
    error("lua processor " .. module .. " has no func/process")
  end
  __xime_update_context(env, input_text)
  local key = KeyEvent(keycode, modifier)
  local status = func(key, env) or 2
  return tostring(status) .. "|" .. tostring(env.engine.context.input or "")
    .. "|" .. tostring(env.engine.context.commit_text_value or "")
end

function __xime_has_tags_match(module, env_key)
  env_key = env_key or module
  local env = __xime_envs[env_key]
  if env ~= nil then
    if type(rawget(env, "_tags_match")) == "function" then return "1" end
  end
  local module_name, mode, sub = __xime_component(module)
  local mod = __xime_resolve(module_name)
  local component = __xime_subtable(mod, sub)
  if mode and type(component) == "table" then component = component[mode] or component end
  if type(component) == "table" and type(component.tags_match) == "function" then
    return "1"
  end
  return "0"
end

local function __xime_segments_for_tags(segments, env)
  local out = {}
  for _, raw in ipairs(segments) do
    local segment = __xime_as_segment(raw)
    segment.engine = env and env.engine or nil
    segment.context = env and env.engine and env.engine.context or nil
    out[#out + 1] = segment
  end
  return out
end

function __xime_tags_match(module, segments, env_key)
  env_key = env_key or module
  local env = __xime_envs[env_key]
  local func = env and rawget(env, "_tags_match") or nil
  if type(func) ~= "function" then
    local module_name, mode, sub = __xime_component(module)
    local mod = __xime_resolve(module_name)
    local component = __xime_subtable(mod, sub)
    if mode and type(component) == "table" then component = component[mode] or component end
    if type(component) == "table" then func = component.tags_match end
  end
  if type(func) ~= "function" then
    return "none"
  end
  for _, segment in ipairs(__xime_segments_for_tags(segments, env)) do
    if func(segment, env) then return "1" end
  end
  return "0"
end

__xime_context_ops = __xime_context_ops or {}

function __xime_push_ctx_op(kind, arg1, arg2)
  table.insert(__xime_context_ops, {
    kind = tostring(kind or ""),
    arg1 = tostring(arg1 or ""),
    arg2 = tostring(arg2 or ""),
  })
end

function __xime_drain_ctx_ops()
  local ops = __xime_context_ops or {}
  __xime_context_ops = {}
  if #ops == 0 then return "" end
  local function push(parts, value)
    value = tostring(value or "")
    parts[#parts + 1] = tostring(#value) .. ":" .. value
  end
  local parts = {}
  push(parts, tostring(#ops))
  for _, op in ipairs(ops) do
    push(parts, op.kind)
    push(parts, op.arg1)
    push(parts, op.arg2)
  end
  return table.concat(parts)
end

__xime_actions = __xime_actions or {}

function __xime_push_action(kind, value)
  table.insert(__xime_actions, { kind = kind, value = value })
end

function __xime_drain_actions()
  local out = {}
  for _, action in ipairs(__xime_actions) do
    out[#out + 1] = tostring(action.kind) .. "|" .. tostring(action.value)
  end
  __xime_actions = {}
  return table.concat(out, ";")
end

-- 同 C++ `Context::update_notifier`：上下文更新后通知 Lua，
-- 让 `ctx.update_notifier` 监听者看到本轮最新组合与候选。
function __xime_fire_update()
  __xime_each_context(function(ctx)
    if ctx.update_notifier then ctx.update_notifier:fire(ctx) end
  end)
  __xime_collect_shadow_ops()
end

-- 通知前把最新输入同步进已建 env 的 context（env 是组件级缓存，
-- 只有组件跑过时才有 ctx；没有就直接跳过）。
function __xime_update_last_context(input_text)
  local seen = {}
  for _, env in pairs(__xime_envs or {}) do
    seen[env] = true
    __xime_update_context(env, input_text or "")
  end
  for _, env in ipairs(__xime_created_envs or {}) do
    if not seen[env] then
      seen[env] = true
      __xime_update_context(env, input_text or "")
    end
  end
  local env = __xime_last_env
  if env and not seen[env] then
    __xime_update_context(env, input_text or "")
  end
end

function __xime_collect_shadow_ops()
  if not __xime_attached then return end
  local expected = __xime_context_input
  __xime_each_context(function(ctx)
    if expected ~= nil and ctx.input ~= expected then
      __xime_push_ctx_op("set_input", tostring(ctx.input or ""))
      expected = ctx.input
    end
  end)
end

function __xime_fire_select()
  __xime_each_context(function(ctx)
    if ctx.select_notifier then ctx.select_notifier:fire(ctx) end
  end)
  __xime_collect_shadow_ops()
end

function __xime_fire_commit(text)
  __xime_each_context(function(ctx)
    ctx._callback_commit_text = text
    ctx.text = text
    if ctx.commit_notifier then ctx.commit_notifier:fire(ctx) end
    ctx._callback_commit_text = nil
    ctx.text = nil
  end)
  __xime_collect_shadow_ops()
end

function __xime_fire_option(option)
  __xime_each_context(function(ctx)
    if ctx.option_update_notifier then ctx.option_update_notifier:fire(ctx, option) end
  end)
  __xime_collect_shadow_ops()
end

function __xime_fire_unhandled_key(keycode, modifier)
  local key = KeyEvent(keycode, modifier)
  local dispatch_ctx = nil
  if not __xime_attached and __xime_last_env then
    dispatch_ctx = __xime_last_env.engine.context
  end
  local fired = false
  __xime_each_context(function(ctx)
    fired = true
    if ctx.unhandled_key_notifier then
      ctx.unhandled_key_notifier:fire(dispatch_ctx or ctx, key)
    end
  end)
  if not fired then
    local env = __xime_make_env("")
    local ctx = env.engine.context
    ctx.unhandled_key_notifier:fire(ctx, key)
  end
  __xime_collect_shadow_ops()
end

-- 同 C++ `Context::property_update_notifier`：属性变更时以 (ctx, name) 触发。
function __xime_fire_property(name)
  __xime_each_context(function(ctx)
    if ctx.property_update_notifier then ctx.property_update_notifier:fire(ctx, name) end
  end)
  __xime_collect_shadow_ops()
end

-- 同 C++ `Context::delete_notifier`：删除候选时以 (ctx) 触发；
-- 通知器是 Context 成员，故按已建 ctx 逐个触发。
function __xime_fire_delete()
  __xime_each_context(function(ctx)
    if ctx.delete_notifier then ctx.delete_notifier:fire(ctx) end
  end)
  __xime_collect_shadow_ops()
end

function __xime_run_filter(module, input, input_text, env_key)
  env_key = env_key or module
  local env = __xime_envs[env_key] or __xime_make_env(input_text)
  local func = rawget(env, "_func")
  if type(func) ~= "function" then
    local module_name, mode, sub = __xime_component(module)
    local mod = __xime_resolve(module_name)
    func = __xime_component_func(mod, mode, "filter", sub)
  end
  if type(func) ~= "function" then
    error("lua filter " .. module .. " has no func/filter")
  end
  __xime_update_context(env, input_text)
  local decoded = {}
  for index, item in ipairs(input or {}) do
    if type(item) == "string" then
      decoded[index] = __xime_decode_candidate_blob(item)
    else
      decoded[index] = __xime_candidate(item)
    end
  end
  local translation = __xime_translation(decoded)
  local candidates = { __xime_candidate_list = true }
  local out = {}
  local co = coroutine.create(function()
    return func(translation, env, candidates)
  end)
  local ok, value = coroutine.resume(co)
  while ok do
    if coroutine.status(co) == "dead" then break end
    if type(value) == "table" and __xime_state_of(value) ~= nil then
      out[#out + 1] = value
    elseif value == FILTER_NEED_INPUT then
      -- 非流式路径输入已全部给出，不应再要输入。
    else
      error("bad yield (candidate expected)")
    end
    value = nil
    ok, value = coroutine.resume(co)
  end
  if not ok then error(value) end
  return __xime_encode(out)
end

-- 流式过滤器。过滤链只在菜单真正需要候选时才推进，所以把 Lua 协程挂起在
-- 表里，由 Rust 按需分批喂入上一级的候选。
__xime_pending_filters = {}
__xime_next_filter_id = 1

function __xime_translation_stream()
  local stream = { candidates = {}, index = 0, input_done = false }
  local translation = setmetatable({
    _kind = "stream", _stream = stream, _exhausted = false,
  }, translation_mt)
  stream.translation = translation
  return translation
end

function __xime_filter_begin(module, input_text, env_key)
  env_key = env_key or module
  local env = __xime_envs[env_key] or __xime_make_env(input_text)
  local func = rawget(env, "_func")
  if type(func) ~= "function" then
    local module_name, mode, sub = __xime_component(module)
    local mod = __xime_resolve(module_name)
    func = __xime_component_func(mod, mode, "filter", sub)
  end
  if type(func) ~= "function" then
    error("lua filter " .. module .. " has no func/filter")
  end
  __xime_update_context(env, input_text)
  local translation = __xime_translation_stream()
  local candidates = { __xime_candidate_list = true }
  local co = coroutine.create(function()
    return func(translation, env, candidates)
  end)
  local id = __xime_next_filter_id
  __xime_next_filter_id = id + 1
  __xime_pending_filters[id] = {
    co = co,
    env = env,
    translation = translation,
    value = nil,
    candidates = rawget(translation, "_stream").candidates,
    done = false,
    input_done = false,
    started = false,
  }
  return tostring(id)
end

function __xime_filter_release(id)
  __xime_pending_filters[id] = nil
end

function __xime_filter_clear()
  __xime_pending_filters = {}
end

-- 返回「已产出的候选」和状态：I=还需要输入，C=还有候选，D=结束，E=出错。
-- 候选按「text, comment, type, start, _end, quality」六元组平铺在可变参数里，
-- 避免每次推进都重新编译一段 Lua 源码。
function __xime_filter_step(id, want, eof, ...)
  local state = __xime_pending_filters[id]
  if not state then return "", "E" end
  local args = { ... }
  local appended = 0
  for i = 1, #args do
    state.candidates[#state.candidates + 1] = __xime_decode_candidate_blob(args[i])
    appended = appended + 1
  end
  if eof then
    state.input_done = true
    -- 流对象自己也有 input_done：不置位的话 iter 会一直 yield 要输入。
    local stream = state.translation and rawget(state.translation, "_stream")
    if stream then stream.input_done = true end
  end
  -- 首次推进才启动协程（同参考实现按消费启动线程）：begin 时
  -- ctx 可能还是上一轮的分段。
  if not state.started then
    state.started = true
    local ok, first = coroutine.resume(state.co)
    if not ok then
      state.error = tostring(first)
      state.done = true
    else
      state.value = first
    end
  end
  local out = {}
  while #out < want do
    if state.done or coroutine.status(state.co) == "dead" then
      state.done = true
      break
    end
    local value = state.value
    state.value = nil
    if value == FILTER_NEED_INPUT then
      if not state.input_done and appended == 0 then
        state.value = FILTER_NEED_INPUT
        return __xime_encode(out), "I"
      end
      -- 这一批已经喂进去了，再要候选就得回头向 Rust 要，否则原地空转。
      appended = 0
    elseif type(value) == "table" and __xime_state_of(value) ~= nil then
      out[#out + 1] = value
    elseif value ~= nil then
      state.error = "bad yield (candidate expected)"
      state.done = true
      break
    end
    local ok, next_value = coroutine.resume(state.co)
    if not ok then
      state.error = tostring(next_value)
      state.done = true
      break
    end
    state.value = next_value
  end
  if state.error then
    local message = state.error
    __xime_pending_filters[id] = nil
    return __xime_encode(out), "E" .. message
  end
  return __xime_encode(out), state.done and "D" or "C"
end
