use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use dict::user_db::{LevelDbUserDb, PlainUserDb};
use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::paths::{absolute, user_shared_dirs};
use crate::native::resources;

/// Lua `UserDb`/`LevelDb`/`TableDb` 对象持有的数据库状态。
///
/// 对齐 C++ `types_ext.cc` 的 `UserDbReg`（`UserDb(db_name, db_class)`、
/// `LevelDb`、`TableDb`）与 `DbAccessorReg`。构造不打开数据库；
/// `open`/`open_read_only`/`close` 维护 `loaded`/`read_only` 状态，
/// `disable`/`enable`/`disabled` 只改标志（与 C++ `Db` 一致，不影响读写）。
enum Backend {
    Level(Box<LevelDbUserDb>),
    Plain(PlainUserDb),
}

struct LuaUserDb {
    name: String,
    file_path: PathBuf,
    backend: Backend,
    read_only: bool,
    disabled: bool,
}

impl LuaUserDb {
    fn loaded(&self) -> bool {
        match &self.backend {
            Backend::Level(db) => db.loaded(),
            Backend::Plain(db) => db.loaded(),
        }
    }

    fn update(&mut self, key: &str, value: &str) -> bool {
        if !self.loaded() || self.read_only {
            return false;
        }
        match &mut self.backend {
            Backend::Level(db) => db.update(key, value),
            Backend::Plain(db) => db.update(key, value),
        }
    }

    fn erase(&mut self, key: &str) -> bool {
        if !self.loaded() || self.read_only {
            return false;
        }
        match &mut self.backend {
            Backend::Level(db) => db.erase(key),
            Backend::Plain(db) => db.erase(key),
        }
    }

    fn fetch(&mut self, key: &str) -> Option<String> {
        if !self.loaded() {
            return None;
        }
        match &mut self.backend {
            Backend::Level(db) => db.fetch(key),
            Backend::Plain(db) => db.fetch(key),
        }
    }

    fn rows(&mut self) -> (AccessorKind, Vec<(String, String)>) {
        match &mut self.backend {
            Backend::Level(db) => (AccessorKind::Level, db.query_all()),
            Backend::Plain(db) => (AccessorKind::Plain, db.query_all()),
        }
    }
}

fn user_dbs() -> &'static Mutex<HashMap<u64, Arc<Mutex<LuaUserDb>>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, Arc<Mutex<LuaUserDb>>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn user_db_handle(id: u64) -> Option<Arc<Mutex<LuaUserDb>>> {
    user_dbs()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned()
}

#[derive(Clone, Copy, PartialEq)]
enum AccessorKind {
    Level,
    Plain,
}

struct LuaDbAccessor {
    kind: AccessorKind,
    prefix: String,
    rows: Vec<(String, String)>,
    cursor: usize,
}

impl LuaDbAccessor {
    fn lower_bound(&self, key: &str) -> usize {
        self.rows
            .partition_point(|(row_key, _)| row_key.as_str() < key)
    }

    fn reset(&mut self) -> bool {
        self.cursor = self.lower_bound(&self.prefix);
        match self.kind {
            // C++ `LevelDbAccessor::Reset` 返回 `cursor_->Jump(prefix_)`，
            // 迭代器非空即 true（即使没有匹配记录）。
            AccessorKind::Level => true,
            // C++ `TextDbAccessor::Reset`：`lower_bound(prefix) != end`。
            AccessorKind::Plain => self.cursor < self.rows.len(),
        }
    }

    fn jump(&mut self, key: &str) -> bool {
        self.cursor = self.lower_bound(key);
        match self.kind {
            AccessorKind::Level => true,
            AccessorKind::Plain => self.cursor < self.rows.len(),
        }
    }

    fn next(&mut self) -> Option<(String, String)> {
        let (key, value) = self.rows.get(self.cursor)?;
        if !key.starts_with(&self.prefix) {
            return None;
        }
        // C++ `LevelDbAccessor::GetNextRecord`：`is_metadata_query_`
        // （prefix == "\x01"）时去掉 key 首字节；`TextDbAccessor` 无此逻辑。
        let key = if self.kind == AccessorKind::Level && self.prefix == "\u{1}" {
            key.strip_prefix('\u{1}').unwrap_or(key).to_string()
        } else {
            key.clone()
        };
        let value = value.clone();
        self.cursor += 1;
        Some((key, value))
    }
}

fn accessors() -> &'static Mutex<HashMap<u64, Arc<Mutex<LuaDbAccessor>>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, Arc<Mutex<LuaDbAccessor>>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn accessor_handle(id: u64) -> Option<Arc<Mutex<LuaDbAccessor>>> {
    accessors()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned()
}

pub(crate) fn remove_entries(user_db_ids: &[u64], accessor_ids: &[u64]) {
    if !user_db_ids.is_empty()
        && let Ok(mut registry) = user_dbs().lock()
    {
        for id in user_db_ids {
            registry.remove(id);
        }
    }
    if !accessor_ids.is_empty()
        && let Ok(mut registry) = accessors().lock()
    {
        for id in accessor_ids {
            registry.remove(id);
        }
    }
}

fn next_userdb_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn arg_id(vm: &Vm, fs: u32, nargs: u32, index: u32) -> Option<u64> {
    match vm.nat_arg(fs, nargs, index) {
        Value::Int(id) if id > 0 => Some(id as u64),
        _ => None,
    }
}

fn arg_text(vm: &Vm, fs: u32, nargs: u32, index: u32) -> String {
    lua_bytes(&vm.nat_arg(fs, nargs, index)).unwrap_or_default()
}

fn bool_value(value: bool) -> Value {
    Value::Bool(value)
}

/// C++ `FallbackResourceResolver::ResolvePath`（`resource.cc`）：默认用
/// `user_data_dir/name.ext`，仅当该路径不存在而 `shared_data_dir/name.ext`
/// 存在时改用后者；结果按 `std::filesystem::absolute` 绝对化。
fn resolve_db_path(user: &Path, shared: &Path, name: &str, extension: &str) -> PathBuf {
    let file = format!("{name}{extension}");
    let mut path = user.join(&file);
    let shared_path = shared.join(&file);
    if !path.exists() && shared_path.exists() {
        path = shared_path;
    }
    absolute(path)
}

/// `UserDb(db_name, db_class)` / `LevelDb(db_name)` / `TableDb(db_name)`：
/// `db_class` 取 `"userdb"`（LevelDB）或 `"plain_userdb"`（`.userdb.txt`
/// 文本库），未知类型返回 nil（C++ `Db::Require` 返回空）。
pub(crate) fn native_userdb_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let memory_id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => 0,
    };
    let name = arg_text(vm, fs, nargs, 1);
    let class = arg_text(vm, fs, nargs, 2);
    let Some((user, shared)) = user_shared_dirs(vm, memory_id) else {
        eprintln!("lua UserDb error: data directory is not configured");
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let (file_path, backend) = match class.as_str() {
        "userdb" => {
            let path = resolve_db_path(&user, &shared, &name, ".userdb");
            let db = LevelDbUserDb::new(&path).with_name(&name);
            (path, Backend::Level(Box::new(db)))
        }
        "plain_userdb" => {
            let path = resolve_db_path(&user, &shared, &name, ".userdb.txt");
            let db = PlainUserDb::new(&path, &name);
            (path, Backend::Plain(db))
        }
        _ => return Ok(vm.nat_return(fs, &[Value::Int(0)])),
    };
    let id = next_userdb_id();
    user_dbs()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            id,
            Arc::new(Mutex::new(LuaUserDb {
                name,
                file_path,
                backend,
                read_only: false,
                disabled: false,
            })),
        );
    let runtime_id = vm.host_id();
    resources::record(runtime_id, |resources| resources.user_db(id));
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

pub(crate) fn native_userdb_open(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let Some(handle) = user_db_handle(id) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let mut db = handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if db.loaded() {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    }
    // C++ `LevelDb::Open`/`TextDb::Open` 在未加载时先清 `readonly_`。
    db.read_only = false;
    let ok = match &mut db.backend {
        Backend::Level(level) => level.open(),
        Backend::Plain(plain) => {
            let ok = plain.open();
            db.read_only = plain.read_only();
            ok
        }
    };
    Ok(vm.nat_return(fs, &[bool_value(ok)]))
}

pub(crate) fn native_userdb_open_read_only(
    vm: &mut Vm,
    fs: u32,
    nargs: u32,
) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let Some(handle) = user_db_handle(id) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let mut db = handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if db.loaded() {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    }
    let (ok, read_only) = match &mut db.backend {
        // C++ `LevelDb::OpenReadOnly` 先置 `readonly_=true`，即使打开失败也保持。
        Backend::Level(level) => (level.open_read_only(), true),
        // C++ `TextDb::OpenReadOnly` 打开失败时 `readonly_` 保持 false。
        Backend::Plain(plain) => {
            let ok = plain.open_read_only();
            (ok, plain.read_only())
        }
    };
    db.read_only = read_only;
    Ok(vm.nat_return(fs, &[bool_value(ok)]))
}

pub(crate) fn native_userdb_close(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let Some(handle) = user_db_handle(id) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let mut db = handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ok = match &mut db.backend {
        Backend::Level(level) => level.close(),
        Backend::Plain(plain) => plain.close(),
    };
    if ok {
        db.read_only = false;
    }
    Ok(vm.nat_return(fs, &[bool_value(ok)]))
}

pub(crate) fn native_userdb_update(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let key = arg_text(vm, fs, nargs, 1);
    let value = arg_text(vm, fs, nargs, 2);
    let ok = user_db_handle(id).is_some_and(|handle| {
        handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .update(&key, &value)
    });
    Ok(vm.nat_return(fs, &[bool_value(ok)]))
}

pub(crate) fn native_userdb_erase(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let key = arg_text(vm, fs, nargs, 1);
    let ok = user_db_handle(id).is_some_and(|handle| {
        handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .erase(&key)
    });
    Ok(vm.nat_return(fs, &[bool_value(ok)]))
}

pub(crate) fn native_userdb_fetch(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let key = arg_text(vm, fs, nargs, 1);
    let value = user_db_handle(id).and_then(|handle| {
        handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .fetch(&key)
    });
    match value {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

pub(crate) fn native_userdb_loaded(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let loaded = user_db_handle(id).is_some_and(|handle| {
        handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .loaded()
    });
    Ok(vm.nat_return(fs, &[bool_value(loaded)]))
}

fn set_disabled(vm: &mut Vm, fs: u32, nargs: u32, disabled: bool) -> Result<u32, LuaError> {
    if let Some(id) = arg_id(vm, fs, nargs, 0)
        && let Some(handle) = user_db_handle(id)
    {
        handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .disabled = disabled;
    }
    Ok(vm.nat_return(fs, &[]))
}

pub(crate) fn native_userdb_disable(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    set_disabled(vm, fs, nargs, true)
}

pub(crate) fn native_userdb_enable(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    set_disabled(vm, fs, nargs, false)
}

/// `(name, file_name, loaded, read_only, disabled)`。
pub(crate) fn native_userdb_info(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let info = arg_id(vm, fs, nargs, 0)
        .and_then(user_db_handle)
        .map(|handle| {
            let db = handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                db.name.clone(),
                db.file_path.to_string_lossy().to_string(),
                db.loaded(),
                db.read_only,
                db.disabled,
            )
        });
    let Some((name, file_name, loaded, read_only, disabled)) = info else {
        let empty = Value::Str(vm.heap.intern(b""));
        return Ok(vm.nat_return(
            fs,
            &[
                empty,
                empty,
                Value::Bool(false),
                Value::Bool(false),
                Value::Bool(false),
            ],
        ));
    };
    let name_value = Value::Str(vm.heap.intern(name.as_bytes()));
    let file_value = Value::Str(vm.heap.intern(file_name.as_bytes()));
    Ok(vm.nat_return(
        fs,
        &[
            name_value,
            file_value,
            Value::Bool(loaded),
            Value::Bool(read_only),
            Value::Bool(disabled),
        ],
    ))
}

/// `query(prefix)`：未加载返回 0（Lua nil），否则创建快照游标供
/// `DbAccessor` 的 `reset`/`jump`/`iter` 使用。
pub(crate) fn native_userdb_query(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let prefix = arg_text(vm, fs, nargs, 1);
    let Some(handle) = user_db_handle(id) else {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let (kind, mut rows) = {
        let mut db = handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !db.loaded() {
            return Ok(vm.nat_return(fs, &[Value::Int(0)]));
        }
        db.rows()
    };
    // LevelDB 的迭代顺序为字节序；TextDb 的 BTreeMap 按 Rust `str`
    // 字典序（两者对 UTF-8 均为字节序）。
    rows.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let cursor = rows.partition_point(|(key, _)| key.as_str() < prefix.as_str());
    let accessor_id = next_userdb_id();
    accessors()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            accessor_id,
            Arc::new(Mutex::new(LuaDbAccessor {
                kind,
                prefix,
                rows,
                cursor,
            })),
        );
    let runtime_id = vm.host_id();
    resources::record(runtime_id, |resources| resources.accessor(accessor_id));
    Ok(vm.nat_return(fs, &[Value::Int(accessor_id as i64)]))
}

pub(crate) fn native_userdb_accessor_reset(
    vm: &mut Vm,
    fs: u32,
    nargs: u32,
) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let ok = accessor_handle(id).is_some_and(|handle| {
        handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .reset()
    });
    Ok(vm.nat_return(fs, &[bool_value(ok)]))
}

pub(crate) fn native_userdb_accessor_jump(
    vm: &mut Vm,
    fs: u32,
    nargs: u32,
) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[bool_value(false)]));
    };
    let key = arg_text(vm, fs, nargs, 1);
    let ok = accessor_handle(id).is_some_and(|handle| {
        handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .jump(&key)
    });
    Ok(vm.nat_return(fs, &[bool_value(ok)]))
}

/// 返回 `(key, value)`；耗尽或越出 prefix 时返回 0 个值（通用 for 终止）。
pub(crate) fn native_userdb_accessor_next(
    vm: &mut Vm,
    fs: u32,
    nargs: u32,
) -> Result<u32, LuaError> {
    let Some(id) = arg_id(vm, fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[]));
    };
    let row = accessor_handle(id).and_then(|handle| {
        handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .next()
    });
    let Some((key, value)) = row else {
        return Ok(vm.nat_return(fs, &[]));
    };
    let key = Value::Str(vm.heap.intern(key.as_bytes()));
    let value = Value::Str(vm.heap.intern(value.as_bytes()));
    Ok(vm.nat_return(fs, &[key, value]))
}
