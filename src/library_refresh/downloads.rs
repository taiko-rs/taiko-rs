use crate::{Entry, State, custom, download, library, main_maps};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

enum Install {
    Import,
    Update,
}

pub(crate) struct InstalledMaps {
    pub(crate) reveal: Vec<PathBuf>,
    pub(crate) added: usize,
    pub(crate) rewritten: usize,
}

impl State {
    pub(crate) fn append_maps(&mut self, fresh: Vec<Entry>) {
        let start = self.library.len();
        self.library.extend(fresh);
        self.library_indices.extend(&self.library, start);
        self.journey.invalidate_library_index();
        self.apply_cached_statuses();
        self.status_sweep_due = Some(Instant::now() + Duration::from_secs(10));
        if let Some(info) = &self.mapinfo {
            info.extend(
                self.library[start..]
                    .iter()
                    .enumerate()
                    .map(|(k, e)| (start + k, e.path.clone(), e.modified, e.size))
                    .collect(),
            );
            self.mapinfo_sorted = false;
        }
        self.list_collections();
        self.select.refilter(&self.library);
    }

    fn reconcile_install(&mut self, folder: &Path, install: Install) -> (Vec<Entry>, usize) {
        let mut scanned: HashMap<PathBuf, Entry> =
            library::scan(&[folder.to_path_buf()], &AtomicUsize::new(0), &mut |_| {})
                .into_iter()
                .map(|entry| (entry.path.clone(), entry))
                .collect();
        let mut changed = Vec::new();
        for (index, entry) in self.library.iter_mut().enumerate() {
            let in_scope = match install {
                Install::Import => entry.path.starts_with(folder),
                Install::Update => entry.path.parent() == Some(folder),
            };
            if !in_scope {
                continue;
            }
            let Some(new) = scanned.remove(&entry.path) else {
                if matches!(install, Install::Update) || !entry.path.exists() {
                    self.select.gone.insert(entry.path.clone());
                }
                continue;
            };
            if matches!(install, Install::Import)
                && (new.size, new.modified) == (entry.size, entry.modified)
            {
                continue;
            }
            *entry = new;
            self.select.edited.remove(&entry.path);
            self.select.gone.remove(&entry.path);
            changed.push((index, entry.path.clone(), entry.modified, entry.size));
        }
        let rewritten = changed.len();
        if rewritten > 0 {
            self.invalidate_library_indices();
        }
        self.maps_rewritten(changed);
        let mut fresh: Vec<Entry> = scanned.into_values().collect();
        fresh.sort_by(|a, b| a.path.cmp(&b.path));
        (fresh, rewritten)
    }

    pub(crate) fn reread_set(&mut self, folder: &Path) {
        let (fresh, _) = self.reconcile_install(folder, Install::Update);
        self.append_maps(fresh);
    }

    pub(crate) fn install_download(
        &mut self,
        set: &download::SetInfo,
        folder: &Path,
    ) -> InstalledMaps {
        let (fresh, rewritten) = self.reconcile_install(folder, Install::Import);
        let maps = if fresh.is_empty() {
            main_maps(self.library.iter().filter(|e| e.path.starts_with(folder)))
        } else {
            main_maps(fresh.iter())
        };
        let added = fresh.len();
        self.append_maps(fresh);
        match &set.custom {
            Some(custom) => {
                self.select
                    .custom_folder
                    .insert(folder.to_path_buf(), set.id);
                if custom.approved {
                    self.select.custom_approved.insert(set.id);
                }
                self.select.refilter(&self.library);
            }
            None => match custom::sidecar_id(folder) {
                Some(id) => {
                    self.select.custom_folder.insert(folder.to_path_buf(), id);
                    self.select.custom_updates.remove(&id);
                    self.select.edited.retain(|p| !p.starts_with(folder));
                    self.custom_asked = None;
                    self.select.refilter(&self.library);
                }
                None => {
                    self.library_indices
                        .record_install(&self.library, &self.select.gone, set.id)
                }
            },
        }
        InstalledMaps {
            reveal: maps,
            added,
            rewritten,
        }
    }
}
