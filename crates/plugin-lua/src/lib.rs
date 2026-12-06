//! Pure-Rust Lua plugin runtime.
//!
//! The VM is `luna-core`, a zero-dependency Lua 5.4/5.5 interpreter.  The
//! librime-compatible `rime_api` bindings and `lua_translator` /
//! `lua_filter` / `lua_processor` adapters are layered on top of this module.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use dict::dictionary::Dictionary;
use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::filter::Filter;
use engine::translation::{FifoTranslation, Translation};
use engine::translator::Translator;
use luna_core::runtime::value::Value;
use luna_core::version::LuaVersion;
use luna_core::vm::{LuaError, SendVm, Vm};

const PRELUDE: &str = r#"
yield = coroutine.yield

local cand_mt = {}
cand_mt.__index = cand_mt
__xime_candidate_mt = cand_mt

function cand_mt:get_genuine()
  local candidate = self
  while candidate do
    if candidate.shadowed then
      candidate = candidate.shadowed
    elseif candidate.uniquified and candidate.uniquified[1] then
      candidate = candidate.uniquified[1]
    else
      return candidate
    end
  end
  return self
end
function cand_mt:get_genuiness()
  return self:get_genuine()
end
function cand_mt:get_dynamic_type()
  return self.type or "Simple"
end
function cand_mt:get_genuine_candidates()
  return { self }
end
function cand_mt:to_phrase()
  return self
end
function cand_mt:to_sentence()
  if self.type == "sentence" or self.word_lengths then
    return self
  end
  return nil
end
function cand_mt:to_shadow_candidate(kind, text, comment)
  local c = __xime_candidate({ type = kind or "shadow", text = text or self.text,
    comment = comment or "", start = self.start, _end = self._end,
    quality = self.quality })
  c.shadowed = self
  return c
end
function cand_mt:to_uniquified_candidate(kind, text, comment)
  local c = __xime_candidate({ type = kind or "uniquified", text = text or self.text,
    comment = comment or "", start = self.start, _end = self._end,
    quality = self.quality })
  c.uniquified = { self }
  return c
end
function cand_mt:append(other)
  if self.uniquified then
    table.insert(self.uniquified, other)
    return true
  end
  return false
end
function cand_mt:spans()
  return { { start = self.start, _end = self._end } }
end

function __xime_candidate(t)
  return setmetatable(t, cand_mt)
end

function Candidate(kind, start, end_, text, comment)
  return __xime_candidate({ type = kind or "Simple", start = start or 0,
    _end = end_ or 0, text = text or "", comment = comment or "" })
end
SimpleCandidate = Candidate

function ShadowCandidate(cand, kind, text, comment)
  local c = __xime_candidate({ type = kind or "Shadow", text = text or cand.text,
    comment = comment or cand.comment, start = cand.start, _end = cand._end,
    quality = cand.quality })
  c.shadowed = cand
  return c
end

function UniquifiedCandidate(cand, kind, text, comment)
  local c = __xime_candidate({ type = kind or "Uniquified", text = text or cand.text,
    comment = comment or cand.comment, start = cand.start, _end = cand._end,
    quality = cand.quality })
  c.uniquified = { cand }
  return c
end

function Translation(cands)
  return __xime_translation(cands or {})
end

function __xime_translation(cands)
  local t = { candidates = cands, index = 0 }
  function t:iter()
    local i = 0
    return function()
      i = i + 1
      local c = self.candidates[i]
      if c then
        return __xime_candidate(c)
      end
    end
  end
  function t:get()
    local c = self.candidates[self.index + 1]
    if c then return __xime_candidate(c) end
  end
  function t:peek()
    return self:get()
  end
  function t:next()
    self.index = self.index + 1
  end
  function t:exhausted()
    return self.index >= #self.candidates
  end
  function t:empty()
    return #self.candidates == 0
  end
  function t:set_exhausted(value)
    if value then self.index = #self.candidates end
  end
  function t:compare(other)
    local a = self:get()
    local b = other and other:get() or nil
    if not a then return b and 1 or 0 end
    if not b then return -1 end
    if (a.quality or 0) > (b.quality or 0) then return -1 end
    if (a.quality or 0) < (b.quality or 0) then return 1 end
    return 0
  end
  return t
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

function __xime_encode(out)
  local parts = {}
  for _, c in ipairs(out) do
    local text = tostring(c.text or "")
    local comment = tostring(c.comment or "")
    local kind = tostring(c.type or "Simple")
    local start = math.floor(tonumber(c.start) or 0)
    local end_ = math.floor(tonumber(c._end) or 0)
    local quality = tonumber(c.quality) or 0
    parts[#parts + 1] = string.format("%d:%s%d:%s%d:%s:%d:%d:%s;",
      #text, text, #comment, comment, #kind, kind, start, end_, tostring(quality))
  end
  return table.concat(parts)
end

local map_mt = {}
map_mt.__index = map_mt
function map_mt:keys()
  local out = {}
  for key in pairs(self) do out[#out + 1] = key end
  table.sort(out)
  return out
end
function map_mt:get(key) return self[key] end
function map_mt:has_key(key) return self[key] ~= nil end
function map_mt:size() local count = 0; for _ in pairs(self) do count = count + 1 end; return count end

local list_mt = {}
list_mt.__index = list_mt
function list_mt:get(index) return self[index + 1] end
function list_mt:get_value_at(index)
  return __xime_make_config_value(self[index + 1])
end
function list_mt:get_at(index) return self:get_value_at(index) end

function map_mt:keys()
  local out = {}
  for key in pairs(self) do
    if type(key) == "string" and key ~= "size" and key:sub(1, 1) ~= "_" then
      out[#out + 1] = key
    end
  end
  table.sort(out)
  return out
end
function map_mt:get_value(key)
  return __xime_make_config_value(self[key])
end
function map_mt:get_bool(key)
  local value = self[key]
  if type(value) == "boolean" then return value end
  if type(value) == "number" then return value ~= 0 end
  if type(value) == "string" then
    return value == "true" or value == "yes" or value == "on" or value == "1"
  end
  return nil
end
function map_mt:get_int(key)
  local value = tonumber(self[key])
  if value then return math.floor(value) end
  return nil
end
function map_mt:get_double(key) return tonumber(self[key]) end
function map_mt:get_string(key)
  local value = self[key]
  if value == nil then return nil end
  return tostring(value)
end
function map_mt:get_list(key)
  local value = self[key]
  if type(value) == "table" then return value end
  return nil
end
function map_mt:get_map(key)
  local value = self[key]
  if type(value) == "table" then return value end
  return nil
end
function map_mt:get_value_at(index)
  local value = self[tostring(index)]
  if value == nil then value = self[tostring(index + 1)] end
  if value == nil then value = self[index] end
  if value == nil then value = self[index + 1] end
  return __xime_make_config_value(value)
end
function map_mt:get_at(index) return self:get_value_at(index) end
function map_mt:get_key(index)
  return tostring(index)
end

local function __xime_wrap(value)
  if type(value) ~= "table" then return value end
  local is_list = true
  local count = 0
  for key in pairs(value) do
    count = count + 1
    if type(key) ~= "number" then is_list = false end
  end
  for key, item in pairs(value) do value[key] = __xime_wrap(item) end
  if is_list then value.size = count end
  return setmetatable(value, is_list and list_mt or map_mt)
end

local config_value_mt
local config_mt = {}
config_mt.__index = config_mt
__xime_config_mt = config_mt

local function __xime_lookup(root, path)
  local node = root
  for part in string.gmatch(path, "[^/]+") do
    if type(node) ~= "table" then return nil end
    local direct = node[part]
    if direct ~= nil then
      node = direct
    else
      local index = tonumber(part)
      if not index then return nil end
      local next_node = node[index + 1]
      if next_node == nil then next_node = node[index] end
      node = next_node
    end
  end
  return node
end

function config_mt:get_string(key)
  local value = __xime_lookup(self.data, key)
  if type(value) == "string" then return value end
end
function config_mt:get_bool(key)
  local value = __xime_lookup(self.data, key)
  if type(value) == "boolean" then return value end
end
function config_mt:get_int(key)
  local value = __xime_lookup(self.data, key)
  if type(value) == "number" then return math.floor(value) end
end
function config_mt:get_double(key)
  local value = __xime_lookup(self.data, key)
  if type(value) == "number" then return value end
end
function config_mt:get_list(key)
  local value = __xime_lookup(self.data, key)
  if type(value) == "table" then return __xime_wrap(value) end
end
function config_mt:get_map(key)
  local value = __xime_lookup(self.data, key)
  if type(value) == "table" then return __xime_wrap(value) end
end
function config_mt:get_item(key)
  return __xime_wrap(__xime_lookup(self.data, key))
end
config_value_mt = {}
config_value_mt.__index = config_value_mt
function config_value_mt:get_string()
  if type(self.value) == "string" then return self.value end
end
function config_value_mt:get_bool()
  if type(self.value) == "boolean" then return self.value end
end
function config_value_mt:get_int()
  if type(self.value) == "number" then return math.floor(self.value) end
end
function config_value_mt:get_double()
  if type(self.value) == "number" then return self.value end
end
function config_value_mt:get_list()
  if type(self.value) == "table" then return __xime_wrap(self.value) end
end
function config_value_mt:get_map()
  if type(self.value) == "table" then return __xime_wrap(self.value) end
end
function __xime_make_config_value(value)
  if value == nil then return nil end
  return setmetatable({ value = value, type = type(value) }, config_value_mt)
end
function config_mt:get_value(key)
  return __xime_make_config_value(__xime_lookup(self.data, key))
end
function config_mt:get_at(key)
  return self:get_list(key) or self:get_map(key)
end

function __xime_set_config(data)
  __xime_config = setmetatable({ data = __xime_wrap(data) }, config_mt)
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

local function __xime_make_menu()
  local menu = {}
  function menu:candidate_count() return #(__xime_context_candidates or {}) end
  function menu:prepare(count)
    local available = #(__xime_context_candidates or {})
    return count < available and count or available
  end
  function menu:get_candidate_at(index)
    local text = (__xime_context_candidates or {})[index + 1]
    if text == nil then return nil end
    local kind = (__xime_context_candidate_types or {})[index + 1] or "context"
    return Candidate(kind, 0, #text, text, "")
  end
  function menu:get_selected_candidate()
    return menu:get_candidate_at(__xime_selected_index or 0)
  end
  function menu:empty() return menu:candidate_count() == 0 end
  return menu
end

local key_mt = {}
key_mt.__index = key_mt
function key_mt:repr()
  if self._repr then return self._repr end
  return string.format("0x%x", self.keycode)
end
function key_mt:to_string() return self:repr() end
function key_mt:ascii() return self.keycode end
function key_mt:eq(other)
  return other and self.keycode == other.keycode and self.modifier == other.modifier
end
function key_mt:lt(other)
  if not other then return false end
  if self.keycode == other.keycode then return self.modifier < other.modifier end
  return self.keycode < other.keycode
end
function key_mt:release() return self._release == true end
function key_mt:ctrl() return (self.modifier & 4) ~= 0 end
function key_mt:alt() return (self.modifier & 8) ~= 0 end
function key_mt:shift() return (self.modifier & 1) ~= 0 end
function key_mt:super() return (self.modifier & 16) ~= 0 end
function KeyEvent(first, modifier)
  if type(first) == "number" then
    return setmetatable({ keycode = first, modifier = modifier or 0 }, key_mt)
  end
  local text = tostring(first or "")
  local mods = 0
  local body = text
  while true do
    local head, rest = body:match("^([^+]+)%+(.+)$")
    if not head then break end
    local lower = head:lower()
    if lower == "control" or lower == "ctrl" then mods = mods | 4
    elseif lower == "alt" then mods = mods | 8
    elseif lower == "shift" then mods = mods | 1
    elseif lower == "super" or lower == "meta" then mods = mods | 16
    else break end
    body = rest
  end
  local named = { space = 0x20, ["return"] = 0xff0d, backspace = 0xff08,
    escape = 0xff1b, tab = 0xff09, delete = 0xffff, left = 0xff51,
    right = 0xff53, up = 0xff52, down = 0xff54 }
  local code = named[body:lower()] or (body ~= "" and string.byte(body, 1)) or 0
  return setmetatable({ keycode = code, modifier = mods, _repr = text }, key_mt)
end

Component = Component or {}
function Schema(schema_id)
  local id = tostring(schema_id or "")
  local data = nil
  local source = __xime_schema_source(__xime_memory_id or 0, id)
  if source then
    local loader = load(source)
    if loader then
      local ok, value = pcall(loader)
      if ok then data = value end
    end
  end
  return {
    schema_id = id,
    name = id,
    config = setmetatable({ data = data or {} }, __xime_config_mt or config_mt),
  }
end
function Switcher(engine)
  return {
    engine = engine,
    switch_schema = function(self, schema_id) self.schema_id = schema_id end,
    get_schema = function(self) return Schema(self.schema_id) end,
    get_schema_list = function() return {} end,
  }
end
function Component.Translator(engine, namespace, name)
  local t = { namespace = namespace, name = name }
  function t:query(code, seg)
    local encoded = __xime_named_dict_entries(__xime_memory_id or 0,
      tostring(namespace or ""), tostring(code or ""), false, 100)
    if not encoded then
      encoded = __xime_dict_entries(__xime_memory_id or 0, tostring(code or ""), false, 100)
    end
    local entries = __xime_decode_entries(encoded or "")
    if #entries == 0 then return nil end
    local start = seg and (seg.start or 0) or 0
    local end_ = seg and (seg._end or #code) or #code
    local cands = {}
    for _, entry in ipairs(entries) do
      cands[#cands + 1] = Candidate("table", start, end_, entry.text, "")
    end
    return __xime_translation(cands)
  end
  return t
end
Component.Translator = Component.Translator

function __xime_decode_entries(encoded)
  local out = {}
  local pos = 1
  while pos <= #encoded do
    local function take()
      local colon = string.find(encoded, ":", pos, true)
      if not colon then return nil end
      local len = tonumber(string.sub(encoded, pos, colon - 1))
      local value = string.sub(encoded, colon + 1, colon + len)
      pos = colon + len + 1
      return value
    end
    local text = take()
    if not text then break end
    local weight = tonumber(take() or "0") or 0
    local code = take() or ""
    out[#out + 1] = {
      text = text,
      weight = weight,
      code = code,
      commit_count = 0,
      custom_code = "",
      remaining_code_length = 0,
      quality_len = 0,
    }
    if string.sub(encoded, pos, pos) == ";" then pos = pos + 1 end
  end
  return out
end

local function __xime_make_entry_iterator(entries)
  local iterator = { _entries = entries or {}, _index = 0 }
  iterator.size = #iterator._entries
  iterator.exhausted = iterator.size == 0
  function iterator:iter()
    self._index = 0
    self.exhausted = false
    return function()
      self._index = self._index + 1
      local entry = self._entries[self._index]
      if entry == nil then self.exhausted = true end
      return entry
    end
  end
  function iterator:peek() return self._entries[self._index + 1] end
  function iterator:next()
    self._index = self._index + 1
    local entry = self._entries[self._index]
    if entry == nil then self.exhausted = true end
    return entry
  end
  return iterator
end

local memory_mt = {}
memory_mt.__index = memory_mt
function memory_mt:dict_lookup(code, predictive, limit)
  local encoded = __xime_dict_entries(__xime_memory_id or 0, tostring(code or ""),
    predictive and true or false, tonumber(limit) or 0)
  self.dict_entries = __xime_decode_entries(encoded or "")
  return #self.dict_entries > 0
end
function memory_mt:user_lookup(code, predictive)
  local encoded = __xime_user_entries(__xime_memory_id or 0, tostring(code or ""),
    predictive and true or false)
  self.user_entries = __xime_decode_entries(encoded or "")
  return #self.user_entries > 0
end
function memory_mt:dictiter_lookup(code, predictive, limit)
  self:dict_lookup(code, predictive, limit)
  return __xime_make_entry_iterator(self.dict_entries)
end
function memory_mt:useriter_lookup(code, predictive)
  self:user_lookup(code, predictive)
  return __xime_make_entry_iterator(self.user_entries)
end
function memory_mt:iter_dict()
  local i = 0
  local entries = self.dict_entries or {}
  return function()
    i = i + 1
    return entries[i]
  end
end
function memory_mt:iter_user()
  local i = 0
  local entries = self.user_entries or {}
  return function()
    i = i + 1
    return entries[i]
  end
end
function memory_mt:decode(code)
  return self:dict_lookup(code, true, 1000) and self.dict_entries or {}
end
function memory_mt:update_userdict(entry, commits, prefix)
  if type(entry) ~= "table" then return false end
  local code = tostring(entry.code or entry.custom_code or "")
  if code == "" then return false end
  return __xime_user_update(__xime_memory_id or 0, tostring(entry.text or ""),
    code, tonumber(commits) or 1, tostring(prefix or "")) == true
end
function memory_mt:update_entry(entry, commits, prefix, lang)
  if lang and lang ~= "" and lang ~= self:lang_name() then return false end
  return self:update_userdict(entry, commits, prefix)
end
function memory_mt:update_candidate(candidate, commits)
  if type(candidate) ~= "table" then return false end
  local entry = { text = candidate.text,
    code = candidate.code or candidate.custom_code or "" }
  return self:update_userdict(entry, commits or 1, "")
end
function memory_mt:lang_name() return self.namespace or "" end
function memory_mt:start_session() end
function memory_mt:finish_session() end
function memory_mt:discard_session() end
__xime_memorize_callbacks = {}
function memory_mt:memorize(func)
  self.memorize_func = func
  if type(func) == "function" then
    table.insert(__xime_memorize_callbacks, func)
  end
end
function memory_mt:clear_dict() self.dict_entries = {} end
function memory_mt:clear_user() self.user_entries = {} end
function memory_mt:disconnect()
  self:clear_dict()
  self:clear_user()
end
local spans_mt = {}
spans_mt.__index = spans_mt
function spans_mt:count() return #self.vertices // 2 end
function spans_mt:vertices() return self.vertices end
function spans_mt:add(start, end_)
  self.vertices[#self.vertices + 1] = start
  self.vertices[#self.vertices + 1] = end_
end
function spans_mt:add_spans(other)
  if not other then return end
  local vertices = other.vertices or other
  for i = 1, #vertices do self.vertices[#self.vertices + 1] = vertices[i] end
end
function spans_mt:clear() self.vertices = {} end
function spans_mt:iter()
  local i = 0
  return function()
    i = i + 1
    local start = self.vertices[i * 2 - 1]
    local end_ = self.vertices[i * 2]
    if start == nil or end_ == nil then return nil end
    return { start = start, _end = end_ }
  end
end
function Spans()
  return setmetatable({ vertices = {} }, spans_mt)
end

local reverse_mt = {}
reverse_mt.__index = reverse_mt
function reverse_mt:lookup(text)
  return __xime_reverse_lookup(__xime_memory_id or 0, self.name,
    tostring(text or "")) or ""
end
function reverse_mt:lookup_stems(text)
  return self:lookup(text)
end
function ReverseLookup(name)
  return setmetatable({ name = tostring(name or "") }, reverse_mt)
end
ReverseDb = ReverseLookup

local opencc_mt = {}
opencc_mt.__index = opencc_mt
function opencc_mt:convert(text)
  return __xime_opencc_convert(self._id, tostring(text or ""))
end
function opencc_mt:convert_text(text) return self:convert(text) end
function opencc_mt:convert_word(text)
  local encoded = __xime_opencc_convert_word(self._id, tostring(text or ""))
  if not encoded then return nil end
  local forms = {}
  for form in tostring(encoded):gmatch("[^\31]+") do forms[#forms + 1] = form end
  return forms
end
function OpenCC(name)
  local id = __xime_opencc_new and __xime_opencc_new(__xime_memory_id or 0, tostring(name or "")) or 0
  if not id or id == 0 then return nil end
  return setmetatable({ _id = id, name = tostring(name) }, opencc_mt)
end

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
  local id = __xime_regex_new and __xime_regex_new(tostring(pattern or "")) or 0
  if not id or id == 0 then return nil end
  return setmetatable({ _id = id, pattern = tostring(pattern) }, regex_mt)
end

-- 轻量 UserDb 门面（内存实现；脚本 API 兼容优先，持久化后续接入 LevelDB）
function UserDb(name, class)
  local store = {}
  local DB_PATH = nil
  if rime_api and rime_api.get_user_data_dir then
    local dir = rime_api.get_user_data_dir()
    if dir and dir ~= "" then DB_PATH = dir .. "/" .. tostring(name) .. ".userdb.tsv" end
  end
  if __xime_userdb_new then
    local native_id = __xime_userdb_new(__xime_memory_id or 0, tostring(name))
    if native_id and native_id > 0 then
      local db = { _name = name, _class = class, _native_id = native_id }
      function db:loaded() return true end
      function db:open() return true end
      function db:close() end
      function db:fetch(key) return __xime_userdb_fetch(native_id, tostring(key)) end
      function db:update(key, value)
        return __xime_userdb_update(native_id, tostring(key), tostring(value)) == true
      end
      function db:erase(key) return __xime_userdb_erase(native_id, tostring(key)) == true end
      function db:query(prefix)
        prefix = tostring(prefix or "")
        local encoded = __xime_userdb_query(native_id, prefix) or ""
        local rows = {}
        local pos = 1
        while pos <= #encoded do
          local colon = encoded:find(":", pos, true)
          if not colon then break end
          local klen = tonumber(encoded:sub(pos, colon - 1))
          local next_colon = encoded:find(":", colon + 1, true)
          if not klen or not next_colon then break end
          local vlen = tonumber(encoded:sub(colon + 1, next_colon - 1))
          if not vlen then break end
          local key = encoded:sub(next_colon + 1, next_colon + klen)
          local value = encoded:sub(next_colon + klen + 1, next_colon + klen + vlen)
          rows[#rows + 1] = { key, value }
          pos = next_colon + klen + vlen + 1
        end
        local accessor = {}
        function accessor:iter()
          local index = 0
          return function()
            index = index + 1
            local row = rows[index]
            if row then return row[1], row[2] end
          end
        end
        return accessor
      end
      return db
    end
  end

  local function load()
    if not DB_PATH then return end
    local file = io.open(DB_PATH, "r")
    if not file then return end
    for line in file:lines() do
      local key, value = line:match("^(.-)\t(.*)$")
      if key then store[key] = value end
    end
    file:close()
  end
  local function save()
    if not DB_PATH then return true end
    local file = io.open(DB_PATH, "w")
    if not file then return false end
    for key, value in pairs(store) do file:write(key, "\t", value, "\n") end
    file:close()
    return true
  end
  load()
  local db = { _name = name, _class = class }
  function db:loaded() return true end
  function db:open() return true end
  function db:close() end
  function db:fetch(key) return store[key] end
  function db:update(key, value)
    if value == nil then return false end
    store[key] = tostring(value)
    save()
    return true
  end
  function db:erase(key) store[key] = nil; save(); return true end
  function db:query(prefix)
    prefix = tostring(prefix or "")
    local rows = {}
    for key, value in pairs(store) do
      if key:sub(1, #prefix) == prefix then rows[#rows + 1] = { key, value } end
    end
    local accessor = {}
    function accessor:iter()
      local index = 0
      return function()
        index = index + 1
        local row = rows[index]
        if row then return row[1], row[2] end
      end
    end
    return accessor
  end
  return db
end
function LevelDb(name) return UserDb(name, "userdb") end

log = {
  info = function() end,
  warn = function() end,
  error = function() end,
  debug = function() end,
}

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
    if entry.connected then pcall(entry.callback, { text = text }) end
  end
end
function __xime_fire_commit(text)
  for _, notifier in pairs(__xime_commit_notifiers or {}) do
    notifier:call(text)
  end
end

function Memory(engine, schema, namespace)
  local m = setmetatable({ engine = engine, schema = schema, namespace = namespace }, memory_mt)
  local user = {}
  function user:loaded() return true end
  function user:name() return tostring(namespace or "") end
  function user:lookup_words(code, predictive)
    local encoded = __xime_user_entries(__xime_memory_id or 0, tostring(code or ""),
      predictive and true or false)
    return __xime_decode_entries(encoded or "")
  end
  user.tick = 0
  function user:update_entry(entry, commits, prefix, lang)
    if lang and lang ~= "" and lang ~= m:lang_name() then return false end
    local updated = m:update_userdict(entry, commits, prefix)
    if updated then user.tick = user.tick + 1 end
    return updated
  end
  local dict = {}
  function dict:lookup_words(code, predictive)
    local encoded = __xime_dict_entries(__xime_memory_id or 0, tostring(code or ""),
      predictive and true or false, 100)
    return __xime_decode_entries(encoded or "")
  end
  function dict:decode(code) return dict:lookup_words(code, true) end
  m.user_dict = user
  m.dict = dict
  return m
end

function __xime_make_segmentation(input_text)
  local seg = { input = input_text, segments = {} }
  function seg:empty() return #self.segments == 0 end
  function seg:back() return self.segments[#self.segments] end
  function seg:pop_back() table.remove(self.segments) end
  function seg:add_segment(start, end_, tags)
    table.insert(self.segments, { start = start or 0, _end = end_ or #self.input,
      tags = tags or {} })
  end
  function seg:reset_input(text) self.input = text; self.segments = {} end
  function seg:get_current_start_position() return 0 end
  function seg:get_current_end_position() return #self.input end
  function seg:get_current_segment_length() return #self.input end
  function seg:has_finished_segmentation() return true end
  return seg
end

local function __xime_component(module)
  local parts = {}
  for part in tostring(module):gmatch("[^*]+") do parts[#parts + 1] = part end
  local mode = nil
  if #parts > 1 and parts[#parts]:match("^[PFT]$") then
    mode = parts[#parts]
    parts[#parts] = nil
  end
  local sub = nil
  if #parts > 1 then
    sub = table.concat(parts, "*", 2)
  end
  return parts[1] or module, mode, sub
end

-- C++ `lua_gears.cc`：`*name` 走 require，普通名字取 `rime.lua` 里的全局。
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

function __xime_run_segmentor(module, input_text)
  local module_name, mode, sub = __xime_component(module)
  local mod = __xime_resolve(module_name)
  local func = __xime_component_func(mod, mode, "proceed", sub)
  if type(func) ~= "function" then
    error("lua segmentor " .. module .. " has no func/proceed")
  end
  local env = __xime_envs[module] or __xime_make_env(input_text)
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

function __xime_run_memorize(text)
  local entry = { text = tostring(text or ""), type = "commit" }
  for _, callback in ipairs(__xime_memorize_callbacks or {}) do
    pcall(callback, entry)
  end
  return true
end

function __xime_make_env(input_text)
  local seg = { start = 0, _start = 0, _end = #input_text, length = #input_text,
    tags = {}, status = "kGuess" }
  function seg:has_tag(tag) return self.tags[tag] == true end
  function seg:get_selected_candidate() return nil end
  local comp = { input = input_text, segments = { seg }, cursor = #input_text }
  function comp:empty() return #self.segments == 0 end
  function comp:back() return self.segments[#self.segments] end
  function comp:clear() self.segments = {} end
  function comp:toSegmentation() return self end
  function comp:push_back(segment)
    if type(segment) == "table" then self.segments[#self.segments + 1] = segment end
  end
  function comp:has_finished_composition() return true end
  function comp:get_prompt() return "" end
  function comp:get_segments() return self.segments end
  function comp:spans()
    local spans = Spans()
    if __xime_engine_spans and #__xime_engine_spans > 0 then
      for _, span in ipairs(__xime_engine_spans) do
        spans:add(span.start, span._end)
      end
    else
      for _, segment in ipairs(self.segments) do
        spans:add(segment.start or 0, segment._end or 0)
      end
    end
    return spans
  end
  __xime_options = __xime_options or {}
  function __xime_make_notifier()
    local notifier = { callbacks = {} }
    function notifier:connect(fn)
      if type(fn) == "function" then table.insert(self.callbacks, fn) end
      local index = #self.callbacks
      return { disconnect = function() self.callbacks[index] = false end }
    end
    function notifier:fire(...)
      for _, callback in ipairs(self.callbacks) do
        if callback then pcall(callback, ...) end
      end
    end
    return notifier
  end
  __xime_select_notifier = __xime_select_notifier or __xime_make_notifier()
  __xime_commit_notifier = __xime_commit_notifier or __xime_make_notifier()
  __xime_option_notifier = __xime_option_notifier or __xime_make_notifier()
  __xime_property_notifier = __xime_property_notifier or __xime_make_notifier()
  __xime_unhandled_key_notifier = __xime_unhandled_key_notifier or
    { callbacks = {} }
  local unhandled_key_notifier = __xime_unhandled_key_notifier
  function unhandled_key_notifier:connect(fn)
    if type(fn) == "function" then table.insert(self.callbacks, fn) end
    local index = #self.callbacks
    return { disconnect = function() self.callbacks[index] = false end }
  end
  local update_notifier = { callbacks = {} }
  function update_notifier:connect(fn)
    if type(fn) == "function" then table.insert(self.callbacks, fn) end
    local index = #self.callbacks
    return { disconnect = function() self.callbacks[index] = false end }
  end
  function update_notifier:fire(ctx)
    for _, callback in ipairs(self.callbacks) do
      if callback then pcall(callback, ctx) end
    end
  end
  local ctx = {
    input = input_text,
    composition = comp,
    options = __xime_options,
    select_notifier = __xime_select_notifier,
    commit_notifier = __xime_commit_notifier,
    option_update_notifier = __xime_option_notifier,
    property_update_notifier = __xime_property_notifier,
    update_notifier = update_notifier,
    unhandled_key_notifier = unhandled_key_notifier,
  }
  function ctx:get_preedit()
    return { text = self.input, caret_pos = #self.input, sel_start = 0, sel_end = 0 }
  end
  function ctx:get_option(name) return self.options[name] == true end
  function ctx:set_option(name, value) self.options[name] = value and true or false end
  function ctx:get_property(name) return self.properties and self.properties[name] or nil end
  function ctx:set_property(name, value)
    self.properties = self.properties or {}
    self.properties[name] = value
    if __xime_property_notifier then __xime_property_notifier:fire(self, name) end
  end
  function ctx:clear()
    self.input = ""
    comp.segments = {}
    self.update_notifier:fire(self)
  end
  function ctx:is_composing() return #self.input > 0 end
  function ctx:has_menu() return #(__xime_context_candidates or {}) > 0 end
  function ctx:get_commit_text() return self.commit_text_value or "" end
  function ctx:commit_text(text) self.commit_text_value = text end
  function ctx:select(index)
    self.selected_index = index
    __xime_push_action("select", index)
  end
  function ctx:highlight(index) self.highlighted_index = index end
  function ctx:delete_current_selection()
    __xime_push_action("delete", 0)
  end
  function ctx:confirm_current_selection()
    __xime_push_action("confirm", 0)
  end
  function ctx:commit()
    __xime_push_action("commit", 0)
  end
  function ctx:get_commit_history()
    local out = {}
    for _, text in ipairs(__xime_commit_history or {}) do
      out[#out + 1] = { text = text }
    end
    return out
  end
  ctx.menu = __xime_make_menu()
  ctx.commit_notifier = setmetatable({ _callbacks = {} }, commit_notifier_mt)
  ctx.delete_notifier = setmetatable({ _callbacks = {} }, commit_notifier_mt)
  __xime_commit_notifiers = __xime_commit_notifiers or {}
  __xime_commit_notifiers[#__xime_commit_notifiers + 1] = ctx.commit_notifier
  __xime_last_ctx = ctx
  function ctx:get_menu() return self.menu end
  function ctx:get_candidate(index)
    local text = (__xime_context_candidates or {})[(index or 0) + 1]
    if text == nil then return nil end
    local kind = (__xime_context_candidate_types or {})[(index or 0) + 1] or "context"
    return Candidate(kind, 0, #self.input, text, "")
  end
  function ctx:get_selected_candidate()
    return self:get_candidate(__xime_selected_index or 0)
  end
  function ctx:refresh_non_confirmed_composition() self.update_notifier:fire(self) end
  function ctx:clear_non_confirmed_composition() comp.segments = {} end
  function ctx:get_caret_pos() return self.caret_pos or #self.input end
  local schema = {
    schema_id = "",
    name = "",
    config = __xime_config or setmetatable({ data = {} }, config_mt),
  }
  function schema:get_id() return self.schema_id end
  function schema:get_name() return self.name end
  local engine = { context = ctx, schema = schema }
  function engine:get_option(name) return ctx:get_option(name) end
  function engine:set_option(name, value) ctx:set_option(name, value) end
  function engine:commit_text(text) ctx.commit_text_value = text end
  function engine:process_key(key) return 2 end
  seg.menu = __xime_make_menu()
  function engine:get_switcher() return Switcher(engine) end
  local env = { engine = engine }
  return env, seg
end

function __xime_update_context(env, input_text)
  local ctx = env.engine.context
  ctx.input = input_text
  local comp = ctx.composition
  comp.input = input_text
  comp.cursor = #input_text
  local segments = {}
  for _, source in ipairs(__xime_engine_segments or {}) do
    local tags = {}
    for _, tag in ipairs(source.tags or {}) do tags[tag] = true end
    segments[#segments + 1] = {
      start = source.start, _start = source.start, _end = source._end,
      length = source._end - source.start, tags = tags, status = "kGuess",
    }
  end
  if #segments == 0 then
    segments[1] = { start = 0, _start = 0, _end = #input_text,
      length = #input_text, tags = {}, status = "kGuess" }
  end
  for _, segment in ipairs(segments) do
    function segment:has_tag(tag) return self.tags[tag] == true end
    function segment:get_selected_candidate() return nil end
    function segment:get_candidate_at(_) return nil end
    function segment:clear() self._end = self.start; self.length = 0 end
    function segment:close() self.status = "kSelected" end
    function segment:reopen() self.status = "kGuess" end
    function segment:active_text(text) return string.sub(text or "", (self.start or 0) + 1, self._end or 0) end
    segment.menu = __xime_make_menu()
  end
  comp.segments = segments
end

function __xime_run_translator(module, input_text)
  local module_name, mode, sub = __xime_component(module)
  local mod = __xime_resolve(module_name)
  local func = __xime_component_func(mod, mode, "translate", sub)
  if type(func) ~= "function" then
    error("lua translator " .. module .. " has no func/translate")
  end
  local env = __xime_envs[module] or __xime_make_env(input_text)
  __xime_update_context(env, input_text)
  local _, segment = __xime_make_env(input_text)
  for key, value in pairs(env) do
    if segment[key] == nil then segment[key] = value end
  end
  segment.engine = env.engine
  segment.context = env.engine.context
  local out = {}
  local co = coroutine.create(func)
  local ok, value = coroutine.resume(co, input_text, segment, env)
  while ok do
    if coroutine.status(co) == "dead" then break end
    if value ~= nil then out[#out + 1] = value end
    value = nil
    ok, value = coroutine.resume(co)
  end
  if not ok then error(value) end
  return __xime_encode(out)
end

__xime_envs = {}

function __xime_init_component(module)
  local module_name, mode, sub = __xime_component(module)
  local mod = __xime_resolve(module_name)
  local env = __xime_make_env("")
  env.name_space = module_name
  local component = __xime_subtable(mod, sub)
  if mode and type(component) == "table" then
    component = component[mode] or component
  end
  if type(component) == "table" and type(component.init) == "function" then
    -- C++ `lua_gears.cc` 用 pcall 包住 init，失败仍保留组件。
    local ok, err = pcall(component.init, env)
    if not ok then
      env.init_error = tostring(err)
    end
  end
  env._component = component
  __xime_envs[module] = env
  return "ok"
end

function __xime_fini_all()
  for _, env in pairs(__xime_envs) do
    local component = env._component
    if type(component) == "table" and type(component.fini) == "function" then
      pcall(component.fini, env)
    end
  end
  __xime_envs = {}
  return true
end

function __xime_run_processor(module, keycode, modifier, input_text)
  local module_name, mode, sub = __xime_component(module)
  local mod = __xime_resolve(module_name)
  local func = __xime_component_func(mod, mode, "process", sub)
  if type(func) ~= "function" then
    error("lua processor " .. module .. " has no func/process")
  end
  local env = __xime_envs[module] or __xime_make_env(input_text)
  __xime_update_context(env, input_text)
  local key = KeyEvent(keycode, modifier)
  local status = func(key, env) or 2
  return tostring(status) .. "|" .. tostring(env.engine.context.input or "")
    .. "|" .. tostring(env.engine.context.commit_text_value or "")
end

function __xime_has_tags_match(module)
  local module_name, mode, sub = __xime_component(module)
  local mod = __xime_resolve(module_name)
  local component = __xime_subtable(mod, sub)
  if mode and type(component) == "table" then component = component[mode] or component end
  if type(component) == "table" and type(component.tags_match) == "function" then
    return "1"
  end
  return "0"
end

function __xime_tags_match(module, segments)
  local module_name, mode, sub = __xime_component(module)
  local mod = __xime_resolve(module_name)
  local component = __xime_subtable(mod, sub)
  if mode and type(component) == "table" then component = component[mode] or component end
  if type(component) ~= "table" or type(component.tags_match) ~= "function" then
    return "none"
  end
  for _, segment in ipairs(segments) do
    if component.tags_match(segment) then return "1" end
  end
  return "0"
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

function __xime_fire_update()
  local ctx = __xime_last_ctx
  if ctx and ctx.update_notifier then ctx.update_notifier:fire(ctx) end
end

function __xime_fire_select()
  local ctx = __xime_last_ctx
  if ctx and __xime_select_notifier then __xime_select_notifier:fire(ctx) end
end

function __xime_fire_commit(text)
  local ctx = __xime_last_ctx
  if ctx and __xime_commit_notifier then __xime_commit_notifier:fire(ctx, text) end
end

function __xime_fire_option(option)
  local ctx = __xime_last_ctx
  if ctx and __xime_option_notifier then __xime_option_notifier:fire(ctx, option) end
end

function __xime_fire_unhandled_key(keycode, modifier)
  local key = KeyEvent(keycode, modifier)
  local ctx = __xime_last_ctx
  if not ctx then
    local env = __xime_make_env("")
    ctx = env.engine.context
  end
  local notifier = __xime_unhandled_key_notifier
  if not notifier then return end
  for _, callback in ipairs(notifier.callbacks) do
    if callback then pcall(callback, ctx, key) end
  end
end

function __xime_run_filter(module, input, input_text)
  local module_name, mode, sub = __xime_component(module)
  local mod = __xime_resolve(module_name)
  local func = __xime_component_func(mod, mode, "filter", sub)
  if type(func) ~= "function" then
    error("lua filter " .. module .. " has no func/filter")
  end
  local env = __xime_envs[module] or __xime_make_env(input_text)
  __xime_update_context(env, input_text)
  local translation = __xime_translation(input)
  local out = {}
  local co = coroutine.create(func)
  local ok, value = coroutine.resume(co, translation, env)
  while ok do
    if coroutine.status(co) == "dead" then break end
    if value ~= nil then out[#out + 1] = value end
    value = nil
    ok, value = coroutine.resume(co)
  end
  if not ok then error(value) end
  return __xime_encode(out)
end
"#;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LuaCandidate {
    pub text: String,
    pub comment: String,
    pub kind: String,
    pub start: i64,
    pub end: i64,
    pub quality: f64,
}

impl LuaCandidate {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let end = text.chars().count() as i64;
        Self {
            text,
            kind: "Simple".to_string(),
            end,
            ..Self::default()
        }
    }
}

struct ProjectionRegistry {
    next: u64,
    items: HashMap<u64, algo::algebra::Projection>,
}

fn projections() -> &'static Mutex<ProjectionRegistry> {
    static REGISTRY: OnceLock<Mutex<ProjectionRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        Mutex::new(ProjectionRegistry {
            next: 1,
            items: HashMap::new(),
        })
    })
}

fn lua_bytes(value: &Value) -> Option<String> {
    match value {
        Value::Str(text) => Some(String::from_utf8_lossy(text.as_bytes()).to_string()),
        _ => None,
    }
}

fn native_projection_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let _ = nargs;
    let id = {
        let mut registry = projections().lock().expect("projection registry");
        let id = registry.next;
        registry.next += 1;
        registry.items.insert(id, algo::algebra::Projection::new());
        id
    };
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

fn native_projection_load(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let rules = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let formulae = algo::algebra::formulae(rules.lines().filter(|line| !line.is_empty()));
    let loaded = projections()
        .lock()
        .expect("projection registry")
        .items
        .get_mut(&id)
        .is_some_and(|projection| projection.load(&formulae));
    Ok(vm.nat_return(fs, &[Value::Bool(loaded)]))
}

fn native_projection_apply(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let Some(mut text) = lua_bytes(&vm.nat_arg(fs, nargs, 1)) else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let modified = projections()
        .lock()
        .expect("projection registry")
        .items
        .get_mut(&id)
        .is_some_and(|projection| projection.apply_str(&mut text));
    if modified {
        let value = Value::Str(vm.heap.intern(text.as_bytes()));
        Ok(vm.nat_return(fs, &[value]))
    } else {
        Ok(vm.nat_return(fs, &[Value::Nil]))
    }
}

struct DictionaryState {
    dict: Arc<Dictionary>,
    user: Option<dict::user_dictionary::UserDictionary>,
    named: HashMap<String, Arc<Dictionary>>,
    user_db_path: Option<std::path::PathBuf>,
}

fn dictionaries() -> &'static Mutex<HashMap<u64, DictionaryState>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, DictionaryState>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn encode_entries(entries: &[dict::user_dictionary::DictEntry]) -> String {
    let mut out = String::new();
    for entry in entries {
        let text = entry.text.as_str();
        let weight = entry.weight.to_string();
        let code = entry.custom_code.as_str();
        out.push_str(&format!(
            "{}:{}{}:{}{}:{};",
            text.len(),
            text,
            weight.len(),
            weight,
            code.len(),
            code
        ));
    }
    out
}

fn native_dict_entries(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let code = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let predictive = matches!(vm.nat_arg(fs, nargs, 2), Value::Bool(true));
    let limit = match vm.nat_arg(fs, nargs, 3) {
        Value::Int(limit) if limit > 0 => limit as usize,
        _ => usize::MAX,
    };
    let entries = {
        let registry = dictionaries().lock().expect("dictionary registry");
        registry
            .get(&id)
            .map(|state| {
                let mut entries = state.dict.lookup_words(&code, predictive);
                entries.truncate(limit);
                entries
            })
            .unwrap_or_default()
    };
    let encoded = encode_entries(&entries);
    let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

fn native_named_dict_entries(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let namespace = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let code = lua_bytes(&vm.nat_arg(fs, nargs, 2)).unwrap_or_default();
    let predictive = matches!(vm.nat_arg(fs, nargs, 3), Value::Bool(true));
    let limit = match vm.nat_arg(fs, nargs, 4) {
        Value::Int(limit) if limit > 0 => limit as usize,
        _ => usize::MAX,
    };
    let entries = {
        let mut registry = dictionaries().lock().expect("dictionary registry");
        let Some(state) = registry.get_mut(&id) else {
            return Ok(vm.nat_return(fs, &[Value::Nil]));
        };
        if namespace.is_empty() {
            let mut entries = state.dict.lookup_words(&code, predictive);
            entries.truncate(limit);
            entries
        } else {
            if !state.named.contains_key(&namespace) {
                let data_dir = data_dirs().lock().expect("data dirs").get(&id).cloned();
                if let Some(dir) = data_dir {
                    let table = dir.join(format!("{namespace}.table.bin"));
                    let prism = dir.join(format!("{namespace}.prism.bin"));
                    match Dictionary::open(&table, &prism) {
                        Ok(dict) => {
                            state.named.insert(namespace.clone(), Arc::new(dict));
                        }
                        Err(error) => {
                            eprintln!(
                                "lua named dictionary {namespace} {}: {error}",
                                table.display()
                            );
                        }
                    }
                }
            }
            let Some(dict) = state.named.get(&namespace) else {
                return Ok(vm.nat_return(fs, &[Value::Nil]));
            };
            let mut entries = dict.lookup_words(&code, predictive);
            entries.truncate(limit);
            entries
        }
    };
    let encoded = encode_entries(&entries);
    let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

fn native_user_entries(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let code = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let predictive = matches!(vm.nat_arg(fs, nargs, 2), Value::Bool(true));
    let entries = {
        let mut registry = dictionaries().lock().expect("dictionary registry");
        registry
            .get_mut(&id)
            .and_then(|state| state.user.as_mut())
            .map(|user| user.lookup_words(&code, predictive))
            .unwrap_or_default()
    };
    let encoded = encode_entries(&entries);
    let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

fn native_user_update(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let code = lua_bytes(&vm.nat_arg(fs, nargs, 2)).unwrap_or_default();
    let commits = match vm.nat_arg(fs, nargs, 3) {
        Value::Int(commits) => commits as i32,
        _ => 1,
    };
    let updated = {
        let mut registry = dictionaries().lock().expect("dictionary registry");
        let Some(state) = registry.get_mut(&id) else {
            return Ok(vm.nat_return(fs, &[Value::Bool(false)]));
        };
        let entry = dict::user_dictionary::DictEntry {
            text,
            custom_code: code,
            ..dict::user_dictionary::DictEntry::default()
        };
        let updated = state
            .user
            .as_mut()
            .is_some_and(|user| user.update_entry(&entry, commits));
        if updated
            && let Some(path) = &state.user_db_path
            && let Some(user) = &mut state.user
        {
            let mut db = dict::user_db::LevelDbUserDb::new(path);
            user.sync_to_leveldb(&mut db);
        }
        updated
    };
    Ok(vm.nat_return(fs, &[Value::Bool(updated)]))
}

fn user_dbs() -> &'static Mutex<HashMap<u64, dict::user_db::LevelDbUserDb>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, dict::user_db::LevelDbUserDb>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn native_userdb_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let memory_id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => 0,
    };
    let name = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    if name.is_empty() {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    }
    let dir = data_dirs()
        .lock()
        .expect("data dirs")
        .get(&memory_id)
        .cloned();
    let Some(dir) = dir else {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let path = dir.join(format!("{name}.userdb"));
    if let Some(id) = userdb_paths()
        .lock()
        .expect("userdb paths")
        .get(&path)
        .copied()
    {
        return Ok(vm.nat_return(fs, &[Value::Int(id as i64)]));
    }
    let mut db = dict::user_db::LevelDbUserDb::new(&path);
    if !db.open() {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    }
    let id = next_userdb_id();
    user_dbs().lock().expect("userdb registry").insert(id, db);
    userdb_paths()
        .lock()
        .expect("userdb paths")
        .insert(path, id);
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

fn userdb_paths() -> &'static Mutex<HashMap<std::path::PathBuf, u64>> {
    static REGISTRY: OnceLock<Mutex<HashMap<std::path::PathBuf, u64>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_userdb_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn native_userdb_fetch(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let key = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let value = user_dbs()
        .lock()
        .expect("userdb registry")
        .get_mut(&id)
        .and_then(|db| db.fetch(&key));
    match value {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

fn native_userdb_update(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let key = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let value = lua_bytes(&vm.nat_arg(fs, nargs, 2)).unwrap_or_default();
    let updated = user_dbs()
        .lock()
        .expect("userdb registry")
        .get_mut(&id)
        .is_some_and(|db| db.update(&key, &value));
    Ok(vm.nat_return(fs, &[Value::Bool(updated)]))
}

fn native_userdb_erase(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let key = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let erased = user_dbs()
        .lock()
        .expect("userdb registry")
        .get_mut(&id)
        .is_some_and(|db| db.erase(&key));
    Ok(vm.nat_return(fs, &[Value::Bool(erased)]))
}

fn native_userdb_query(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => {
            let empty = Value::Str(vm.heap.intern(b""));
            return Ok(vm.nat_return(fs, &[empty]));
        }
    };
    let prefix = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let rows = user_dbs()
        .lock()
        .expect("userdb registry")
        .get_mut(&id)
        .map(|db| {
            db.query_all()
                .into_iter()
                .filter(|(key, _)| key.starts_with(&prefix))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let encoded = rows
        .iter()
        .map(|(key, value)| format!("{}:{}:{}{}", key.len(), value.len(), key, value))
        .collect::<String>();
    let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

fn data_dirs() -> &'static Mutex<HashMap<u64, std::path::PathBuf>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, std::path::PathBuf>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn reverses() -> &'static Mutex<HashMap<u64, HashMap<String, storage::reverse::ReverseDb>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, HashMap<String, storage::reverse::ReverseDb>>>> =
        OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lua_literal(item: &config::ConfigItem) -> String {
    match item {
        config::ConfigItem::Null => "nil".to_string(),
        config::ConfigItem::Value(value) => match value {
            config::ConfigValue::Bool(value) => value.to_string(),
            config::ConfigValue::Int(value) => value.to_string(),
            config::ConfigValue::Double(value) => value.to_string(),
            config::ConfigValue::String(value) => format!("{:?}", value),
        },
        config::ConfigItem::List(list) => format!(
            "{{{}}}",
            list.iter().map(lua_literal).collect::<Vec<_>>().join(",")
        ),
        config::ConfigItem::Map(map) => format!(
            "{{{}}}",
            map.iter()
                .map(|(key, value)| format!("[{:?}]={}", key, lua_literal(value)))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

fn native_schema_source(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let name = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let path = data_dirs()
        .lock()
        .expect("data dirs")
        .get(&id)
        .map(|dir| dir.join(format!("{name}.schema.yaml")));
    let Some(path) = path else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let Some(dir) = path.parent() else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let loader = |resource: &str| {
        let plain = dir.join(format!("{resource}.yaml"));
        if plain.is_file() {
            return std::fs::read_to_string(plain).ok();
        }
        std::fs::read_to_string(dir.join(format!("{resource}.schema.yaml"))).ok()
    };
    let mut compiler = config::ConfigCompiler::new(&loader);
    let Ok(config) = compiler.compile(&name) else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let source = format!("return {}", lua_literal(config.root()));
    let value = Value::Str(vm.heap.intern(source.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

fn native_reverse_lookup(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let name = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 2)).unwrap_or_default();
    let result = reverses()
        .lock()
        .expect("reverse registry")
        .get(&id)
        .and_then(|db| db.get(&name))
        .and_then(|db| db.lookup(&text));
    match result {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

fn opencc_registry() -> &'static Mutex<HashMap<u64, gears::opencc::Opencc>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, gears::opencc::Opencc>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_handle() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn native_opencc_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let memory_id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => 0,
    };
    let config = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    if config.is_empty() {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    }
    let dir = data_dirs()
        .lock()
        .expect("data dirs")
        .get(&memory_id)
        .cloned()
        .unwrap_or_default();
    let mut converter = gears::opencc::Opencc::from_named(&config, &dir)
        .or_else(|| gears::opencc::Opencc::from_named(&config, dir.join("opencc")));
    if converter.is_none() {
        let fallback = if config.contains("s2tw") {
            Some("s2tw.json")
        } else if config.contains("s2hk") {
            Some("s2hk.json")
        } else if config.contains("s2t") {
            Some("s2t.json")
        } else if config.contains("t2s") {
            Some("t2s.json")
        } else {
            None
        };
        if let Some(fallback) = fallback {
            converter = gears::opencc::Opencc::from_named(fallback, &dir);
        }
    }
    let Some(converter) = converter else {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let id = next_handle();
    opencc_registry()
        .lock()
        .expect("opencc registry")
        .insert(id, converter);
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

fn native_opencc_convert(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let result = opencc_registry()
        .lock()
        .expect("opencc registry")
        .get_mut(&id)
        .and_then(|opencc| opencc.convert_text(&text));
    match result {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

fn native_opencc_convert_word(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let result = opencc_registry()
        .lock()
        .expect("opencc registry")
        .get_mut(&id)
        .and_then(|opencc| opencc.convert_word(&text));
    match result {
        Some(forms) => {
            let encoded = forms.join("\u{1f}");
            let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

fn regex_registry() -> &'static Mutex<HashMap<u64, regex::Regex>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, regex::Regex>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn native_regex_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let pattern = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let Ok(regex) = regex::Regex::new(&pattern) else {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let id = next_handle();
    regex_registry()
        .lock()
        .expect("regex registry")
        .insert(id, regex);
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

fn native_regex_find(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let found = regex_registry()
        .lock()
        .expect("regex registry")
        .get(&id)
        .and_then(|regex| regex.find(&text))
        .map(|matched| matched.as_str().to_string());
    match found {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

fn native_regex_match(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let matched = regex_registry()
        .lock()
        .expect("regex registry")
        .get(&id)
        .is_some_and(|regex| regex.is_match(&text));
    Ok(vm.nat_return(fs, &[Value::Bool(matched)]))
}

fn install_native_libraries(vm: &mut Vm) {
    let new = vm.native(native_projection_new);
    let load = vm.native(native_projection_load);
    let apply = vm.native(native_projection_apply);
    let dict_entries = vm.native(native_dict_entries);
    let named_dict_entries = vm.native(native_named_dict_entries);
    let user_entries = vm.native(native_user_entries);
    let user_update = vm.native(native_user_update);
    let reverse_lookup = vm.native(native_reverse_lookup);
    let schema_source = vm.native(native_schema_source);
    let userdb_new = vm.native(native_userdb_new);
    let userdb_fetch = vm.native(native_userdb_fetch);
    let userdb_update = vm.native(native_userdb_update);
    let userdb_erase = vm.native(native_userdb_erase);
    let userdb_query = vm.native(native_userdb_query);
    let opencc_new = vm.native(native_opencc_new);
    let opencc_convert = vm.native(native_opencc_convert);
    let opencc_convert_word = vm.native(native_opencc_convert_word);
    let regex_new = vm.native(native_regex_new);
    let regex_find = vm.native(native_regex_find);
    let regex_match = vm.native(native_regex_match);
    let _ = vm.set_global("__xime_projection_new", new);
    let _ = vm.set_global("__xime_projection_load", load);
    let _ = vm.set_global("__xime_projection_apply", apply);
    let _ = vm.set_global("__xime_dict_entries", dict_entries);
    let _ = vm.set_global("__xime_named_dict_entries", named_dict_entries);
    let _ = vm.set_global("__xime_user_entries", user_entries);
    let _ = vm.set_global("__xime_user_update", user_update);
    let _ = vm.set_global("__xime_reverse_lookup", reverse_lookup);
    let _ = vm.set_global("__xime_schema_source", schema_source);
    let _ = vm.set_global("__xime_userdb_new", userdb_new);
    let _ = vm.set_global("__xime_userdb_fetch", userdb_fetch);
    let _ = vm.set_global("__xime_userdb_update", userdb_update);
    let _ = vm.set_global("__xime_userdb_erase", userdb_erase);
    let _ = vm.set_global("__xime_userdb_query", userdb_query);
    let _ = vm.set_global("__xime_opencc_new", opencc_new);
    let _ = vm.set_global("__xime_opencc_convert", opencc_convert);
    let _ = vm.set_global("__xime_opencc_convert_word", opencc_convert_word);
    let _ = vm.set_global("__xime_regex_new", regex_new);
    let _ = vm.set_global("__xime_regex_find", regex_find);
    let _ = vm.set_global("__xime_regex_match", regex_match);
}

/// A Lua VM plus the standard libraries used by Rime Lua scripts.
fn component_module(module: &str) -> &str {
    module.trim_start_matches('*')
}

pub struct LuaRuntime {
    vm: SendVm,
    dictionary_id: Arc<AtomicU64>,
}

impl LuaRuntime {
    pub fn new() -> Self {
        let mut vm = Vm::new_minimal(LuaVersion::Lua54);
        vm.open_base();
        vm.open_coroutine();
        vm.open_math();
        vm.open_string();
        vm.open_table();
        vm.open_utf8();
        vm.open_os_io();
        vm.open_package();
        install_native_libraries(&mut vm);
        let runtime = Self {
            vm: SendVm::from_vm(vm),
            dictionary_id: Arc::new(AtomicU64::new(0)),
        };
        if let Err(error) = runtime.eval(PRELUDE) {
            eprintln!("lua prelude error: {}", runtime.error_text(&error));
        }
        runtime
    }

    pub fn set_dictionary(
        &self,
        dictionary: Arc<Dictionary>,
        user: Option<dict::user_dictionary::UserDictionary>,
    ) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        dictionaries().lock().expect("dictionary registry").insert(
            id,
            DictionaryState {
                dict: dictionary,
                user,
                named: HashMap::new(),
                user_db_path: None,
            },
        );
        self.dictionary_id.store(id, Ordering::Relaxed);
        let _ = self.eval(&format!("__xime_memory_id = {id}"));
    }

    pub fn set_engine_segments(&self, segments: &[(usize, usize, Vec<String>)]) {
        let list = segments
            .iter()
            .map(|(start, end, tags)| {
                let tags = tags
                    .iter()
                    .map(|tag| lua_string(tag))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{{start={start},_end={end},tags={{{tags}}}}}")
            })
            .collect::<Vec<_>>()
            .join(",");
        let _ = self.eval(&format!("__xime_engine_segments = {{{list}}}"));
    }

    pub fn set_engine_spans(&self, spans: &[(usize, usize)]) {
        let list = spans
            .iter()
            .map(|(start, end)| format!("{{start={start},_end={end}}}"))
            .collect::<Vec<_>>()
            .join(",");
        let _ = self.eval(&format!("__xime_engine_spans = {{{list}}}"));
    }

    pub fn set_user_db_path(&self, path: impl Into<std::path::PathBuf>) {
        let id = self.dictionary_id.load(Ordering::Relaxed);
        if id != 0
            && let Some(state) = dictionaries()
                .lock()
                .expect("dictionary registry")
                .get_mut(&id)
        {
            state.user_db_path = Some(path.into());
        }
    }

    pub fn set_data_dir(&self, dir: impl Into<std::path::PathBuf>) {
        let id = self.dictionary_id.load(Ordering::Relaxed);
        if id != 0 {
            data_dirs()
                .lock()
                .expect("data dirs")
                .insert(id, dir.into());
        }
    }

    pub fn set_reverse_db(&self, name: &str, db: storage::reverse::ReverseDb) {
        let id = self.dictionary_id.load(Ordering::Relaxed);
        if id != 0 {
            reverses()
                .lock()
                .expect("reverse registry")
                .entry(id)
                .or_default()
                .insert(name.to_string(), db);
        }
    }

    pub fn error_text(&self, error: &LuaError) -> String {
        self.vm.with_vm(|vm| vm.error_text(error))
    }

    pub fn eval(&self, source: &str) -> Result<Vec<Value>, LuaError> {
        self.vm.eval(source)
    }

    /// 对应 C++ `Context::unhandled_key_notifier`：通知 Lua 侧订阅者。
    pub fn notify_unhandled_key(&self, keycode: u32, modifier: i32) {
        let _ = self.eval(&format!(
            "return __xime_fire_unhandled_key({keycode}, {modifier})"
        ));
    }

    /// Run a script and return its first result as UTF-8 text.
    pub fn eval_text(&self, source: &str) -> Result<String, LuaError> {
        let values = self.vm.eval(source)?;
        Ok(values.first().and_then(value_text).unwrap_or_default())
    }

    pub fn set_global<V: luna_core::vm::IntoValue>(
        &self,
        name: &str,
        value: V,
    ) -> Result<(), LuaError> {
        self.vm.set_global(name, value)
    }

    /// Add a directory to `package.path` (`<dir>/?.lua`).
    pub fn add_package_path(&self, dir: &str) {
        let escaped = lua_string(dir);
        let script = format!("package.path = {escaped} .. \"/?.lua;\" .. package.path");
        let _ = self.eval(&script);
    }

    /// Add the user/shared `lua/` search paths and execute `rime.lua` if present.
    pub fn configure_search_paths(&self, user_dir: &std::path::Path, shared_dir: &std::path::Path) {
        let user = lua_string(&user_dir.to_string_lossy());
        let shared = lua_string(&shared_dir.to_string_lossy());
        let _ = self.eval(&format!(
            "rime_api = {{
               get_rime_version = function() return \"0.1.0\" end,
               get_user_data_dir = function() return {user} end,
               get_shared_data_dir = function() return {shared} end,
               get_sync_dir = function() return {user} end,
               get_distribution_name = function() return \"Xime\" end,
               get_distribution_code_name = function() return \"xime\" end,
               get_distribution_version = function() return \"0.1.0\" end,
               get_user_id = function() return \"xime\" end,
               get_time_ms = function() return os.time() * 1000 end,
             }}"
        ));
        for dir in [user_dir, shared_dir] {
            let lua_dir = dir.join("lua");
            self.add_package_path(&lua_dir.to_string_lossy());
        }
        for dir in [user_dir, shared_dir] {
            let rime = dir.join("rime.lua");
            if rime.is_file() {
                if let Ok(source) = std::fs::read_to_string(&rime) {
                    let _ = self.eval(&source);
                }
                break;
            }
        }
    }

    pub fn fire_select(&self) {
        let _ = self.eval("return __xime_fire_select()");
    }

    /// 取出并清空 Lua `ctx:select/delete/confirm/commit` 排队的动作。
    pub fn take_actions(&self) -> Vec<(String, String)> {
        let Ok(encoded) = self.eval_text("return __xime_drain_actions()") else {
            return Vec::new();
        };
        encoded
            .split(';')
            .filter(|item| !item.is_empty())
            .filter_map(|item| {
                let (kind, value) = item.split_once('|')?;
                Some((kind.to_string(), value.to_string()))
            })
            .collect()
    }

    pub fn fire_update(&self) {
        let _ = self.eval("return __xime_fire_update()");
    }

    pub fn fire_option(&self, option: &str) {
        let _ = self.eval(&format!(
            "return __xime_fire_option({})",
            lua_string(option)
        ));
    }

    /// Run a `lua_filter` module: call `func(translation, env)` in a
    /// coroutine, collecting every `yield(candidate)`.
    /// Publish the current schema config to Lua (`env.engine.schema.config`).
    pub fn set_schema_config(&self, config: &config::Config) {
        let literal = config_item_to_lua(config.root());
        let script = format!("__xime_set_config({literal})");
        let _ = self.eval(&script);
    }

    pub fn set_commit_history(&self, history: &[String]) {
        let list = history
            .iter()
            .map(|text| lua_string(text))
            .collect::<Vec<_>>()
            .join(",");
        let _ = self.eval(&format!("__xime_commit_history = {{{list}}}"));
    }

    /// Invoke every `Memory:memorize()` callback registered by this runtime.
    pub fn run_memorize(&self, text: &str) {
        let script = format!("return __xime_run_memorize({})", lua_string(text));
        let _ = self.eval_text(&script);
    }

    pub fn fire_commit(&self, text: &str) {
        let script = format!("return __xime_fire_commit({})", lua_string(text));
        let _ = self.eval_text(&script);
    }

    /// 释放所有已初始化组件：调用 Lua `component.fini(env)`，清空 env 表。
    pub fn fini_all_components(&self) {
        if let Err(error) = self.eval("return __xime_fini_all()") {
            eprintln!("lua fini error: {}", self.error_text(&error));
        }
    }

    /// Load a component module and call its optional `init(env)`.
    pub fn init_component(&self, module: &str) {
        let module = component_module(module);
        let script = format!("return __xime_init_component({})", lua_string(module));
        if let Err(error) = self.eval_text(&script) {
            eprintln!("lua init {} error: {}", module, self.error_text(&error));
        }
    }

    /// Run a `lua_segmentor` module; returns the accepted flag and segments.
    pub fn run_segmentor(&self, module: &str, input: &str) -> Option<SegmentationResult> {
        let module = component_module(module);
        let script = format!(
            "return __xime_run_segmentor({}, {})",
            lua_string(module),
            lua_string(input)
        );
        let encoded = self.eval_text(&script).ok()?;
        let (flag, segments) = encoded.split_once('|').unwrap_or((&encoded, ""));
        let mut parsed = Vec::new();
        for segment in segments.split(';').filter(|segment| !segment.is_empty()) {
            let parts: Vec<&str> = segment.split(':').collect();
            if parts.len() != 3 {
                continue;
            }
            let start = parts[0].parse().unwrap_or(0);
            let end = parts[1].parse().unwrap_or(0);
            let tags = parts[2]
                .split(',')
                .filter(|tag| !tag.is_empty())
                .map(ToString::to_string)
                .collect();
            parsed.push((start, end, tags));
        }
        Some((flag == "true", parsed))
    }

    /// Run a `lua_processor` module; 1 = accepted, 0 = rejected, 2 = noop.
    pub fn run_processor(
        &self,
        module: &str,
        keycode: u32,
        modifier: i32,
        input: &str,
    ) -> (i32, Option<String>) {
        let (status, value, _) =
            self.run_processor_with_context(module, keycode, modifier, input, &[], 0);
        (status, value)
    }

    pub fn run_processor_with_context(
        &self,
        module: &str,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[String],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        self.run_processor_with_types(module, keycode, modifier, input, candidates, &[], selected)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_processor_with_types(
        &self,
        module: &str,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[String],
        types: &[String],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        let module = component_module(module);
        let list = candidates
            .iter()
            .map(|text| lua_string(text))
            .collect::<Vec<_>>()
            .join(",");
        let type_list = types
            .iter()
            .map(|kind| lua_string(kind))
            .collect::<Vec<_>>()
            .join(",");
        let setup = format!(
            "__xime_context_candidates = {{{list}}}; __xime_context_candidate_types = {{{type_list}}}; __xime_selected_index = {selected}; ",
        );
        let script = format!(
            "{setup}return __xime_run_processor({}, {}, {}, {})",
            lua_string(module),
            keycode,
            modifier,
            lua_string(input)
        );
        let text = match self.eval_text(&script) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("lua processor error: {}", self.error_text(&error));
                return (2, None, None);
            }
        };
        let mut parts = text.splitn(3, '|');
        let status = parts.next().unwrap_or("2").parse().unwrap_or(2);
        let value = parts.next().unwrap_or("");
        let commit = parts.next().unwrap_or("");
        (
            status,
            (!value.is_empty()).then(|| value.to_string()),
            (!commit.is_empty()).then(|| commit.to_string()),
        )
    }

    /// Run a `lua_translator` module: call `func(input, segment, env)` and
    /// collect every yielded candidate.
    pub fn run_translator(&self, module: &str, input: &str) -> Option<Vec<LuaCandidate>> {
        let module = component_module(module);
        let script = format!(
            "return __xime_run_translator({}, {})",
            lua_string(module),
            lua_string(input)
        );
        let encoded = match self.eval_text(&script) {
            Ok(encoded) => encoded,
            Err(error) => {
                eprintln!("lua translator error: {}", self.error_text(&error));
                return None;
            }
        };
        Some(decode_candidates(&encoded))
    }

    pub fn run_filter(
        &self,
        module: &str,
        input: &[LuaCandidate],
        input_text: &str,
    ) -> Result<Vec<LuaCandidate>, LuaError> {
        let module = component_module(module);
        let candidates = input
            .iter()
            .map(|candidate| {
                format!(
                    "{{text={},comment={},type={},start={},_end={},quality={}}}",
                    lua_string(&candidate.text),
                    lua_string(&candidate.comment),
                    lua_string(&candidate.kind),
                    candidate.start,
                    candidate.end,
                    candidate.quality
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let script = format!(
            "return __xime_run_filter({}, {{{}}}, {})",
            lua_string(module),
            candidates,
            lua_string(input_text)
        );
        let encoded = self.eval_text(&script)?;
        Ok(decode_candidates(&encoded))
    }

    /// 组件是否定义了 Lua `tags_match`。
    pub fn has_tags_match(&self, module: &str) -> bool {
        let module = component_module(module);
        self.eval_text(&format!(
            "return __xime_has_tags_match({})",
            lua_string(module)
        ))
        .map(|value| value == "1")
        .unwrap_or(false)
    }

    /// 对每个 segment 调用 Lua `tags_match`；`None` 表示组件没有该函数。
    pub fn tags_match(
        &self,
        module: &str,
        segments: &[(usize, usize, Vec<String>)],
    ) -> Option<bool> {
        let module = component_module(module);
        let segments = segments
            .iter()
            .map(|(start, end, tags)| {
                let tags = tags
                    .iter()
                    .map(|tag| format!("[{}]=true", lua_string(tag)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{{start={start},_end={end},tags={{{tags}}}}}")
            })
            .collect::<Vec<_>>()
            .join(",");
        let result = self
            .eval_text(&format!(
                "return __xime_tags_match({}, {{{segments}}})",
                lua_string(module)
            ))
            .ok()?;
        match result.as_str() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        }
    }
}

/// A `lua_filter@*module` component.
pub struct LuaFilter {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
    tags: Vec<String>,
    tags_match: bool,
}

impl LuaFilter {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        let tags_match = if let Ok(runtime) = runtime.lock() {
            runtime.init_component(&module);
            runtime.has_tags_match(&module)
        } else {
            false
        };
        Self {
            runtime,
            module,
            tags: Vec::new(),
            tags_match,
        }
    }

    /// 对应 C++ `TagMatching`：为空表示匹配所有段。
    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        self.tags = tags;
        self
    }

    fn matches_segments(&self, segments: &[engine::segmentation::Segment]) -> bool {
        if segments.is_empty() {
            return true;
        }
        if self.tags_match {
            let segments: Vec<(usize, usize, Vec<String>)> = segments
                .iter()
                .map(|segment| {
                    (
                        segment.start,
                        segment.end,
                        segment.tags.iter().cloned().collect(),
                    )
                })
                .collect();
            if let Ok(runtime) = self.runtime.lock() {
                return runtime.tags_match(&self.module, &segments).unwrap_or(false);
            }
            return false;
        }
        if self.tags.is_empty() {
            return true;
        }
        segments.iter().any(|segment| {
            segment.has_any_tag_in(&self.tags.iter().map(String::as_str).collect::<Vec<_>>())
        })
    }
}

impl LuaFilter {
    pub fn apply_with_input(
        &mut self,
        translation: Box<dyn Translation>,
        input_text: &str,
    ) -> Box<dyn Translation> {
        self.apply_with_segments(translation, input_text, &[])
    }

    pub fn apply_with_segments(
        &mut self,
        mut translation: Box<dyn Translation>,
        input_text: &str,
        segments: &[engine::segmentation::Segment],
    ) -> Box<dyn Translation> {
        if !self.matches_segments(segments) {
            return translation;
        }
        let mut input = Vec::new();
        let mut original: Vec<CandidatePtr> = Vec::new();
        while let Some(candidate) = translation.peek() {
            original.push(candidate.clone());
            let mut item = LuaCandidate {
                text: candidate.text().to_string(),
                comment: candidate.comment(),
                kind: candidate.candidate_type().to_string(),
                start: candidate.start() as i64,
                end: candidate.end() as i64,
                quality: candidate.quality(),
            };
            if item.kind.is_empty() {
                item.kind = "Simple".to_string();
            }
            input.push(item);
            if !translation.next() {
                break;
            }
        }
        let output = match self.runtime.lock() {
            Ok(runtime) => runtime.run_filter(&self.module, &input, input_text),
            Err(_) => return Box::new(fifo_from(original)),
        };
        if let Err(error) = &output
            && let Ok(runtime) = self.runtime.lock()
        {
            eprintln!(
                "lua filter {} error: {}",
                self.module,
                runtime.error_text(error)
            );
        }
        if output.is_err() {
            // C++ LuaFilter 出错时保留原 translation，不能把候选清空。
            return Box::new(fifo_from(original));
        }
        let mut result = FifoTranslation::new();
        if let Ok(output) = output {
            for item in output {
                let candidate = SimpleCandidate::new(
                    if item.kind.is_empty() {
                        "Simple"
                    } else {
                        &item.kind
                    },
                    item.start.max(0) as usize,
                    item.end.max(0) as usize,
                    item.text,
                )
                .with_comment(item.comment)
                .with_quality(item.quality);
                result.append(Arc::new(candidate));
            }
        }
        Box::new(result)
    }
}

fn fifo_from(candidates: Vec<CandidatePtr>) -> FifoTranslation {
    let mut result = FifoTranslation::new();
    for candidate in candidates {
        result.append(candidate);
    }
    result
}

impl Filter for LuaFilter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation> {
        self.apply_with_input(translation, "")
    }
}

/// One Lua-produced segment: start, end, tags.
pub type LuaSegment = (usize, usize, Vec<String>);
/// Accepted flag plus produced segments.
pub type SegmentationResult = (bool, Vec<LuaSegment>);

/// A `lua_segmentor@*module` component.
pub struct LuaSegmentor {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
}

impl LuaSegmentor {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        if let Ok(runtime) = runtime.lock() {
            runtime.init_component(&module);
        }
        Self { runtime, module }
    }
}

impl engine::segmentor::Segmentor for LuaSegmentor {
    fn proceed(
        &mut self,
        segmentation: &mut engine::segmentation::Segmentation,
        _context: &engine::context::Context,
    ) -> bool {
        let input = segmentation.input().to_string();
        let Ok(runtime) = self.runtime.lock() else {
            return true;
        };
        let Some((accepted, segments)) = runtime.run_segmentor(&self.module, &input) else {
            return true;
        };
        if !accepted {
            return false;
        }
        for (start, end, tags) in segments {
            let mut segment = engine::segmentation::Segment::new(start, end);
            for tag in tags {
                segment.tags.insert(tag);
            }
            segmentation.add_segment(segment);
            segmentation.forward();
        }
        segmentation.trim();
        true
    }
}

/// A `lua_processor@*module` component.
pub struct LuaProcessor {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
}

impl LuaProcessor {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        if let Ok(runtime) = runtime.lock() {
            runtime.init_component(&module);
        }
        Self { runtime, module }
    }

    /// 已执行过 `init_component` 的实例；供 Engine 工厂按键复用。
    pub fn initialized(
        runtime: Arc<std::sync::Mutex<LuaRuntime>>,
        module: impl Into<String>,
    ) -> Self {
        Self {
            runtime,
            module: module.into(),
        }
    }

    pub fn process(
        &self,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[String],
        types: &[String],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        self.runtime
            .lock()
            .map(|runtime| {
                runtime.run_processor_with_types(
                    &self.module,
                    keycode,
                    modifier,
                    input,
                    candidates,
                    types,
                    selected,
                )
            })
            .unwrap_or((2, None, None))
    }

    pub fn take_actions(&self) -> Vec<(String, String)> {
        self.runtime
            .lock()
            .map(|runtime| runtime.take_actions())
            .unwrap_or_default()
    }
}

/// A `lua_translator@*module` component.
pub struct LuaTranslator {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
}

impl LuaTranslator {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        if let Ok(runtime) = runtime.lock() {
            runtime.init_component(&module);
        }
        Self { runtime, module }
    }
}

impl Translator for LuaTranslator {
    fn translate(
        &mut self,
        input: &str,
        _segmentation: &engine::segmentation::Segmentation,
    ) -> Option<Box<dyn Translation>> {
        let output = self
            .runtime
            .lock()
            .ok()?
            .run_translator(&self.module, input)?;
        let mut result = FifoTranslation::new();
        for item in output {
            let candidate = SimpleCandidate::new(
                if item.kind.is_empty() {
                    "Simple"
                } else {
                    &item.kind
                },
                item.start.max(0) as usize,
                item.end.max(0) as usize,
                item.text,
            )
            .with_comment(item.comment)
            .with_quality(item.quality);
            result.append(Arc::new(candidate));
        }
        if result.size() == 0 {
            None
        } else {
            Some(Box::new(result))
        }
    }
}

impl Default for LuaRuntime {
    fn default() -> Self {
        Self::new()
    }
}

fn config_item_to_lua(item: &config::ConfigItem) -> String {
    use config::{ConfigItem, ConfigValue};
    match item {
        ConfigItem::Null => "nil".to_string(),
        ConfigItem::Value(ConfigValue::Bool(value)) => value.to_string(),
        ConfigItem::Value(ConfigValue::Int(value)) => value.to_string(),
        ConfigItem::Value(ConfigValue::Double(value)) => value.to_string(),
        ConfigItem::Value(ConfigValue::String(value)) => lua_string(value),
        ConfigItem::List(list) => {
            let items = list.iter().map(config_item_to_lua).collect::<Vec<_>>();
            format!("{{{}}}", items.join(","))
        }
        ConfigItem::Map(map) => {
            let items = map
                .iter()
                .map(|(key, item)| format!("[{}]={}", lua_string(key), config_item_to_lua(item)))
                .collect::<Vec<_>>();
            format!("{{{}}}", items.join(","))
        }
    }
}

fn value_text(value: &Value) -> Option<String> {
    match value {
        Value::Str(text) => Some(String::from_utf8_lossy(text.as_bytes()).to_string()),
        Value::Int(number) => Some(number.to_string()),
        Value::Float(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn lua_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn decode_candidates(encoded: &str) -> Vec<LuaCandidate> {
    let mut result = Vec::new();
    for record in encoded.split(';') {
        if record.is_empty() {
            continue;
        }
        let mut rest = record;
        let read = |rest: &mut &str| -> Option<String> {
            let (length, tail) = rest.split_once(':')?;
            let length: usize = length.parse().ok()?;
            if tail.len() < length {
                return None;
            }
            let (value, tail) = tail.split_at(length);
            *rest = tail;
            Some(value.to_string())
        };
        let Some(text) = read(&mut rest) else {
            continue;
        };
        let Some(comment) = read(&mut rest) else {
            continue;
        };
        let Some(kind) = read(&mut rest) else {
            continue;
        };
        let Some(numbers) = rest.strip_prefix(':') else {
            continue;
        };
        let parts: Vec<&str> = numbers.split(':').collect();
        if parts.len() != 3 {
            continue;
        }
        let start = parts[0].parse().unwrap_or(0);
        let end = parts[1].parse().unwrap_or(0);
        let quality = parts[2].parse().unwrap_or(0.0);
        result.push(LuaCandidate {
            text,
            comment,
            kind,
            start,
            end,
            quality,
        });
    }
    result
}
