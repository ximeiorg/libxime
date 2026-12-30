luna-core 4.0.3 — vendored copy
================================

Upstream: https://github.com/goliajp/luna (crates.io `luna-core` 4.0.3)
License: MIT OR Apache-2.0 (upstream dual license)

This is a vendored fork used by `crates/plugin-lua`. Local patches applied on
top of the upstream snapshot (each marked with `// [xime]` comments):

- `src/vm/lib_os_io.rs`: `os.date`/`os.time` use the platform libc
  (`localtime_r`/`mktime`) for local-time semantics instead of the upstream
  UTC-only implementation. This aligns with PUC Lua 5.4 as embedded by the
  C++ librime-lua reference (`loslib.c`).
- `src/vm/exec.rs`: warning log/buffer bounds (`warn_log` capped at 256
  entries, continuation buffer at 64 KiB) and a host id (`set_host_id` /
  `host_id`) so the embedding layer can reclaim native resources per runtime.

Do not `cargo upgrade` this crate; re-apply patches when re-vendoring.
