//! 维护线程生命周期（`Deployer::StartMaintenance` / `IsMaintenanceMode` / `Join`）。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;

use crate::{DistributionIdentity, TraitsConfig, XimeApi};

static RUNNING: AtomicBool = AtomicBool::new(false);

fn thread_slot() -> &'static Mutex<Option<JoinHandle<()>>> {
    static SLOT: OnceLock<Mutex<Option<JoinHandle<()>>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub(crate) fn is_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskSet {
    Maintenance,
    Sync,
}

pub(crate) struct Worker {
    pub(crate) tasks: TaskSet,
    pub(crate) traits: TraitsConfig,
    pub(crate) identity: DistributionIdentity,
    pub(crate) deploy_user_id: String,
    pub(crate) shared_data_dir: Option<std::path::PathBuf>,
    pub(crate) prebuilt_data_dir: Option<std::path::PathBuf>,
    pub(crate) staging_dir: Option<std::path::PathBuf>,
    pub(crate) sync_dir: Option<std::path::PathBuf>,
    pub(crate) app_name: String,
    pub(crate) backup_config_files: bool,
}

impl Worker {
    fn run(self) -> bool {
        let mut api = XimeApi::new();
        api.configure_traits(&self.traits);
        api.identity = self.identity;
        api.restore_deployer_state(crate::facade::DeployerState {
            shared_data_dir: self.shared_data_dir,
            prebuilt_data_dir: self.prebuilt_data_dir,
            staging_dir: self.staging_dir,
            sync_dir: self.sync_dir,
            app_name: self.app_name,
            backup_config_files: self.backup_config_files,
            deploy_user_id: self.deploy_user_id,
        });
        let started = std::time::Instant::now();
        let _ = started;
        let ok = match self.tasks {
            TaskSet::Maintenance => {
                let workspace = api.workspace_update();
                let upgraded = api.user_dict_upgrade();
                let cleaned = api.cleanup_trash();
                workspace && upgraded && cleaned
            }
            TaskSet::Sync => {
                let installed = api.installation_update();
                let backed = api.backup_config_files_task();
                let synced = api.user_dict_sync();
                installed && backed && synced
            }
        };
        let _ = &mut api;
        ok
    }
}

/// 在后台线程执行维护任务；已有维护线程时返回 false。
pub(crate) fn spawn(worker: Worker) -> bool {
    let mut slot = thread_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if RUNNING.load(Ordering::SeqCst) {
        return false;
    }
    RUNNING.store(true, Ordering::SeqCst);
    let handle = std::thread::spawn(move || {
        crate::c_api_table::notify_global("deploy", "start");
        let ok = worker.run();
        crate::c_api_table::notify_global("deploy", if ok { "success" } else { "failure" });
        RUNNING.store(false, Ordering::SeqCst);
    });
    *slot = Some(handle);
    true
}

/// 等待后台维护线程结束。
pub(crate) fn join() {
    let handle = thread_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    if let Some(handle) = handle {
        let _ = handle.join();
    }
    RUNNING.store(false, Ordering::SeqCst);
}

pub(crate) fn snapshot(api: &mut XimeApi, tasks: TaskSet, _full_check: bool) -> Worker {
    Worker {
        tasks,
        traits: TraitsConfig {
            shared_data_dir: api
                .shared_data_dir
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            user_data_dir: api
                .data_dir
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            distribution_name: Some(api.identity.distribution_name.clone()),
            distribution_code_name: Some(api.identity.distribution_code_name.clone()),
            distribution_version: Some(api.identity.distribution_version.clone()),
            app_name: Some(api.app_name.clone()),
            prebuilt_data_dir: api
                .prebuilt_data_dir
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            staging_dir: api
                .staging_dir
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
        },
        identity: api.identity.clone(),
        deploy_user_id: api.deployer_user_id().to_string(),
        shared_data_dir: api.shared_data_dir.clone(),
        prebuilt_data_dir: api.prebuilt_data_dir.clone(),
        staging_dir: api.staging_dir.clone(),
        sync_dir: api.sync_dir.clone(),
        app_name: api.app_name.clone(),
        backup_config_files: api.backup_config_files,
    }
}

/// `RimeStartMaintenance`：同步检查 + 异步调度三个维护任务。
pub(crate) fn start_maintenance(api: &mut XimeApi, full_check: bool) -> bool {
    let _ = api.clean_old_log_files();
    if !api.installation_update() {
        return false;
    }
    if !full_check && !api.detect_modifications() {
        return false;
    }
    if is_running() {
        return false;
    }
    let worker = snapshot(api, TaskSet::Maintenance, full_check);
    spawn(worker)
}

/// `RimeSyncUserData` 调度的同步任务集。
pub(crate) fn start_sync(api: &mut XimeApi) -> bool {
    if is_running() {
        return false;
    }
    let worker = snapshot(api, TaskSet::Sync, true);
    spawn(worker)
}
