use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

use crate::export_state::utilities::export_path_string;

pub const LOCKFILE_VERSION: u64 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_known: Option<bool>,
    pub version: u64,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionArtifactEntry {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageEntry {
    pub title: String,
    pub version: u64,
    pub export_path: String,
    #[serde(default)]
    pub attachments: BTreeMap<String, AttachmentEntry>,
    #[serde(default)]
    pub companion_artifacts: BTreeMap<String, CompanionArtifactEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpaceEntry {
    #[serde(default)]
    pub pages: BTreeMap<String, PageEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OrgEntry {
    #[serde(default)]
    pub spaces: BTreeMap<String, SpaceEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceLock {
    #[serde(default = "default_lockfile_version")]
    pub lockfile_version: u64,
    #[serde(default)]
    pub last_export: String,
    #[serde(default)]
    pub orgs: BTreeMap<String, OrgEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLockRecord {
    pub id: String,
    pub title: String,
    pub version: Option<u64>,
    pub export_path: PathBuf,
    pub base_url: String,
    pub space_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PageLockKey {
    pub base_url: String,
    pub space_key: String,
    pub page_id: String,
}

#[derive(Debug, Clone)]
pub struct LockfileManager {
    lockfile_path: Option<PathBuf>,
    output_path: Option<PathBuf>,
    lock: Option<ConfluenceLock>,
    all_entries_snapshot: BTreeMap<PageLockKey, PageEntry>,
    seen_page_ids: BTreeSet<String>,
    seen_pages: BTreeSet<PageLockKey>,
    dirty: bool,
}

#[derive(Debug)]
struct StagedRemoval {
    original_path: PathBuf,
    staged_path: PathBuf,
}

impl AttachmentEntry {
    #[must_use]
    pub fn new(version: u64, path: impl Into<String>) -> Self {
        Self {
            version_known: Some(true),
            version,
            path: path.into(),
            file_id: None,
            title: None,
        }
    }

    #[must_use]
    pub fn current(
        version: Option<u64>,
        path: impl Into<String>,
        file_id: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self {
            version_known: Some(version.is_some()),
            version: version.unwrap_or_default(),
            path: path.into(),
            file_id: Some(file_id.into()),
            title: Some(title.into()),
        }
    }
}

impl CompanionArtifactEntry {
    #[must_use]
    pub fn new(
        kind: impl Into<String>,
        path: impl Into<String>,
        fingerprint: impl Into<String>,
    ) -> Self {
        Self {
            kind: kind.into(),
            path: path.into(),
            fingerprint: fingerprint.into(),
        }
    }
}

impl PageEntry {
    #[must_use]
    pub fn new(title: impl Into<String>, version: u64, export_path: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            version,
            export_path: export_path.into(),
            attachments: BTreeMap::new(),
            companion_artifacts: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_attachments(
        title: impl Into<String>,
        version: u64,
        export_path: impl Into<String>,
        attachments: BTreeMap<String, AttachmentEntry>,
    ) -> Self {
        Self {
            title: title.into(),
            version,
            export_path: export_path.into(),
            attachments,
            companion_artifacts: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_outputs(
        title: impl Into<String>,
        version: u64,
        export_path: impl Into<String>,
        attachments: BTreeMap<String, AttachmentEntry>,
        companion_artifacts: BTreeMap<String, CompanionArtifactEntry>,
    ) -> Self {
        Self {
            title: title.into(),
            version,
            export_path: export_path.into(),
            attachments,
            companion_artifacts,
        }
    }
}

impl Default for ConfluenceLock {
    fn default() -> Self {
        Self {
            lockfile_version: LOCKFILE_VERSION,
            last_export: String::new(),
            orgs: BTreeMap::new(),
        }
    }
}

impl ConfluenceLock {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Load a lockfile from disk.
    ///
    /// Invalid JSON and older lockfile versions intentionally return an empty
    /// v2 lock so stale or incompatible state cannot delete current exports.
    #[must_use]
    pub fn load(lockfile_path: &Path) -> Self {
        let Ok(content) = fs::read_to_string(lockfile_path) else {
            return Self::new();
        };
        let Ok(lock) = serde_json::from_str::<Self>(&content) else {
            return Self::new();
        };
        if lock.lockfile_version < LOCKFILE_VERSION {
            return Self::new();
        }
        lock
    }

    #[must_use]
    pub fn all_pages(&self) -> BTreeMap<PageLockKey, PageEntry> {
        let mut pages = BTreeMap::new();
        for (base_url, org) in &self.orgs {
            for (space_key, space) in &org.spaces {
                pages.extend(space.pages.iter().map(|(page_id, entry)| {
                    (
                        PageLockKey::new(base_url, space_key, page_id),
                        entry.clone(),
                    )
                }));
            }
        }
        pages
    }

    #[must_use]
    pub fn get_page(&self, page_id: &str) -> Option<&PageEntry> {
        self.orgs
            .values()
            .flat_map(|org| org.spaces.values())
            .find_map(|space| space.pages.get(page_id))
    }

    #[must_use]
    pub fn get_page_for(&self, page: &PageLockRecord) -> Option<&PageEntry> {
        self.orgs
            .get(&page.base_url)?
            .spaces
            .get(&page.space_key)?
            .pages
            .get(&page.id)
    }

    #[must_use]
    pub fn get_page_by_key(&self, key: &PageLockKey) -> Option<&PageEntry> {
        self.orgs
            .get(&key.base_url)?
            .spaces
            .get(&key.space_key)?
            .pages
            .get(&key.page_id)
    }

    pub fn remove_page(&mut self, key: &PageLockKey) {
        if let Some(space) = self
            .orgs
            .get_mut(&key.base_url)
            .and_then(|org| org.spaces.get_mut(&key.space_key))
        {
            space.pages.remove(&key.page_id);
        }
    }

    pub fn add_page(
        &mut self,
        page: &PageLockRecord,
        attachment_entries: BTreeMap<String, AttachmentEntry>,
    ) {
        let companion_artifacts = self
            .get_page_for(page)
            .map(|entry| entry.companion_artifacts.clone())
            .unwrap_or_default();
        self.add_page_with_artifacts(page, attachment_entries, companion_artifacts);
    }

    pub fn add_page_with_artifacts(
        &mut self,
        page: &PageLockRecord,
        attachment_entries: BTreeMap<String, AttachmentEntry>,
        companion_artifacts: BTreeMap<String, CompanionArtifactEntry>,
    ) {
        let Some(version) = page.version else {
            return;
        };
        self.orgs
            .entry(page.base_url.clone())
            .or_default()
            .spaces
            .entry(page.space_key.clone())
            .or_default()
            .pages
            .insert(
                page.id.clone(),
                PageEntry::with_outputs(
                    page.title.clone(),
                    version,
                    export_path_string(&page.export_path),
                    attachment_entries,
                    companion_artifacts,
                ),
            );
    }

    /// Save the lockfile with deterministic key ordering and merge-on-save.
    ///
    /// # Errors
    ///
    /// Returns filesystem or serialization errors from writing the lockfile.
    pub fn save(
        &mut self,
        lockfile_path: &Path,
        delete_pages: &BTreeSet<PageLockKey>,
    ) -> Result<()> {
        let mut existing = Self::load(lockfile_path);
        existing.merge_from(self);
        for page in delete_pages {
            existing.remove_page(page);
        }
        existing.last_export = current_utc_timestamp();

        let json = serde_json::to_string_pretty(&existing).context("serialize lockfile")?;
        atomic_write(lockfile_path, &json).context("write lockfile")?;

        *self = existing;
        Ok(())
    }

    fn merge_from(&mut self, other: &Self) {
        for (org_url, org_entry) in &other.orgs {
            let target_org = self.orgs.entry(org_url.clone()).or_default();
            for (space_key, space_entry) in &org_entry.spaces {
                let target_space = target_org.spaces.entry(space_key.clone()).or_default();
                target_space.pages.extend(space_entry.pages.clone());
            }
        }
    }
}

impl PageLockRecord {
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        version: Option<u64>,
        export_path: impl Into<PathBuf>,
        base_url: impl Into<String>,
        space_key: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            version,
            export_path: export_path.into(),
            base_url: base_url.into(),
            space_key: space_key.into(),
        }
    }

    #[must_use]
    pub fn key(&self) -> PageLockKey {
        PageLockKey::new(&self.base_url, &self.space_key, &self.id)
    }
}

impl PageLockKey {
    #[must_use]
    pub fn new(
        base_url: impl Into<String>,
        space_key: impl Into<String>,
        page_id: impl Into<String>,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            space_key: space_key.into(),
            page_id: page_id.into(),
        }
    }
}

impl LockfileManager {
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            lockfile_path: None,
            output_path: None,
            lock: None,
            all_entries_snapshot: BTreeMap::new(),
            seen_page_ids: BTreeSet::new(),
            seen_pages: BTreeSet::new(),
            dirty: false,
        }
    }

    #[must_use]
    pub fn init(output_path: impl Into<PathBuf>, lockfile_name: &str) -> Self {
        let output_path = output_path.into();
        let lockfile_path = output_path.join(lockfile_name);
        let lock = ConfluenceLock::load(&lockfile_path);
        let all_entries_snapshot = lock.all_pages();
        Self {
            lockfile_path: Some(lockfile_path),
            output_path: Some(output_path),
            lock: Some(lock),
            all_entries_snapshot,
            seen_page_ids: BTreeSet::new(),
            seen_pages: BTreeSet::new(),
            dirty: false,
        }
    }

    #[must_use]
    pub fn lock(&self) -> Option<&ConfluenceLock> {
        self.lock.as_ref()
    }

    #[must_use]
    pub fn snapshot(&self) -> &BTreeMap<PageLockKey, PageEntry> {
        &self.all_entries_snapshot
    }

    #[must_use]
    pub fn seen_page_ids(&self) -> BTreeSet<String> {
        self.seen_page_ids
            .iter()
            .cloned()
            .chain(self.seen_pages.iter().map(|page| page.page_id.clone()))
            .collect()
    }

    /// Record an exported page and persist the lockfile.
    ///
    /// # Errors
    ///
    /// Returns filesystem or serialization errors from saving the lockfile.
    pub fn record_page(
        &mut self,
        page: &PageLockRecord,
        attachment_entries: BTreeMap<String, AttachmentEntry>,
    ) -> Result<()> {
        let companion_artifacts = self
            .lock
            .as_ref()
            .and_then(|lock| lock.get_page_for(page))
            .map(|entry| entry.companion_artifacts.clone())
            .unwrap_or_default();
        self.record_page_with_artifacts(page, attachment_entries, companion_artifacts)
    }

    /// Record an exported page and companion artifact state, then persist the lockfile.
    ///
    /// # Errors
    ///
    /// Returns filesystem or serialization errors from saving the lockfile.
    pub fn record_page_with_artifacts(
        &mut self,
        page: &PageLockRecord,
        attachment_entries: BTreeMap<String, AttachmentEntry>,
        companion_artifacts: BTreeMap<String, CompanionArtifactEntry>,
    ) -> Result<()> {
        let Some(lockfile_path) = self.lockfile_path.clone() else {
            return Ok(());
        };
        let Some(lock) = &self.lock else {
            return Ok(());
        };

        let mut updated_lock = lock.clone();
        updated_lock.add_page_with_artifacts(page, attachment_entries, companion_artifacts);
        updated_lock.save(&lockfile_path, &BTreeSet::new())?;
        self.lock = Some(updated_lock);
        self.seen_page_ids.insert(page.id.clone());
        self.seen_pages.insert(page.key());
        self.dirty = false;
        Ok(())
    }

    pub fn stage_page(
        &mut self,
        page: &PageLockRecord,
        attachment_entries: BTreeMap<String, AttachmentEntry>,
    ) {
        let companion_artifacts = self
            .lock
            .as_ref()
            .and_then(|lock| lock.get_page_for(page))
            .map(|entry| entry.companion_artifacts.clone())
            .unwrap_or_default();
        self.stage_page_with_artifacts(page, attachment_entries, companion_artifacts);
    }

    pub fn stage_page_with_artifacts(
        &mut self,
        page: &PageLockRecord,
        attachment_entries: BTreeMap<String, AttachmentEntry>,
        companion_artifacts: BTreeMap<String, CompanionArtifactEntry>,
    ) {
        let Some(lock) = self.lock.as_mut() else {
            return;
        };

        lock.add_page_with_artifacts(page, attachment_entries, companion_artifacts);
        self.seen_page_ids.insert(page.id.clone());
        self.seen_pages.insert(page.key());
        self.dirty = true;
    }

    /// Persist staged page records once after an export batch.
    ///
    /// # Errors
    ///
    /// Returns filesystem or serialization errors from saving the lockfile.
    pub fn save(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let Some(lockfile_path) = self.lockfile_path.clone() else {
            self.dirty = false;
            return Ok(());
        };
        let Some(lock) = self.lock.as_mut() else {
            self.dirty = false;
            return Ok(());
        };

        lock.save(&lockfile_path, &BTreeSet::new())?;
        self.dirty = false;
        Ok(())
    }

    #[must_use]
    pub fn should_export(&self, page: &PageLockRecord) -> bool {
        let Some(lock) = &self.lock else {
            return true;
        };
        let Some(entry) = lock.get_page_for(page) else {
            return true;
        };
        let Some(version) = page.version else {
            return true;
        };
        if self.output_path.as_ref().is_some_and(|output_path| {
            safe_output_path(output_path, &entry.export_path).is_none_or(|path| !path.exists())
        }) {
            return true;
        }
        if entry.version != version {
            return true;
        }
        let current_export_path = export_path_string(&page.export_path);
        if entry.export_path == current_export_path {
            return false;
        }
        let Some(output_path) = &self.output_path else {
            return true;
        };
        safe_output_path(output_path, &entry.export_path)
            != safe_output_path(output_path, &current_export_path)
    }

    pub fn mark_seen<I, S>(&mut self, page_ids: I)
    where
        I: IntoIterator<Item = S>,
        S: ToString,
    {
        self.seen_page_ids
            .extend(page_ids.into_iter().map(|page_id| page_id.to_string()));
    }

    pub fn mark_seen_pages<I>(&mut self, pages: I)
    where
        I: IntoIterator<Item = PageLockKey>,
    {
        for page in pages {
            self.seen_page_ids.insert(page.page_id.clone());
            self.seen_pages.insert(page);
        }
    }

    #[must_use]
    pub fn unseen_ids(&self) -> BTreeSet<String> {
        self.unseen_pages()
            .into_iter()
            .filter(|page| !self.seen_page_ids.contains(&page.page_id))
            .map(|page| page.page_id)
            .collect()
    }

    #[must_use]
    pub fn unseen_pages(&self) -> BTreeSet<PageLockKey> {
        self.lock.as_ref().map_or_else(BTreeSet::new, |lock| {
            lock.all_pages()
                .keys()
                .filter(|page| !self.seen_pages.contains(*page))
                .cloned()
                .collect()
        })
    }

    /// Remove files and lockfile entries for moved pages or confirmed deleted pages.
    ///
    /// # Errors
    ///
    /// Returns filesystem or serialization errors from saving the lockfile.
    pub fn remove_pages(&mut self, deleted_pages: &BTreeSet<PageLockKey>) -> Result<()> {
        let (Some(lockfile_path), Some(output_path), Some(lock)) = (
            self.lockfile_path.clone(),
            self.output_path.clone(),
            self.lock.as_ref(),
        ) else {
            return Ok(());
        };

        let mut paths_to_remove = Vec::new();
        let mut moved_restore_entries = BTreeMap::new();
        for page in &self.seen_pages {
            if let (Some(old_entry), Some(new_entry)) = (
                self.all_entries_snapshot.get(page),
                lock.get_page_by_key(page),
            ) {
                if old_entry.export_path != new_entry.export_path {
                    let Some(old_path) = safe_output_path(&output_path, &old_entry.export_path)
                    else {
                        let restored_entries = BTreeMap::from([(page.clone(), old_entry.clone())]);
                        let restored_lock =
                            restore_moved_entries(lock, &lockfile_path, &restored_entries)?;
                        self.lock = Some(restored_lock);
                        return Err(anyhow!(
                            "unsafe export path in lockfile: {}",
                            old_entry.export_path
                        ));
                    };
                    let Some(new_path) = safe_output_path(&output_path, &new_entry.export_path)
                    else {
                        let unsafe_path = new_entry.export_path.clone();
                        let restored_entries = BTreeMap::from([(page.clone(), old_entry.clone())]);
                        let restored_lock =
                            restore_moved_entries(lock, &lockfile_path, &restored_entries)?;
                        self.lock = Some(restored_lock);
                        return Err(anyhow!("unsafe export path in lockfile: {unsafe_path}"));
                    };
                    if old_path != new_path {
                        paths_to_remove.push(old_path);
                        moved_restore_entries.insert(page.clone(), old_entry.clone());
                    }
                }
            }
        }

        let mut removed_ids = BTreeSet::new();
        for page in deleted_pages {
            if let Some(entry) = lock.get_page_by_key(page) {
                let Some(path) = safe_output_path(&output_path, &entry.export_path) else {
                    return Err(anyhow!(
                        "unsafe export path in lockfile: {}",
                        entry.export_path
                    ));
                };
                paths_to_remove.push(path);
                removed_ids.insert(page.clone());
            }
        }

        let staged_removals = match stage_removals(&output_path, &paths_to_remove) {
            Ok(staged_removals) => staged_removals,
            Err(error) => {
                if let Ok(restored_lock) =
                    restore_moved_entries(lock, &lockfile_path, &moved_restore_entries)
                {
                    self.lock = Some(restored_lock);
                }
                return Err(error.into());
            }
        };

        if !removed_ids.is_empty() || !staged_removals.is_empty() {
            let mut updated_lock = lock.clone();
            if let Err(error) = updated_lock.save(&lockfile_path, &removed_ids) {
                restore_staged_removals(&staged_removals);
                if let Ok(restored_lock) =
                    restore_moved_entries(lock, &lockfile_path, &moved_restore_entries)
                {
                    self.lock = Some(restored_lock);
                }
                return Err(error);
            }
            self.lock = Some(updated_lock);
            self.dirty = false;
        }

        for staged_removal in staged_removals {
            let _ = fs::remove_file(staged_removal.staged_path);
        }
        Ok(())
    }

    #[must_use]
    pub fn get_page_attachment_entries(&self, page_id: &str) -> BTreeMap<String, AttachmentEntry> {
        self.lock
            .as_ref()
            .and_then(|lock| lock.get_page(page_id))
            .map_or_else(BTreeMap::new, |entry| entry.attachments.clone())
    }

    #[must_use]
    pub fn get_page_attachment_entries_for(
        &self,
        page: &PageLockKey,
    ) -> BTreeMap<String, AttachmentEntry> {
        self.lock
            .as_ref()
            .and_then(|lock| lock.get_page_by_key(page))
            .map_or_else(BTreeMap::new, |entry| entry.attachments.clone())
    }

    #[must_use]
    pub fn get_page_entry_for(&self, page: &PageLockKey) -> Option<PageEntry> {
        self.lock
            .as_ref()
            .and_then(|lock| lock.get_page_by_key(page))
            .cloned()
    }
}

#[must_use]
pub fn fetch_deleted_page_ids<F, E>(
    pages: &[PageLockKey],
    batch_size: usize,
    mut fetch_existing_ids: F,
) -> BTreeSet<PageLockKey>
where
    F: FnMut(&str, &[String]) -> Result<BTreeSet<String>, E>,
{
    if pages.is_empty() {
        return BTreeSet::new();
    }
    let effective_batch_size = batch_size.max(1);
    let mut pages_by_base_url = BTreeMap::<String, Vec<PageLockKey>>::new();
    for page in pages {
        pages_by_base_url
            .entry(page.base_url.clone())
            .or_default()
            .push(page.clone());
    }

    let mut deleted = BTreeSet::new();
    for (base_url, pages) in pages_by_base_url {
        for batch in pages.chunks(effective_batch_size) {
            let batch_ids = batch
                .iter()
                .map(|page| page.page_id.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            let Ok(existing_ids) = fetch_existing_ids(&base_url, &batch_ids) else {
                return BTreeSet::new();
            };
            deleted.extend(
                batch
                    .iter()
                    .filter(|page| !existing_ids.contains(&page.page_id))
                    .cloned(),
            );
        }
    }
    deleted
}

fn default_lockfile_version() -> u64 {
    LOCKFILE_VERSION
}

#[must_use]
pub fn safe_output_path(output_path: &Path, export_path: impl AsRef<Path>) -> Option<PathBuf> {
    let mut relative = PathBuf::new();
    let export_path = export_path.as_ref();
    if export_path.is_absolute() {
        return None;
    }
    let raw = export_path.to_string_lossy();
    if raw.starts_with(['/', '\\']) || has_windows_drive_prefix(&raw) {
        return None;
    }
    for segment in raw.split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." => return None,
            _ => relative.push(segment),
        }
    }
    Some(output_path.join(relative))
}

fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Resolve a lockfile or rendered export path under the configured output root.
///
/// # Errors
///
/// Returns an error when the relative path would escape the output root.
pub fn resolve_safe_output_path(
    output_path: &Path,
    export_path: impl AsRef<Path>,
) -> Result<PathBuf> {
    let export_path = export_path.as_ref();
    let path = safe_output_path(output_path, export_path)
        .ok_or_else(|| anyhow!("unsafe export path in lockfile: {}", export_path.display()))?;
    reject_symlink_escape(output_path, &path)?;
    Ok(path)
}

/// Check whether a managed export file exists under the configured output root.
///
/// # Errors
///
/// Returns an error when the relative path would escape the output root.
pub fn output_file_exists(output_path: &Path, export_path: impl AsRef<Path>) -> Result<bool> {
    let path = resolve_safe_output_path(output_path, export_path)?;
    match fs::metadata(&path) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).with_context(|| format!("failed to inspect {}", path.display())),
    }
}

/// Safely remove one recorded stale managed file under the configured output root.
///
/// The file is first staged through the same rename-based path used by page cleanup. Missing files
/// are treated as already removed.
///
/// # Errors
///
/// Returns an error when the path is unsafe, crosses a symlink, points to a directory, or cannot be
/// staged for removal.
pub fn remove_stale_output_file(output_path: &Path, export_path: impl AsRef<Path>) -> Result<bool> {
    let path = resolve_safe_output_path(output_path, export_path)?;
    let Some(staged_removal) = stage_removal(output_path, &path)? else {
        return Ok(false);
    };
    let staged_path = staged_removal.staged_path.clone();
    if let Err(error) = fs::remove_file(&staged_path) {
        restore_staged_removals(&[staged_removal]);
        return Err(error)
            .with_context(|| format!("failed to remove stale export {}", path.display()));
    }
    Ok(true)
}

fn stage_removals(output_path: &Path, paths: &[PathBuf]) -> io::Result<Vec<StagedRemoval>> {
    let mut staged_removals = Vec::new();
    for path in paths {
        match stage_removal(output_path, path) {
            Ok(Some(staged_removal)) => staged_removals.push(staged_removal),
            Ok(None) => {}
            Err(error) => {
                restore_staged_removals(&staged_removals);
                return Err(error);
            }
        }
    }
    Ok(staged_removals)
}

fn stage_removal(output_path: &Path, path: &Path) -> io::Result<Option<StagedRemoval>> {
    reject_symlink_escape(output_path, path)?;
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::IsADirectory,
            format!("export path is not a file: {}", path.display()),
        ));
    }
    let staged_path = temporary_removal_path(path);
    fs::rename(path, &staged_path)?;
    Ok(Some(StagedRemoval {
        original_path: path.to_path_buf(),
        staged_path,
    }))
}

fn reject_symlink_escape(output_path: &Path, path: &Path) -> io::Result<()> {
    let relative_path = path.strip_prefix(output_path).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("export path is outside output root: {}", path.display()),
        )
    })?;
    let mut current = output_path.to_path_buf();
    for component in relative_path.components() {
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("export path crosses a symlink: {}", current.display()),
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn restore_staged_removals(staged_removals: &[StagedRemoval]) {
    for staged_removal in staged_removals.iter().rev() {
        if staged_removal.staged_path.exists() {
            let _ = fs::rename(&staged_removal.staged_path, &staged_removal.original_path);
        }
    }
}

fn restore_moved_entries(
    lock: &ConfluenceLock,
    lockfile_path: &Path,
    entries: &BTreeMap<PageLockKey, PageEntry>,
) -> Result<ConfluenceLock> {
    if entries.is_empty() {
        return Ok(lock.clone());
    }
    let mut restored_lock = lock.clone();
    for (key, entry) in entries {
        restored_lock
            .orgs
            .entry(key.base_url.clone())
            .or_default()
            .spaces
            .entry(key.space_key.clone())
            .or_default()
            .pages
            .insert(key.page_id.clone(), entry.clone());
    }
    restored_lock.save(lockfile_path, &BTreeSet::new())?;
    Ok(restored_lock)
}

fn atomic_write(path: &Path, content: &str) -> io::Result<()> {
    atomic_write_with_rename(path, content, |from, to| fs::rename(from, to))
}

fn atomic_write_with_rename(
    path: &Path,
    content: &str,
    mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = temporary_path(path);
    let result = (|| {
        fs::write(&tmp_path, content)?;
        match rename(&tmp_path, path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                replace_after_permission_denied(&tmp_path, path, &mut rename)
            }
            Err(error) => Err(error),
        }
    })();
    if result.is_err() && tmp_path.exists() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

fn replace_after_permission_denied(
    tmp_path: &Path,
    path: &Path,
    rename: &mut impl FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    if path.exists() {
        return replace_with_backup(tmp_path, path, rename);
    }
    rename(tmp_path, path)
}

fn replace_with_backup(
    tmp_path: &Path,
    path: &Path,
    rename: &mut impl FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let backup_path = temporary_backup_path(path);
    fs::copy(path, &backup_path)?;
    fs::remove_file(path)?;
    match rename(tmp_path, path) {
        Ok(()) => {
            let _ = fs::remove_file(&backup_path);
            Ok(())
        }
        Err(error) => {
            let _ = rename(&backup_path, path);
            Err(error)
        }
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    temporary_path_with_suffix(path, "tmp")
}

fn temporary_backup_path(path: &Path) -> PathBuf {
    temporary_path_with_suffix(path, "bak")
}

fn temporary_removal_path(path: &Path) -> PathBuf {
    temporary_path_with_suffix(path, "delete")
}

fn temporary_path_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("confluence-lock.json");
    path.with_file_name(format!(
        ".{file_name}.{}-{nanos}.{suffix}",
        std::process::id()
    ))
}

fn current_utc_timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let days = i64::try_from(seconds / 86_400).unwrap_or(i64::MAX);
    let seconds_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}+00:00")
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u64, u64) {
    let days = days_since_epoch + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);
    (
        year,
        u64::try_from(month).unwrap_or(1),
        u64::try_from(day).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn permission_denied_replace_falls_back_for_missing_destination() {
        let workspace = temp_workspace("lockfile-permission-fallback-missing");
        let path = workspace.join("confluence-lock.json");
        let calls = Cell::new(0);

        atomic_write_with_rename(&path, "new", |from, to| {
            calls.set(calls.get() + 1);
            if calls.get() == 1 {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "held"));
            }
            fs::rename(from, to)
        })
        .expect("fallback should create file");

        assert_eq!(fs::read_to_string(&path).expect("read created"), "new");
        assert_eq!(calls.get(), 2);
        assert!(tmp_files(&workspace, "tmp").is_empty());
        assert!(tmp_files(&workspace, "bak").is_empty());
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn permission_denied_replace_falls_back_after_backing_up_original() {
        let workspace = temp_workspace("lockfile-permission-fallback");
        let path = workspace.join("confluence-lock.json");
        fs::write(&path, "old").expect("write original");
        let calls = Cell::new(0);

        atomic_write_with_rename(&path, "new", |from, to| {
            calls.set(calls.get() + 1);
            if calls.get() == 1 {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "held"));
            }
            fs::rename(from, to)
        })
        .expect("fallback should replace file");

        assert_eq!(fs::read_to_string(&path).expect("read replaced"), "new");
        assert_eq!(calls.get(), 2);
        assert!(tmp_files(&workspace, "tmp").is_empty());
        assert!(tmp_files(&workspace, "bak").is_empty());
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn failed_replace_preserves_original_and_cleans_tmp() {
        let workspace = temp_workspace("lockfile-save-preserves-original");
        let path = workspace.join("confluence-lock.json");
        fs::write(&path, "old").expect("write original");

        let error =
            atomic_write_with_rename(&path, "new", |_, _| Err(io::Error::other("disk error")))
                .expect_err("replace failure should surface");

        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert_eq!(fs::read_to_string(&path).expect("read original"), "old");
        assert!(tmp_files(&workspace, "tmp").is_empty());
        let _ = fs::remove_dir_all(workspace);
    }

    #[test]
    fn failed_permission_fallback_restores_original_from_backup() {
        let workspace = temp_workspace("lockfile-save-restores-backup");
        let path = workspace.join("confluence-lock.json");
        fs::write(&path, "old").expect("write original");
        let calls = Cell::new(0);

        let error = atomic_write_with_rename(&path, "new", |from, to| {
            calls.set(calls.get() + 1);
            match calls.get() {
                1 => Err(io::Error::new(io::ErrorKind::PermissionDenied, "held")),
                2 => Err(io::Error::other("rename failed")),
                _ => fs::rename(from, to),
            }
        })
        .expect_err("fallback rename should fail");

        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert_eq!(fs::read_to_string(&path).expect("read restored"), "old");
        assert!(tmp_files(&workspace, "tmp").is_empty());
        assert!(tmp_files(&workspace, "bak").is_empty());
        let _ = fs::remove_dir_all(workspace);
    }

    fn temp_workspace(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "confluence-to-markdown-{prefix}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp workspace");
        path
    }

    fn tmp_files(path: &Path, suffix: &str) -> Vec<PathBuf> {
        fs::read_dir(path)
            .expect("read workspace")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == suffix)
            })
            .collect()
    }
}
