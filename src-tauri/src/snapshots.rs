use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dockforge_core::{DockerOverview, StackSummary, TemplateLibraryManager};
use dockforge_docker::DockerEngine;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

#[derive(Default)]
pub struct DockerSnapshots(tokio::sync::Mutex<Option<Snapshot>>);

struct Snapshot {
    value: DockerOverview,
    created: Instant,
    readers: HashSet<String>,
}

impl DockerSnapshots {
    pub async fn read(&self, window: &str, poll: bool) -> DockerOverview {
        let mut slot = self.0.lock().await;
        // 一个窗口每轮只复用一次其他窗口的结果。手动刷新、操作完成后总是重新查询。
        if let Some(snapshot) = slot.as_mut() {
            if poll
                && snapshot.created.elapsed() < Duration::from_secs(10)
                && snapshot.readers.insert(window.to_owned())
            {
                return snapshot.value.clone();
            }
        }
        let value = match DockerEngine::connect_local() {
            Ok(engine) => engine.overview().await,
            Err(err) => DockerOverview {
                connected: false,
                server_version: None,
                api_version: None,
                error: Some(err.to_string()),
                containers: Vec::new(),
                images: Vec::new(),
                volumes: Vec::new(),
                networks: Vec::new(),
            },
        };
        *slot = Some(Snapshot {
            value: value.clone(),
            created: Instant::now(),
            readers: HashSet::from([window.to_owned()]),
        });
        value
    }
}

#[derive(Default)]
pub struct LibraryMonitor {
    watcher: Option<RecommendedWatcher>,
    root: PathBuf,
    paths: HashSet<PathBuf>,
    dirty: Arc<AtomicBool>,
    scanned: Option<Instant>,
}

pub type LibraryState = Arc<Mutex<LibraryMonitor>>;

impl LibraryMonitor {
    pub fn scan(
        &mut self,
        library: &TemplateLibraryManager,
        poll: bool,
    ) -> dockforge_core::Result<Option<Vec<StackSummary>>> {
        // 只监听摘要实际读取的两层目录，避免监听数据库卷等深层目录。
        // 监听不受支持时回退为轮询。定期重新核对，覆盖休眠、网络盘等丢事件场景。
        if poll
            && self.watcher.is_some()
            && self.root == library.root()
            && self
                .scanned
                .is_some_and(|t| t.elapsed() < Duration::from_secs(120))
            && !self.dirty.load(Ordering::Acquire)
        {
            return Ok(None);
        }
        self.scanned = None;
        self.dirty.store(false, Ordering::Release);
        let stacks = library.list_stacks()?;
        let paths: HashSet<_> = std::iter::once(library.root().to_owned())
            .chain(stacks.iter().map(|stack| PathBuf::from(&stack.path)))
            .collect();
        if self.watcher.is_none() || paths != self.paths {
            self.watcher = self.watch(&paths).ok();
            self.root = library.root().to_owned();
            self.paths = paths;
            // 注册监听前发生的更改可能没有事件，下一轮补读一次。
            self.dirty.store(true, Ordering::Release);
        }
        self.scanned = Some(Instant::now());
        Ok(Some(stacks))
    }

    fn watch(&self, paths: &HashSet<PathBuf>) -> notify::Result<RecommendedWatcher> {
        let dirty = Arc::clone(&self.dirty);
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            if !matches!(event, Ok(e) if e.kind.is_access()) {
                dirty.store(true, Ordering::Release);
            }
        })?;
        for path in paths {
            watcher.watch(path, RecursiveMode::NonRecursive)?;
        }
        Ok(watcher)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_respects_dirty_manual_fallback_and_changed_library() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("nested");
        std::fs::create_dir(&nested).unwrap();
        let root = TemplateLibraryManager::new(dir.path());
        let mut monitor = LibraryMonitor::default();
        assert_eq!(monitor.scan(&root, false).unwrap().unwrap().len(), 1);
        monitor.scan(&root, true).unwrap();
        if monitor.watcher.is_some() {
            assert!(monitor.scan(&root, true).unwrap().is_none());
        }
        monitor.dirty.store(true, Ordering::Release);
        assert!(monitor.scan(&root, true).unwrap().is_some());
        assert!(monitor.scan(&root, false).unwrap().is_some());
        let child = TemplateLibraryManager::new(nested);
        assert!(monitor.scan(&child, true).unwrap().unwrap().is_empty());
        monitor.watcher = None;
        assert!(monitor.scan(&child, true).unwrap().is_some());
    }
}
