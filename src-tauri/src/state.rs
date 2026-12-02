// 应用级状态：数据目录、记录、缓存。
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::Instant;

use crate::auto_loop::LoopInner;
use crate::models::{ProbeInfo, Run};

pub struct ExeCache {
    pub path: String,
    pub source: String,
    pub at: Instant,
}

pub struct ProbeCache {
    pub info: ProbeInfo,
    pub at: Instant,
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub runs_path: PathBuf,
    pub shot_dir: PathBuf,
    pub runs: Mutex<Vec<Run>>,
    pub exe_cache: Mutex<Option<ExeCache>>,
    pub probe_cache: Mutex<Option<ProbeCache>>,
    pub busy: AtomicBool,
    pub abort: AtomicBool,
    pub loop_state: Mutex<LoopInner>,
    pub version: String,
}

impl AppState {
    pub fn new(data_dir: PathBuf, config_path: PathBuf, version: String) -> Self {
        let runs_path = data_dir.join("runs.json");
        let shot_dir = data_dir.join("shots");
        Self {
            data_dir,
            config_path,
            runs_path,
            shot_dir,
            runs: Mutex::new(Vec::new()),
            exe_cache: Mutex::new(None),
            probe_cache: Mutex::new(None),
            busy: AtomicBool::new(false),
            abort: AtomicBool::new(false),
            loop_state: Mutex::new(LoopInner::default()),
            version,
        }
    }
}
