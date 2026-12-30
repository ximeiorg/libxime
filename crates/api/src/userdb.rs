pub(crate) enum UserDbOp {
    Update(String, String),
    Delete(String),
}

/// 用户词典的写线程：独占一个常开的 LevelDB，按投递顺序落盘。
///
/// 主线程只做「取走脏词条 + 投递」，不等 I/O；LevelDB 是单线程实现，
/// 合并会阻塞写调用，放到这里就不会卡按键。
pub(crate) struct UserDbWriter {
    queue: std::sync::Arc<std::sync::Mutex<Vec<UserDbOp>>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<dict::user_db::LevelDbUserDb>>,
}

impl UserDbWriter {
    pub(crate) fn spawn(
        path: &std::path::Path,
        dirty_owner: Option<dict::user_dictionary::UserDictionary>,
        user_id: String,
    ) -> Option<Self> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".userdb"))
            .unwrap_or("user");
        let mut db = dict::user_db::LevelDbUserDb::new(path)
            .with_name(name)
            .with_user_id(user_id);
        if !db.open() {
            return None;
        }
        let queue = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_queue = std::sync::Arc::clone(&queue);
        let worker_stop = std::sync::Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let apply =
                |db: &mut dict::user_db::LevelDbUserDb,
                 ops: Vec<UserDbOp>,
                 owner: Option<&dict::user_dictionary::UserDictionary>| {
                    let mut persisted = Vec::new();
                    for op in ops {
                        match op {
                            UserDbOp::Update(key, value) => {
                                if db.update(&key, &value) {
                                    persisted.push((key, value));
                                }
                            }
                            UserDbOp::Delete(key) => {
                                db.erase(&key);
                            }
                        }
                    }
                    if let Some(owner) = owner {
                        owner.confirm_dirty_entries(&persisted);
                    }
                };
            loop {
                let batch: Vec<UserDbOp> = {
                    let mut queue = worker_queue
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    std::mem::take(&mut *queue)
                };
                apply(&mut db, batch, dirty_owner.as_ref());
                if worker_stop.load(std::sync::atomic::Ordering::SeqCst) {
                    // 收尾：把退出前又投递进来的写完再走。
                    let rest: Vec<UserDbOp> = {
                        let mut queue = worker_queue
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        std::mem::take(&mut *queue)
                    };
                    if rest.is_empty() {
                        return db;
                    }
                    apply(&mut db, rest, dirty_owner.as_ref());
                    return db;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        });
        Some(Self {
            queue,
            stop,
            handle: Some(handle),
        })
    }

    pub(crate) fn push(&self, entries: Vec<(String, String)>) {
        if entries.is_empty() {
            return;
        }
        if let Ok(mut queue) = self.queue.lock() {
            queue.extend(
                entries
                    .into_iter()
                    .map(|(key, value)| UserDbOp::Update(key, value)),
            );
        }
    }

    pub(crate) fn push_ops(&self, ops: Vec<UserDbOp>) {
        if ops.is_empty() {
            return;
        }
        if let Ok(mut queue) = self.queue.lock() {
            queue.extend(ops);
        }
    }

    /// 等写线程把队列写完并退出，返回它持有的库（由调用方决定是否关闭）。
    pub(crate) fn shutdown(&mut self) -> Option<dict::user_db::LevelDbUserDb> {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        self.handle.take().and_then(|handle| handle.join().ok())
    }
}

impl Drop for UserDbWriter {
    fn drop(&mut self) {
        // 会话被关掉时也要停线程并释放句柄，否则库一直被占着，
        // 外部（设置程序）打不开。
        if let Some(db) = self.shutdown() {
            drop(db);
        }
    }
}

/// 文本后端的写盘：`db_class: tabledb` 直接覆盖写 TSV 文件。
pub(crate) fn sync_tabledb(
    user_dict: &dict::user_dictionary::UserDictionary,
    path: &std::path::Path,
) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(".userdb.txt"))
        .unwrap_or("user");
    let text = user_dict.export_tsv(name);
    std::fs::write(path, text).is_ok()
}
