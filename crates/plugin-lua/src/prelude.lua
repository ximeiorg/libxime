yield = coroutine.yield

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
      tags = __xime_tag_set(tags) })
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
    tags = Set(), status = "kGuess" }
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
  __xime_last_env = env
  return env, seg
end

function __xime_update_context(env, input_text)
  local ctx = env.engine.context
  __xime_last_env = env
  ctx.input = input_text
  local comp = ctx.composition
  comp.input = input_text
  comp.cursor = #input_text
  local segments = {}
  for _, source in ipairs(__xime_engine_segments or {}) do
    local tags = __xime_tag_set(source.tags)
    segments[#segments + 1] = {
      start = source.start, _start = source.start, _end = source._end,
      length = source._end - source.start, tags = tags, status = "kGuess",
    }
  end
  if #segments == 0 then
    segments[1] = { start = 0, _start = 0, _end = #input_text,
      length = #input_text, tags = Set(), status = "kGuess" }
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
    -- init 用 pcall 包住，失败仍保留组件。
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

-- 同 C++ `Context::update_notifier`：上下文更新后通知 Lua，
-- 让 `ctx.update_notifier` 监听者看到本轮最新组合与候选。
function __xime_fire_update()
  local ctx = __xime_last_ctx
  if ctx and ctx.update_notifier then ctx.update_notifier:fire(ctx) end
end

-- 通知前把最新输入同步进已建 env 的 context（env 是组件级缓存，
-- 只有组件跑过时才有 ctx；没有就直接跳过）。
function __xime_update_last_context(input_text)
  local env = __xime_last_env
  if not env then return end
  __xime_update_context(env, input_text or "")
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

-- 同 C++ `Context::property_update_notifier`：属性变更时以 (ctx, name) 触发。
function __xime_fire_property(name)
  local ctx = __xime_last_ctx
  if ctx and __xime_property_notifier then __xime_property_notifier:fire(ctx, name) end
end

-- 同 C++ `Context::delete_notifier`：删除候选时以 (ctx) 触发；
-- 通知器是 Context 成员，故按已建 ctx 逐个触发。
function __xime_fire_delete()
  local ctx = __xime_last_ctx
  if not ctx or not ctx.delete_notifier then return end
  for _, entry in ipairs(ctx.delete_notifier._callbacks or {}) do
    if entry.connected then pcall(entry.callback, ctx) end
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

-- 流式过滤器。过滤链只在菜单真正需要候选时才推进，所以把 Lua 协程挂起在
-- 表里，由 Rust 按需分批喂入上一级的候选。
local FILTER_NEED_INPUT = {}

__xime_pending_filters = {}
__xime_next_filter_id = 1

function __xime_translation_stream()
  local t = { candidates = {}, index = 0, input_done = false }
  local function ensure(index)
    while t.candidates[index] == nil do
      if t.input_done then return false end
      coroutine.yield(FILTER_NEED_INPUT)
    end
    return true
  end
  function t:iter()
    local i = 0
    return function()
      i = i + 1
      if not ensure(i) then return nil end
      return __xime_candidate(t.candidates[i])
    end
  end
  function t:get()
    if not ensure(self.index + 1) then return nil end
    return __xime_candidate(t.candidates[self.index + 1])
  end
  function t:peek()
    return self:get()
  end
  function t:next()
    self.index = self.index + 1
  end
  function t:exhausted()
    if t.candidates[self.index + 1] ~= nil then return false end
    return not ensure(self.index + 1)
  end
  function t:empty()
    if t.candidates[1] ~= nil then return false end
    return not ensure(1)
  end
  function t:set_exhausted(value)
    if value then self.index = #t.candidates end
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

function __xime_filter_begin(module, input_text)
  local module_name, mode, sub = __xime_component(module)
  local mod = __xime_resolve(module_name)
  local func = __xime_component_func(mod, mode, "filter", sub)
  if type(func) ~= "function" then
    error("lua filter " .. module .. " has no func/filter")
  end
  local env = __xime_envs[module] or __xime_make_env(input_text)
  __xime_update_context(env, input_text)
  local translation = __xime_translation_stream()
  local co = coroutine.create(func)
  local id = __xime_next_filter_id
  __xime_next_filter_id = id + 1
  __xime_pending_filters[id] = {
    co = co,
    env = env,
    translation = translation,
    value = nil,
    candidates = translation.candidates,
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
  for i = 1, #args, 6 do
    state.candidates[#state.candidates + 1] = {
      text = args[i],
      comment = args[i + 1],
      type = args[i + 2],
      start = args[i + 3],
      _end = args[i + 4],
      quality = args[i + 5],
    }
    appended = appended + 1
  end
  if appended == 0 and eof then
    state.input_done = true
    -- 流对象自己也有 input_done：不置位的话 iter 会一直 yield 要输入。
    if state.translation then state.translation.input_done = true end
  end
  -- 首次推进才启动协程（同参考实现按消费启动线程）：begin 时
  -- ctx 可能还是上一轮的分段。
  if not state.started then
    state.started = true
    local ok, first = coroutine.resume(state.co, state.translation, state.env)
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
    elseif value ~= nil then
      out[#out + 1] = value
    end
    local ok, next_value = coroutine.resume(state.co)
    if not ok then
      state.error = tostring(next_value)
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
