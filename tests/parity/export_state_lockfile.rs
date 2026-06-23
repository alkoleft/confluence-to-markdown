use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use confluence_to_markdown::export_state::lockfile::{
    AttachmentEntry, CompanionArtifactEntry, ConfluenceLock, LockfileManager, OrgEntry, PageEntry,
    PageLockKey, PageLockRecord, SpaceEntry, fetch_deleted_page_ids, output_file_exists,
    remove_stale_output_file, resolve_safe_output_path,
};
use serde_json::Value;

const LOCKFILE_NAME: &str = "confluence-lock.json";
const TEST_BASE_URL: &str = "https://test.atlassian.net";
const TEST_SPACE_KEY: &str = "TEST";

#[test]
fn lockfile_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/export_state_lockfile.rs",
    );
}

#[test]
fn init_creates_empty_lock_when_no_lockfile() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-init-empty");

    let manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    let lock = manager.lock().expect("lock initialized");
    assert!(lock.orgs.is_empty());
    assert!(manager.snapshot().is_empty());
    assert!(manager.seen_page_ids().is_empty());
}

#[test]
fn init_loads_existing_lockfile_and_snapshots_entries() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-init-load");
    let path = workspace.path(LOCKFILE_NAME);
    let mut lock = lock_with_pages(BTreeMap::from([
        ("100".to_string(), PageEntry::new("A", 1, "a.md")),
        ("200".to_string(), PageEntry::new("B", 2, "b.md")),
    ]));
    lock.save(&path, &BTreeSet::new()).expect("save lock");

    let manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    assert_eq!(
        manager
            .lock()
            .and_then(|lock| lock.get_page("100"))
            .map(|entry| entry.version),
        Some(1)
    );
    assert_eq!(
        manager
            .snapshot()
            .keys()
            .map(|page| page.page_id.clone())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["100".to_string(), "200".to_string()])
    );
    assert!(manager.seen_page_ids().is_empty());
}

#[test]
fn init_discards_v1_lockfile() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-init-v1");
    workspace.write(
        LOCKFILE_NAME,
        r#"{"lockfile_version":1,"last_export":"2025-01-01T00:00:00+00:00","pages":{"100":{"title":"Old","version":1,"export_path":"old.md"}}}"#,
    );

    let manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    assert!(manager.lock().expect("lock initialized").orgs.is_empty());
}

#[test]
fn invalid_lockfile_loads_as_empty_lock() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-invalid");
    workspace.write(LOCKFILE_NAME, "{not json");

    let lock = ConfluenceLock::load(&workspace.path(LOCKFILE_NAME));

    assert!(lock.orgs.is_empty());
}

#[test]
fn record_page_creates_lockfile_updates_entries_and_marks_seen() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-record");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);
    let first_page = page("100", 1, "space/Page A.md");

    manager
        .record_page(&first_page, BTreeMap::new())
        .expect("record page");

    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    let pages = saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]
        .as_object()
        .expect("pages object");
    assert_eq!(pages["100"]["version"], 1);
    assert!(manager.seen_page_ids().contains("100"));

    let updated_page = page("100", 2, "space/Page A.md");
    manager
        .record_page(&updated_page, BTreeMap::new())
        .expect("update page");
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert_eq!(
        saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"]["version"],
        2
    );
}

#[test]
fn record_page_is_noop_when_manager_is_disabled() {
    let mut manager = LockfileManager::disabled();

    manager
        .record_page(&page("100", 1, "space/Page A.md"), BTreeMap::new())
        .expect("disabled record is no-op");

    assert!(manager.lock().is_none());
}

#[test]
fn record_page_preserves_in_memory_state_when_save_fails() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-record-save-fails");
    fs::create_dir(workspace.path(LOCKFILE_NAME)).expect("create lockfile path directory");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    let error = manager
        .record_page(&page("100", 1, "space/Page A.md"), BTreeMap::new())
        .expect_err("record should fail when lockfile path is a directory");

    assert!(error.to_string().contains("write lockfile"), "{error:#}");
    assert!(
        manager
            .lock()
            .expect("lock remains initialized")
            .orgs
            .is_empty()
    );
    assert!(manager.seen_page_ids().is_empty());
}

#[test]
fn record_page_stores_multiple_orgs_and_spaces_independently() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-record-orgs");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    manager
        .record_page(
            &PageLockRecord::new(
                "100",
                "Page 100",
                Some(1),
                "a.md",
                "https://org-a.atlassian.net",
                "AAA",
            ),
            BTreeMap::new(),
        )
        .expect("record org a");
    manager
        .record_page(
            &PageLockRecord::new(
                "200",
                "Page 200",
                Some(1),
                "b.md",
                "https://org-b.atlassian.net",
                "BBB",
            ),
            BTreeMap::new(),
        )
        .expect("record org b");

    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert!(
        saved["orgs"]["https://org-a.atlassian.net"]["spaces"]["AAA"]["pages"]["100"].is_object()
    );
    assert!(
        saved["orgs"]["https://org-b.atlassian.net"]["spaces"]["BBB"]["pages"]["200"].is_object()
    );
}

#[test]
fn should_export_matches_version_path_and_output_file_state() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-should-export");
    workspace.write("space/Page A.md", "content");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "123".to_string(),
        PageEntry::new("Page A", 5, "space/Page A.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    assert!(!manager.should_export(&page("123", 5, "space/Page A.md")));
    assert!(manager.should_export(&page("999", 1, "space/New.md")));
    assert!(manager.should_export(&page("123", 6, "space/Page A.md")));
    assert!(manager.should_export(&page("123", 5, "new/Page A.md")));
}

#[test]
fn should_export_when_manager_disabled_or_output_file_missing_or_version_absent() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-should-export-missing");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "123".to_string(),
        PageEntry::new("Page A", 5, "space/Page A.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    assert!(LockfileManager::disabled().should_export(&page("123", 5, "space/Page A.md")));
    assert!(manager.should_export(&page("123", 5, "space/Page A.md")));
    assert!(manager.should_export(&PageLockRecord::new(
        "123",
        "Page 123",
        None,
        "space/Page A.md",
        TEST_BASE_URL,
        TEST_SPACE_KEY,
    )));
}

#[test]
fn should_export_uses_org_and_space_scope_for_same_page_id() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-should-export-scope");
    workspace.write("org-a/Page.md", "content");
    let mut lock = ConfluenceLock {
        orgs: BTreeMap::from([(
            "https://org-a.atlassian.net".to_string(),
            OrgEntry {
                spaces: BTreeMap::from([(
                    "AAA".to_string(),
                    SpaceEntry {
                        pages: BTreeMap::from([(
                            "123".to_string(),
                            PageEntry::new("Page", 1, "org-a/Page.md"),
                        )]),
                    },
                )]),
            },
        )]),
        ..ConfluenceLock::new()
    };
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    assert!(manager.should_export(&PageLockRecord::new(
        "123",
        "Page",
        Some(1),
        "org-a/Page.md",
        "https://org-b.atlassian.net",
        "BBB",
    )));
}

#[test]
fn mark_seen_accumulates_and_unseen_ids_excludes_seen_pages() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-mark-seen");
    let mut lock = lock_with_pages(BTreeMap::from([
        ("100".to_string(), PageEntry::new("A", 1, "a.md")),
        ("200".to_string(), PageEntry::new("B", 1, "b.md")),
    ]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    manager.mark_seen(["100"]);
    manager.mark_seen(["300"]);

    assert_eq!(
        manager.seen_page_ids(),
        BTreeSet::from(["100".to_string(), "300".to_string()])
    );
    assert_eq!(manager.unseen_ids(), BTreeSet::from(["200".to_string()]));
}

#[test]
fn unseen_pages_preserves_org_and_space_scope_for_duplicate_page_ids() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-unseen-scoped");
    let mut lock = ConfluenceLock {
        orgs: BTreeMap::from([
            (
                "https://org-a.atlassian.net".to_string(),
                OrgEntry {
                    spaces: BTreeMap::from([(
                        "AAA".to_string(),
                        SpaceEntry {
                            pages: BTreeMap::from([(
                                "123".to_string(),
                                PageEntry::new("A", 1, "org-a/Page.md"),
                            )]),
                        },
                    )]),
                },
            ),
            (
                "https://org-b.atlassian.net".to_string(),
                OrgEntry {
                    spaces: BTreeMap::from([(
                        "BBB".to_string(),
                        SpaceEntry {
                            pages: BTreeMap::from([(
                                "123".to_string(),
                                PageEntry::new("B", 1, "org-b/Page.md"),
                            )]),
                        },
                    )]),
                },
            ),
        ]),
        ..ConfluenceLock::new()
    };
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    manager.mark_seen_pages([PageLockKey::new(
        "https://org-a.atlassian.net",
        "AAA",
        "123",
    )]);

    assert_eq!(
        manager.unseen_pages(),
        BTreeSet::from([PageLockKey::new(
            "https://org-b.atlassian.net",
            "BBB",
            "123",
        )])
    );
}

#[test]
fn remove_pages_noops_when_disabled() {
    let mut manager = LockfileManager::disabled();

    manager
        .remove_pages(&deleted_pages(["100"]))
        .expect("disabled remove is no-op");
}

#[test]
fn remove_pages_deletes_files_and_removes_confirmed_deleted_entries() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-deleted");
    workspace.write("space/Removed.md", "content");
    workspace.write("space/Kept.md", "content");
    let mut lock = lock_with_pages(BTreeMap::from([
        (
            "100".to_string(),
            PageEntry::new("Removed", 1, "space/Removed.md"),
        ),
        (
            "200".to_string(),
            PageEntry::new("Kept", 1, "space/Kept.md"),
        ),
    ]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);
    manager.mark_seen(["200"]);

    manager
        .remove_pages(&deleted_pages(["100"]))
        .expect("remove deleted page");

    assert!(!workspace.path("space/Removed.md").exists());
    assert!(workspace.path("space/Kept.md").exists());
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    let pages = saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]
        .as_object()
        .expect("pages object");
    assert!(!pages.contains_key("100"));
    assert!(pages.contains_key("200"));
}

#[test]
fn remove_pages_preserves_files_and_lock_entries_when_save_fails() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-save-fails");
    workspace.write("space/Removed.md", "content");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Removed", 1, "space/Removed.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);
    fs::remove_file(workspace.path(LOCKFILE_NAME)).expect("remove lockfile");
    fs::create_dir(workspace.path(LOCKFILE_NAME)).expect("replace lockfile with directory");

    let error = manager
        .remove_pages(&deleted_pages(["100"]))
        .expect_err("remove should fail while saving deleted ids");

    assert!(error.to_string().contains("write lockfile"), "{error:#}");
    assert!(workspace.path("space/Removed.md").exists());
    assert!(
        manager
            .lock()
            .and_then(|lock| lock.get_page("100"))
            .is_some()
    );
}

#[test]
fn remove_pages_preserves_lock_entry_when_file_deletion_cannot_be_staged() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-stage-fails");
    fs::create_dir_all(workspace.path("space/Removed.md"))
        .expect("create directory at export path");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Removed", 1, "space/Removed.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    let error = manager
        .remove_pages(&deleted_pages(["100"]))
        .expect_err("directory export path should not be removed");

    assert_eq!(
        error
            .downcast_ref::<std::io::Error>()
            .map(std::io::Error::kind),
        Some(std::io::ErrorKind::IsADirectory)
    );
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert!(saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"].is_object());
}

#[test]
fn remove_pages_deletes_old_file_for_moved_page() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-moved");
    workspace.write("old/Page.md", "old content");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Page", 1, "old/Page.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save old lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);
    manager
        .record_page(&page("100", 2, "new/Page.md"), BTreeMap::new())
        .expect("record moved page");

    manager
        .remove_pages(&BTreeSet::new())
        .expect("remove moved old file");

    assert!(!workspace.path("old/Page.md").exists());
}

#[test]
fn remove_pages_restores_moved_lock_entry_when_old_file_deletion_cannot_be_staged() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-moved-stage-fails");
    fs::create_dir_all(workspace.path("old/Page.md")).expect("create directory at old export path");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Page", 1, "old/Page.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save old lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);
    manager
        .record_page(&page("100", 2, "new/Page.md"), BTreeMap::new())
        .expect("record moved page");

    let error = manager
        .remove_pages(&BTreeSet::new())
        .expect_err("directory old export path should not be removed");

    assert_eq!(
        error
            .downcast_ref::<std::io::Error>()
            .map(std::io::Error::kind),
        Some(std::io::ErrorKind::IsADirectory)
    );
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert_eq!(
        saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"]["export_path"],
        "old/Page.md"
    );
    assert_eq!(
        manager
            .lock()
            .and_then(|lock| lock.get_page("100"))
            .map(|entry| entry.export_path.as_str()),
        Some("old/Page.md")
    );

    fs::remove_dir_all(workspace.path("old/Page.md")).expect("remove blocking directory");
    workspace.write("old/Page.md", "old content");
    manager
        .record_page(&page("100", 2, "new/Page.md"), BTreeMap::new())
        .expect("record moved page again");
    manager
        .remove_pages(&BTreeSet::new())
        .expect("retry moved cleanup");

    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert_eq!(
        saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"]["export_path"],
        "new/Page.md"
    );
    assert!(!workspace.path("old/Page.md").exists());
}

#[test]
fn remove_pages_keeps_unseen_pages_when_api_reports_no_deletions() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-safe");
    workspace.write("space/Safe.md", "content");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Safe", 1, "space/Safe.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    manager
        .remove_pages(&BTreeSet::new())
        .expect("safe cleanup");

    assert!(workspace.path("space/Safe.md").exists());
    assert!(
        manager
            .lock()
            .and_then(|lock| lock.get_page("100"))
            .is_some()
    );
}

#[test]
fn remove_pages_tolerates_already_missing_deleted_file() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-missing");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Gone", 1, "space/Gone.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    manager
        .remove_pages(&deleted_pages(["100"]))
        .expect("missing file is tolerated");
}

#[test]
fn remove_pages_only_removes_the_scoped_page_id() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-scoped");
    workspace.write("org-a/Page.md", "a");
    workspace.write("org-b/Page.md", "b");
    let mut lock = ConfluenceLock {
        orgs: BTreeMap::from([
            (
                "https://org-a.atlassian.net".to_string(),
                OrgEntry {
                    spaces: BTreeMap::from([(
                        "AAA".to_string(),
                        SpaceEntry {
                            pages: BTreeMap::from([(
                                "123".to_string(),
                                PageEntry::new("A", 1, "org-a/Page.md"),
                            )]),
                        },
                    )]),
                },
            ),
            (
                "https://org-b.atlassian.net".to_string(),
                OrgEntry {
                    spaces: BTreeMap::from([(
                        "BBB".to_string(),
                        SpaceEntry {
                            pages: BTreeMap::from([(
                                "123".to_string(),
                                PageEntry::new("B", 1, "org-b/Page.md"),
                            )]),
                        },
                    )]),
                },
            ),
        ]),
        ..ConfluenceLock::new()
    };
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    manager
        .remove_pages(&BTreeSet::from([PageLockKey::new(
            "https://org-a.atlassian.net",
            "AAA",
            "123",
        )]))
        .expect("remove scoped page");

    assert!(!workspace.path("org-a/Page.md").exists());
    assert!(workspace.path("org-b/Page.md").exists());
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert!(
        saved["orgs"]["https://org-a.atlassian.net"]["spaces"]["AAA"]["pages"]
            .as_object()
            .expect("org a pages")
            .is_empty()
    );
    assert!(
        saved["orgs"]["https://org-b.atlassian.net"]["spaces"]["BBB"]["pages"]["123"].is_object()
    );
}

#[test]
fn remove_pages_does_not_delete_paths_outside_output_root() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-path-safety");
    let outside = workspace.path("../outside.md");
    fs::write(&outside, "outside").expect("write outside file");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Unsafe", 1, "../outside.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    let error = manager
        .remove_pages(&deleted_pages(["100"]))
        .expect_err("unsafe parent traversal path should fail");

    assert!(
        error.to_string().contains("unsafe export path"),
        "{error:#}"
    );
    assert!(outside.exists());
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert!(saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"].is_object());
    let _ = fs::remove_file(outside);
}

#[test]
fn remove_pages_does_not_delete_absolute_paths() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-absolute-path");
    let outside = workspace.path("../absolute-outside.md");
    fs::write(&outside, "outside").expect("write outside file");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Unsafe", 1, outside.to_string_lossy()),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    let error = manager
        .remove_pages(&deleted_pages(["100"]))
        .expect_err("unsafe absolute path should fail");

    assert!(
        error.to_string().contains("unsafe export path"),
        "{error:#}"
    );
    assert!(outside.exists());
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert!(saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"].is_object());
    let _ = fs::remove_file(outside);
}

#[cfg(unix)]
#[test]
fn remove_pages_does_not_delete_through_symlinked_parent() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-remove-symlink-parent");
    let outside_dir = workspace.path("../outside-symlink-parent");
    let outside = outside_dir.join("victim.md");
    fs::create_dir_all(&outside_dir).expect("create outside directory");
    fs::write(&outside, "outside").expect("write outside file");
    std::os::unix::fs::symlink(&outside_dir, workspace.path("space"))
        .expect("create symlinked export directory");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Unsafe", 1, "space/victim.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    let error = manager
        .remove_pages(&deleted_pages(["100"]))
        .expect_err("symlinked parent should be rejected");

    assert!(
        error.to_string().contains("export path crosses a symlink"),
        "{error:#}"
    );
    assert!(outside.exists());
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert!(saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"].is_object());
    let _ = fs::remove_file(workspace.path("space"));
    let _ = fs::remove_dir_all(outside_dir);
}

#[cfg(unix)]
#[test]
fn moved_page_cleanup_does_not_delete_through_symlinked_parent() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-moved-symlink-parent");
    let outside_dir = workspace.path("../outside-moved-symlink-parent");
    let outside = outside_dir.join("old.md");
    fs::create_dir_all(&outside_dir).expect("create outside directory");
    fs::write(&outside, "outside").expect("write outside file");
    std::os::unix::fs::symlink(&outside_dir, workspace.path("old"))
        .expect("create symlinked old directory");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Page", 1, "old/old.md"),
    )]));
    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save old lock");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);
    manager
        .record_page(&page("100", 2, "new/Page.md"), BTreeMap::new())
        .expect("record moved page");

    let error = manager
        .remove_pages(&BTreeSet::new())
        .expect_err("symlinked moved parent should be rejected");

    assert!(
        error.to_string().contains("export path crosses a symlink"),
        "{error:#}"
    );
    assert!(outside.exists());
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert_eq!(
        saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"]["export_path"],
        "old/old.md"
    );
    let _ = fs::remove_file(workspace.path("old"));
    let _ = fs::remove_dir_all(outside_dir);
}

#[test]
fn fetch_deleted_page_ids_handles_empty_input_deleted_ids_errors_and_batches() {
    let empty: Vec<PageLockKey> = Vec::new();
    assert!(fetch_deleted_page_ids(&empty, 250, |_, _| Ok::<_, ()>(BTreeSet::new())).is_empty());

    let pages = ["100", "200", "300"].map(|id| PageLockKey::new(TEST_BASE_URL, TEST_SPACE_KEY, id));
    let deleted = fetch_deleted_page_ids(&pages, 250, |base_url, batch| {
        assert_eq!(base_url, TEST_BASE_URL);
        assert_eq!(
            batch,
            ["100".to_string(), "200".to_string(), "300".to_string()]
        );
        Ok::<_, ()>(BTreeSet::from(["100".to_string(), "300".to_string()]))
    });
    assert_eq!(
        deleted,
        BTreeSet::from([PageLockKey::new(TEST_BASE_URL, TEST_SPACE_KEY, "200")])
    );

    let kept_on_error =
        fetch_deleted_page_ids(&pages, 250, |_, _| -> Result<BTreeSet<String>, &str> {
            Err("network error")
        });
    assert!(kept_on_error.is_empty());

    let pages = (0..300)
        .map(|id| PageLockKey::new(TEST_BASE_URL, TEST_SPACE_KEY, id.to_string()))
        .collect::<Vec<_>>();
    let mut requests = Vec::new();
    let deleted = fetch_deleted_page_ids(&pages, 250, |base_url, batch| {
        requests.push((base_url.to_string(), batch.len()));
        Ok::<_, ()>(BTreeSet::new())
    });
    assert_eq!(
        requests,
        vec![
            (TEST_BASE_URL.to_string(), 250),
            (TEST_BASE_URL.to_string(), 50)
        ]
    );
    assert_eq!(deleted.len(), 300);
}

#[test]
fn fetch_deleted_page_ids_groups_requests_by_base_url_and_returns_scoped_keys() {
    let pages = [
        PageLockKey::new("https://org-a.atlassian.net", "AAA", "123"),
        PageLockKey::new("https://org-b.atlassian.net", "BBB", "123"),
    ];
    let mut requested_base_urls = Vec::new();

    let deleted = fetch_deleted_page_ids(&pages, 10, |base_url, batch| {
        requested_base_urls.push(base_url.to_string());
        assert_eq!(batch, ["123".to_string()]);
        if base_url == "https://org-a.atlassian.net" {
            Ok::<_, ()>(BTreeSet::from(["123".to_string()]))
        } else {
            Ok::<_, ()>(BTreeSet::new())
        }
    });

    assert_eq!(
        requested_base_urls,
        vec![
            "https://org-a.atlassian.net".to_string(),
            "https://org-b.atlassian.net".to_string()
        ]
    );
    assert_eq!(
        deleted,
        BTreeSet::from([PageLockKey::new(
            "https://org-b.atlassian.net",
            "BBB",
            "123"
        )])
    );
}

#[test]
fn save_writes_complete_json_and_removes_tmp_files() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-save-atomic");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("Page A", 1, "space/Page A.md"),
    )]));

    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");

    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert_eq!(
        saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"]["version"],
        1
    );
    assert!(tmp_files(&workspace.path("")).is_empty());
}

#[test]
fn save_with_delete_ids_removes_entries() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-save-delete");
    let mut lock = lock_with_pages(BTreeMap::from([
        ("100".to_string(), PageEntry::new("A", 1, "a.md")),
        ("200".to_string(), PageEntry::new("B", 1, "b.md")),
    ]));

    lock.save(&workspace.path(LOCKFILE_NAME), &deleted_pages(["100"]))
        .expect("save with delete ids");

    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    let pages = saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]
        .as_object()
        .expect("pages object");
    assert!(!pages.contains_key("100"));
    assert!(pages.contains_key("200"));
}

#[test]
fn save_with_delete_ids_only_removes_scoped_entry() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-save-delete-scoped");
    let mut lock = ConfluenceLock {
        orgs: BTreeMap::from([
            (
                "https://org-a.atlassian.net".to_string(),
                OrgEntry {
                    spaces: BTreeMap::from([(
                        "AAA".to_string(),
                        SpaceEntry {
                            pages: BTreeMap::from([(
                                "123".to_string(),
                                PageEntry::new("A", 1, "a.md"),
                            )]),
                        },
                    )]),
                },
            ),
            (
                "https://org-b.atlassian.net".to_string(),
                OrgEntry {
                    spaces: BTreeMap::from([(
                        "BBB".to_string(),
                        SpaceEntry {
                            pages: BTreeMap::from([(
                                "123".to_string(),
                                PageEntry::new("B", 1, "b.md"),
                            )]),
                        },
                    )]),
                },
            ),
        ]),
        ..ConfluenceLock::new()
    };

    lock.save(
        &workspace.path(LOCKFILE_NAME),
        &BTreeSet::from([PageLockKey::new(
            "https://org-a.atlassian.net",
            "AAA",
            "123",
        )]),
    )
    .expect("save scoped delete");

    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert!(
        saved["orgs"]["https://org-a.atlassian.net"]["spaces"]["AAA"]["pages"]
            .as_object()
            .expect("org a pages")
            .is_empty()
    );
    assert!(
        saved["orgs"]["https://org-b.atlassian.net"]["spaces"]["BBB"]["pages"]["123"].is_object()
    );
}

#[test]
fn save_sorts_page_space_and_org_keys_and_preserves_field_order() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-save-sorted");
    let mut lock = ConfluenceLock {
        orgs: BTreeMap::from([
            (
                "https://z-org.atlassian.net".to_string(),
                OrgEntry {
                    spaces: BTreeMap::from([
                        (
                            "ZZZ".to_string(),
                            SpaceEntry {
                                pages: BTreeMap::from([
                                    ("999".to_string(), PageEntry::new("C", 1, "c.md")),
                                    ("123".to_string(), PageEntry::new("A", 2, "a.md")),
                                    ("456".to_string(), PageEntry::new("B", 1, "b.md")),
                                ]),
                            },
                        ),
                        ("AAA".to_string(), SpaceEntry::default()),
                    ]),
                },
            ),
            (
                "https://a-org.atlassian.net".to_string(),
                OrgEntry::default(),
            ),
        ]),
        ..ConfluenceLock::new()
    };

    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save sorted lock");

    let content = workspace.read(LOCKFILE_NAME);
    assert!(content.find("\"lockfile_version\"") < content.find("\"last_export\""));
    assert!(content.find("\"last_export\"") < content.find("\"orgs\""));
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert_eq!(
        object_keys(&saved["orgs"]),
        vec![
            "https://a-org.atlassian.net".to_string(),
            "https://z-org.atlassian.net".to_string(),
        ]
    );
    assert_eq!(
        object_keys(&saved["orgs"]["https://z-org.atlassian.net"]["spaces"]),
        vec!["AAA".to_string(), "ZZZ".to_string()]
    );
    assert_eq!(
        object_keys(&saved["orgs"]["https://z-org.atlassian.net"]["spaces"]["ZZZ"]["pages"]),
        vec!["123".to_string(), "456".to_string(), "999".to_string()]
    );
}

#[test]
fn save_cleans_up_tmp_on_error() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-save-error");
    fs::create_dir(workspace.path(LOCKFILE_NAME)).expect("create destination directory");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::new("A", 1, "a.md"),
    )]));

    let error = lock
        .save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect_err("saving over a directory should fail");

    assert!(error.to_string().contains("write lockfile"), "{error:#}");
    assert!(tmp_files(&workspace.path("")).is_empty());
    assert!(workspace.path(LOCKFILE_NAME).is_dir());
}

#[test]
fn page_entry_stores_attachments_and_defaults_to_empty() {
    let entry = PageEntry::with_attachments(
        "Page",
        1,
        "a.md",
        BTreeMap::from([(
            "att1".to_string(),
            AttachmentEntry::new(3, "space/attachments/uuid-a.png"),
        )]),
    );

    assert_eq!(entry.attachments["att1"].version, 3);
    assert_eq!(
        entry.attachments["att1"].path,
        "space/attachments/uuid-a.png"
    );
    assert!(entry.companion_artifacts.is_empty());
    assert!(PageEntry::new("Page", 1, "a.md").attachments.is_empty());
    assert!(
        PageEntry::new("Page", 1, "a.md")
            .companion_artifacts
            .is_empty()
    );
}

#[test]
fn attachment_entry_records_known_unknown_and_identity_metadata() {
    let known = AttachmentEntry::current(Some(3), "space/attachments/file.png", "", "file.png");
    assert_eq!(known.version_known, Some(true));
    assert_eq!(known.version, 3);
    assert_eq!(known.file_id.as_deref(), Some(""));
    assert_eq!(known.title.as_deref(), Some("file.png"));

    let unknown =
        AttachmentEntry::current(None, "space/attachments/file.png", "file-guid", "file.png");
    assert_eq!(unknown.version_known, Some(false));
    assert_eq!(unknown.version, 0);
    assert_eq!(unknown.file_id.as_deref(), Some("file-guid"));
}

#[test]
fn lockfile_roundtrips_attachments_and_loads_missing_attachments_as_empty() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-attachments-roundtrip");
    let mut lock = lock_with_pages(BTreeMap::from([(
        "100".to_string(),
        PageEntry::with_outputs(
            "Page A",
            1,
            "a.md",
            BTreeMap::from([(
                "att1".to_string(),
                AttachmentEntry::current(
                    Some(2),
                    "space/attachments/file.png",
                    "file-guid",
                    "file.png",
                ),
            )]),
            BTreeMap::from([(
                "comments".to_string(),
                CompanionArtifactEntry::new("comments:inline", "space/Page.comments.md", "abc123"),
            )]),
        ),
    )]));

    lock.save(&workspace.path(LOCKFILE_NAME), &BTreeSet::new())
        .expect("save lock");

    let loaded = ConfluenceLock::load(&workspace.path(LOCKFILE_NAME));
    assert_eq!(
        loaded.get_page("100").expect("page").attachments["att1"].path,
        "space/attachments/file.png"
    );
    assert_eq!(
        loaded.get_page("100").expect("page").attachments["att1"]
            .file_id
            .as_deref(),
        Some("file-guid")
    );
    assert_eq!(
        loaded.get_page("100").expect("page").companion_artifacts["comments"].fingerprint,
        "abc123"
    );

    workspace.write(
        "old-lock.json",
        r#"{"lockfile_version":2,"last_export":"2025-01-01T00:00:00+00:00","orgs":{"https://test.atlassian.net":{"spaces":{"TEST":{"pages":{"100":{"title":"Page A","version":3,"export_path":"a.md","attachments":{"att1":{"version":2,"path":"space/attachments/file.png"}}}}}}}}}"#,
    );
    let loaded = ConfluenceLock::load(&workspace.path("old-lock.json"));
    let legacy_page = loaded.get_page("100").expect("legacy page");
    assert_eq!(legacy_page.attachments["att1"].version, 2);
    assert_eq!(legacy_page.attachments["att1"].version_known, None);
    assert_eq!(legacy_page.attachments["att1"].file_id, None);
    assert!(legacy_page.companion_artifacts.is_empty());

    workspace.write(
        "old-lock-without-attachments.json",
        r#"{"lockfile_version":2,"last_export":"2025-01-01T00:00:00+00:00","orgs":{"https://test.atlassian.net":{"spaces":{"TEST":{"pages":{"100":{"title":"Page A","version":3,"export_path":"a.md"}}}}}}}"#,
    );
    let loaded = ConfluenceLock::load(&workspace.path("old-lock-without-attachments.json"));
    assert!(
        loaded
            .get_page("100")
            .expect("page without attachments")
            .attachments
            .is_empty()
    );
    assert!(
        loaded
            .get_page("100")
            .expect("page without companion artifacts")
            .companion_artifacts
            .is_empty()
    );

    workspace.write(
        "partial-companion-metadata.json",
        r#"{"lockfile_version":2,"last_export":"2025-01-01T00:00:00+00:00","orgs":{"https://test.atlassian.net":{"spaces":{"TEST":{"pages":{"100":{"title":"Page A","version":3,"export_path":"a.md","attachments":{"att1":{"version":2,"path":"space/attachments/file.png"}},"companion_artifacts":{"comments":{"path":"space/Page.comments.md"}}}}}}}}}"#,
    );
    let loaded = ConfluenceLock::load(&workspace.path("partial-companion-metadata.json"));
    let page = loaded
        .get_page("100")
        .expect("page survives partial companion metadata");
    assert_eq!(page.attachments["att1"].path, "space/attachments/file.png");
    assert_eq!(
        page.companion_artifacts["comments"].path,
        "space/Page.comments.md"
    );
    assert_eq!(page.companion_artifacts["comments"].kind, "");
    assert_eq!(page.companion_artifacts["comments"].fingerprint, "");
}

#[test]
fn record_page_stores_attachment_entries_and_getter_returns_entries_or_empty() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-attachments-record");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    manager
        .record_page_with_artifacts(
            &page("100", 1, "a.md"),
            BTreeMap::from([(
                "att42".to_string(),
                AttachmentEntry::current(Some(5), "space/attachments/abc.png", "abc", "abc.png"),
            )]),
            BTreeMap::from([(
                "comments".to_string(),
                CompanionArtifactEntry::new(
                    "comments:all",
                    "space/Page.comments.md",
                    "fingerprint",
                ),
            )]),
        )
        .expect("record page with attachment and artifact");

    let entries = manager.get_page_attachment_entries("100");
    assert_eq!(entries["att42"].version, 5);
    assert_eq!(entries["att42"].file_id.as_deref(), Some("abc"));
    assert_eq!(
        read_json(&workspace.path(LOCKFILE_NAME))["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]
            ["pages"]["100"]["attachments"]["att42"]["path"],
        "space/attachments/abc.png"
    );
    assert_eq!(
        read_json(&workspace.path(LOCKFILE_NAME))["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]
            ["pages"]["100"]["companion_artifacts"]["comments"]["kind"],
        "comments:all"
    );
    assert!(manager.get_page_attachment_entries("999").is_empty());
    assert!(
        LockfileManager::disabled()
            .get_page_attachment_entries("100")
            .is_empty()
    );
}

#[test]
fn scoped_attachment_lookup_disambiguates_duplicate_page_ids() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-attachments-scoped");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);

    manager
        .record_page(
            &PageLockRecord::new(
                "100",
                "Org A",
                Some(1),
                "a.md",
                "https://org-a.atlassian.net",
                "AAA",
            ),
            BTreeMap::from([(
                "att-a".to_string(),
                AttachmentEntry::new(1, "attachments/a.png"),
            )]),
        )
        .expect("record org a");
    manager
        .record_page(
            &PageLockRecord::new(
                "100",
                "Org B",
                Some(1),
                "b.md",
                "https://org-b.atlassian.net",
                "BBB",
            ),
            BTreeMap::from([(
                "att-b".to_string(),
                AttachmentEntry::new(2, "attachments/b.png"),
            )]),
        )
        .expect("record org b");

    let entries = manager.get_page_attachment_entries_for(&PageLockKey::new(
        "https://org-b.atlassian.net",
        "BBB",
        "100",
    ));

    assert!(!entries.contains_key("att-a"));
    assert_eq!(entries["att-b"].path, "attachments/b.png");
}

#[test]
fn legacy_record_and_stage_page_preserve_existing_companion_artifacts() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-preserve-artifacts");
    let mut manager = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);
    let seed_page = page("100", 1, "space/Page.md");
    let artifacts = BTreeMap::from([(
        "comments".to_string(),
        CompanionArtifactEntry::new("comments:all", "space/Page.comments.md", "fingerprint"),
    )]);
    manager
        .record_page_with_artifacts(&seed_page, BTreeMap::new(), artifacts.clone())
        .expect("seed companion artifact");

    manager
        .record_page(
            &page("100", 2, "space/Page.md"),
            BTreeMap::from([(
                "att".to_string(),
                AttachmentEntry::new(1, "space/attachments/file.png"),
            )]),
        )
        .expect("legacy record page");
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert_eq!(
        saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"]["companion_artifacts"]
            ["comments"]["fingerprint"],
        "fingerprint"
    );

    let mut staged = LockfileManager::init(workspace.path(""), LOCKFILE_NAME);
    staged.stage_page(&page("100", 3, "space/Page.md"), BTreeMap::new());
    staged.save().expect("save staged page");
    let saved = read_json(&workspace.path(LOCKFILE_NAME));
    assert_eq!(
        saved["orgs"][TEST_BASE_URL]["spaces"][TEST_SPACE_KEY]["pages"]["100"]["companion_artifacts"]
            ["comments"]["fingerprint"],
        "fingerprint"
    );
}

#[test]
fn safe_output_helpers_validate_paths_and_local_file_existence() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-safe-output-helpers");
    workspace.write("space/file.md", "content");

    assert_eq!(
        resolve_safe_output_path(&workspace.path(""), "space/./file.md").expect("safe path"),
        workspace.path("space/file.md")
    );
    assert_eq!(
        resolve_safe_output_path(&workspace.path(""), r"space\file.md")
            .expect("legacy windows separator path"),
        workspace.path("space/file.md")
    );
    assert!(output_file_exists(&workspace.path(""), "space/file.md").expect("file exists"));
    assert!(!output_file_exists(&workspace.path(""), "space/missing.md").expect("missing file"));
    fs::create_dir_all(workspace.path("space/directory.md")).expect("create directory output");
    assert!(
        !output_file_exists(&workspace.path(""), "space/directory.md")
            .expect("directory is not an exported file")
    );

    let error = resolve_safe_output_path(&workspace.path(""), "../outside.md")
        .expect_err("parent traversal should be rejected");
    assert!(
        error.to_string().contains("unsafe export path"),
        "{error:#}"
    );
    let error = output_file_exists(&workspace.path(""), workspace.path("../outside.md"))
        .expect_err("absolute path should be rejected");
    assert!(
        error.to_string().contains("unsafe export path"),
        "{error:#}"
    );
}

#[cfg(unix)]
#[test]
fn safe_output_helpers_reject_symlinked_export_parents() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-safe-output-symlink");
    let outside_dir = workspace.path("../outside-safe-output-symlink");
    fs::create_dir_all(&outside_dir).expect("create outside directory");
    fs::write(outside_dir.join("file.md"), "outside").expect("write outside file");
    std::os::unix::fs::symlink(&outside_dir, workspace.path("space"))
        .expect("create symlinked export directory");

    let error = resolve_safe_output_path(&workspace.path(""), "space/file.md")
        .expect_err("symlinked parent should be rejected");
    assert!(
        error.to_string().contains("export path crosses a symlink"),
        "{error:#}"
    );
    let error = output_file_exists(&workspace.path(""), "space/file.md")
        .expect_err("symlinked parent existence should be rejected");
    assert!(
        error.to_string().contains("export path crosses a symlink"),
        "{error:#}"
    );

    let _ = fs::remove_file(workspace.path("space"));
    let _ = fs::remove_dir_all(outside_dir);
}

#[test]
fn stale_output_cleanup_removes_only_safe_files_and_preserves_unsafe_paths() {
    let workspace = crate::filesystem::TempWorkspace::new("lockfile-stale-output-cleanup");
    workspace.write("space/old.md", "old");
    let outside = workspace.path("../stale-output-outside.md");
    fs::write(&outside, "outside").expect("write outside file");

    assert!(
        !remove_stale_output_file(&workspace.path(""), "space/missing.md")
            .expect("missing stale output is already clean")
    );
    assert!(
        remove_stale_output_file(&workspace.path(""), "space/old.md").expect("remove stale output")
    );
    assert!(!workspace.path("space/old.md").exists());

    let error = remove_stale_output_file(&workspace.path(""), "../stale-output-outside.md")
        .expect_err("unsafe stale path should fail");
    assert!(
        error.to_string().contains("unsafe export path"),
        "{error:#}"
    );
    assert!(outside.exists());
    let _ = fs::remove_file(outside);
}

fn lock_with_pages(pages: BTreeMap<String, PageEntry>) -> ConfluenceLock {
    ConfluenceLock {
        orgs: BTreeMap::from([(
            TEST_BASE_URL.to_string(),
            OrgEntry {
                spaces: BTreeMap::from([(TEST_SPACE_KEY.to_string(), SpaceEntry { pages })]),
            },
        )]),
        ..ConfluenceLock::new()
    }
}

fn page(id: &str, version: u64, export_path: &str) -> PageLockRecord {
    PageLockRecord::new(
        id,
        format!("Page {id}"),
        Some(version),
        export_path,
        TEST_BASE_URL,
        TEST_SPACE_KEY,
    )
}

fn deleted_pages(ids: impl IntoIterator<Item = &'static str>) -> BTreeSet<PageLockKey> {
    ids.into_iter()
        .map(|id| PageLockKey::new(TEST_BASE_URL, TEST_SPACE_KEY, id))
        .collect()
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read json")).expect("parse json")
}

fn object_keys(value: &Value) -> Vec<String> {
    value
        .as_object()
        .expect("object")
        .keys()
        .map(ToString::to_string)
        .collect()
}

fn tmp_files(path: &PathBuf) -> Vec<PathBuf> {
    fs::read_dir(path)
        .expect("read workspace")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "tmp"))
        .collect()
}
