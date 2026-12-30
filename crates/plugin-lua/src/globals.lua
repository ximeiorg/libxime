-- `rime_api` 与 `log` 全局：对齐 C++ `plugins/lua/src/types.cc` 的
-- `RimeApiReg` 与 `LogReg`（`lua_init` 的 `types_init` 阶段建表，早于
-- package.path 与 `rime.lua`）。
--
-- 身份值初为 `Deployer` 构造默认（`deployer.cc`：distribution_* 空、
-- user_id="unknown"、sync_dir="sync"）；宿主经 `set_rime_api_identity`
-- 注入 traits.distribution_*。目录值由 `configure_search_paths` 注入。
__xime_user_dir = ""
__xime_shared_dir = ""
__xime_sync_dir = "sync"
__xime_dist_name = ""
__xime_dist_code = ""
__xime_dist_ver = ""
__xime_user_id = "unknown"

rime_api = {
  get_rime_version = function() return __xime_api_rime_version() end,
  get_user_data_dir = function() return __xime_user_dir end,
  get_shared_data_dir = function() return __xime_shared_dir end,
  get_sync_dir = function() return __xime_sync_dir end,
  get_distribution_name = function() return __xime_dist_name end,
  get_distribution_code_name = function() return __xime_dist_code end,
  get_distribution_version = function() return __xime_dist_ver end,
  get_user_id = function() return __xime_user_id end,
  -- C++ `get_time_ms` 用 std::chrono::steady_clock（单调钟），不是墙钟。
  get_time_ms = function() return __xime_api_monotonic_ms() end,
  regex_match = function(target, pattern)
    return __xime_api_regex_match(tostring(target), tostring(pattern))
  end,
  regex_search = function(target, pattern)
    return __xime_api_regex_search(tostring(target), tostring(pattern))
  end,
  regex_replace = function(target, pattern, fmt)
    return __xime_api_regex_replace(tostring(target), tostring(pattern), tostring(fmt))
  end,
}

-- C++ `LogReg`：info/warning/error 三函数（glog 宏 → stderr）。
-- `warn`/`debug` 不在 C++ 参考里，但万象脚本有使用，保留 no-op。
log = {
  info = function(s) __xime_api_log("info", tostring(s)) end,
  warning = function(s) __xime_api_log("warning", tostring(s)) end,
  error = function(s) __xime_api_log("error", tostring(s)) end,
  warn = function() end,
  debug = function() end,
}
