//! Basic loop/scheduler for the Rust engine (experimental).
//! Starts with interval polling + inotify wake support similar to Python.

use crate::action::Action;
use crate::cli::Cli;
use crate::execute::execute;
use crate::filter::Filter;
use crate::plan::{PlanConfig, plan_cycle};
use crate::scan::{scan_local, scan_remote};
use crate::state_update::{RefreshOptions, refresh_state};
use anyhow::Result;
use proton_core::{conf, delete_approval, health::Health, state};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::health::state_dir;

fn approval_matches(
    approval: &delete_approval::DeleteApproval,
    result: &crate::plan::PlanResult,
    local_root: &str,
    remote_root: &str,
) -> bool {
    !approval.local_root.is_empty()
        && !approval.remote_root.is_empty()
        && approval.local_root == local_root
        && approval.remote_root == remote_root
        && !result.deletes_wipe_guard
        && result.deletes_held > 0
        && approval.local == result.deletes_held_local as u64
        && approval.cloud == result.deletes_held_cloud as u64
        && result.deletes_held_local_digest.as_deref().unwrap_or("") == approval.local_digest
        && result.deletes_held_cloud_digest.as_deref().unwrap_or("") == approval.cloud_digest
}

/// Health status for a failed cycle. A transport failure must never be shown
/// as an expired session: signing in again cannot fix Wi-Fi or a proxy.
fn failure_status(message: &str) -> &'static str {
    if proton_core::health::is_network_error(message) {
        "error"
    } else if proton_core::health::is_login_error(message) {
        "needs_login"
    } else {
        "error"
    }
}

/// Files this cycle actually transferred to the cloud.
///
/// The planner emits `Up` for local-only directories too, but `execute` skips
/// those: the CLI creates a file's parent folders during the upload. Counting
/// every `Up` made an internal leftover directory look like one uploaded file
/// every cycle, which the GUI announced as "1 file(s) uploaded" on each poll.
fn uploaded_files(actions: &[Action], failed: &BTreeSet<String>) -> u64 {
    actions
        .iter()
        .filter(|a| matches!(a, Action::Up { node, .. } if node.is_file()))
        .filter(|a| !failed.contains(a.rel()))
        .count() as u64
}

fn cfg_values() -> std::collections::BTreeMap<String, String> {
    let home = dirs::home_dir().unwrap_or_else(|| std::path::Path::new("/").to_path_buf());
    let config_dir = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
    conf::read(&config_dir.join("proton-sync.conf"))
}

pub fn run_loop() -> Result<()> {
    let _lock = acquire_process_lock()?;
    let values = cfg_values();
    let home = dirs::home_dir().unwrap_or_else(|| std::path::Path::new("/").to_path_buf());
    let local_root = values
        .get("PROTON_SYNC_LOCAL")
        .cloned()
        .unwrap_or_else(|| home.join("ProtonDrive").to_string_lossy().into_owned());
    let remote_root = values
        .get("PROTON_SYNC_REMOTE")
        .cloned()
        .unwrap_or_else(|| "/my-files".to_string());
    let subfolders = values
        .get("PROTON_SYNC_SUBFOLDERS")
        .cloned()
        .unwrap_or_default();
    let exclude = values
        .get("PROTON_SYNC_EXCLUDE")
        .cloned()
        .unwrap_or_default();
    let propagate_deletes = values
        .get("PROTON_SYNC_DELETES")
        .map(|v| v != "0")
        .unwrap_or(true);
    let interval: u64 = values
        .get("PROTON_SYNC_INTERVAL")
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);

    let cli = Cli::new()?;
    let filter = Filter::new(&subfolders, &exclude);
    let wake = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let wake_event = Arc::new(std::sync::Condvar::new());
    let wake_mutex = Arc::new(Mutex::new(()));

    // inotify
    #[cfg(target_os = "linux")]
    {
        let inotify = values
            .get("PROTON_SYNC_INOTIFY")
            .map(|v| v != "0")
            .unwrap_or(true);
        if inotify {
            let root = local_root.clone();
            let w = wake.clone();
            let we = wake_event.clone();
            let wm = wake_mutex.clone();
            std::thread::spawn(move || {
                let _ = inotify_watch(&root, w, we, wm);
            });
        }
    }

    // Photos folder: a file dropped there must reach the cloud on this cycle,
    // so watch it exactly like the sync root.
    if crate::photos::enabled(&values)
        && let Some(dir) = crate::photos::local_dir(&values)
        && dir.is_dir()
    {
        let path = dir.to_string_lossy().into_owned();
        let w = wake.clone();
        let we = wake_event.clone();
        let wm = wake_mutex.clone();
        std::thread::spawn(move || {
            let _ = inotify_watch(&path, w, we, wm);
        });
    }

    // Wake requests: `wake` (Home/Tray "Sync now") and `audit-request`
    // ("Run full check now", which also has to skip the cached-tree fast
    // path). Both are empty files written by the GUI; the engine must be the
    // one to delete them, or a request left behind would fire again on the
    // next restart.
    let wake_file = state_dir().join("wake");
    let audit_file = state_dir().join("audit-request");
    let full = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let full_flag = full.clone();
    let w2 = wake.clone();
    let we2 = wake_event.clone();
    let wm2 = wake_mutex.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let mut woke = take_request(&wake_file);
            if take_request(&audit_file) {
                full_flag.store(true, std::sync::atomic::Ordering::Relaxed);
                woke = true;
            }
            if woke {
                w2.store(true, std::sync::atomic::Ordering::Relaxed);
                let _guard = wm2.lock().unwrap();
                we2.notify_all();
            }
        }
    });

    // Read-only account quota for Home; the CLI has no quota command, so
    // this uses the same CLI session the event stream already reads.
    crate::quota::start();

    // Primary: Proton's real event stream with the CLI's own keyring
    // session. If that is unavailable, fall back to the 3 s fingerprint
    // watcher; the interval remains the final fallback.
    let mut event_watch = crate::events::start(
        cli.clone(),
        remote_root.clone(),
        wake.clone(),
        wake_event.clone(),
        wake_mutex.clone(),
    );
    let mut fingerprint_started = false;

    let boot = Instant::now();
    let mut retry_at: Option<Instant> = None;
    let mut last_cycle = Instant::now();
    let mut first = true;
    loop {
        // the first cycle runs at once; later ones wait for the interval, a
        // wake, or a short auth retry after a boot-time keyring failure
        if !first {
            let deadline = retry_at
                .or_else(|| (interval > 0).then(|| last_cycle + Duration::from_secs(interval)));
            wait_for_cycle(&wake, &wake_event, &wake_mutex, deadline);
        }
        first = false;
        let scopes = match &event_watch {
            Some(watch) => watch.take(&wake),
            None => {
                wake.store(false, std::sync::atomic::Ordering::Relaxed);
                Default::default()
            }
        };
        let push_ctx = event_watch
            .as_ref()
            .map(|watch| crate::events::PushContext {
                pending: &scopes,
                volume: &watch.volume,
                root_uid: &watch.root_uid,
            });
        let cycle_start = Instant::now();
        // A "Run full check now" request also disables the cached fast path
        // for exactly this cycle.
        let force_full = full.swap(false, std::sync::atomic::Ordering::Relaxed);
        // The Photos page's button asks for a photo pass, optionally forcing
        // one specific repair past its backoff.
        let photo_request = take_photo_request(&state_dir().join("photos-request"));
        if let Some(force) = &photo_request {
            run_photos(&cli, &values, force);
        }
        let result = run_once_cycle(
            &cli,
            &local_root,
            &remote_root,
            &filter,
            propagate_deletes,
            push_ctx.as_ref(),
            force_full,
        );
        let mut retrying = false;
        let mut retry_secs = 10u64;
        let mut file_login_grace = false;
        match result {
            Ok(()) => {
                retry_at = None;
                // The keyring is often locked for a few seconds at boot. Once
                // a cycle succeeds, start the event stream (or the slower
                // fingerprint fallback) instead of doing that at startup.
                if event_watch.is_none() {
                    event_watch = crate::events::start(
                        cli.clone(),
                        remote_root.clone(),
                        wake.clone(),
                        wake_event.clone(),
                        wake_mutex.clone(),
                    );
                }
                if event_watch.is_none() && !fingerprint_started {
                    crate::push::start(
                        cli.clone(),
                        remote_root.clone(),
                        wake.clone(),
                        wake_event.clone(),
                        wake_mutex.clone(),
                    );
                    fingerprint_started = true;
                }
            }
            Err(err) => {
                let message = format!("{err:#}");
                let network = proton_core::health::is_network_error(&message);
                let status = failure_status(&message);
                let login = status == "needs_login";
                // At boot the keyring can still be locked and the network may
                // not be up yet. Retry quietly for a short grace period
                // instead of flashing "session expired".
                let transient = login || network;
                let in_grace = transient && boot.elapsed() < Duration::from_secs(60);
                file_login_grace = in_grace;
                if !in_grace {
                    crate::health::write_health(&Health {
                        status: status.to_string(),
                        error: Some(message),
                        cycle_seconds: Some(cycle_start.elapsed().as_secs_f64()),
                        ..Default::default()
                    });
                }
                if login {
                    retry_at = Some(Instant::now() + Duration::from_secs(10));
                    retrying = true;
                } else if network {
                    // Wake-from-sleep often beats the Wi-Fi/VPN. Retry soon
                    // and let a successful cycle clear the error by itself.
                    retry_at = Some(Instant::now() + Duration::from_secs(30));
                    retry_secs = 30;
                    retrying = true;
                } else {
                    retry_at = None;
                }
            }
        }
        // Photo sync is independent of the file cycle's success: it runs even
        // when the file pass errored. A manual request already ran above.
        if photo_request.is_none() && !file_login_grace {
            run_photos(&cli, &values, &[]);
        }
        if retrying {
            crate::health::write_schedule_retry(interval, retry_secs);
        } else {
            crate::health::write_schedule(interval);
        }
        last_cycle = Instant::now();
    }
}

/// State and snapshot history belong to one (local root, remote root) pair.
/// Changing either root with the old history intact makes every path look
/// deleted on the other side; archive the history first and start clean.
fn ensure_sync_roots_at(dir: &std::path::Path, local_root: &str, remote_root: &str) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("sync-roots");
    let want = format!("{local_root}\n{remote_root}\n");
    match std::fs::read_to_string(&path) {
        Ok(old) if old == want => Ok(()),
        Ok(_) => {
            if let Err(e) = proton_core::state_snapshot::create(dir, "root-change") {
                eprintln!("WARN could not snapshot state before the root change: {e}");
            }
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            for name in [
                "state.json",
                "remote-snapshot.json",
                "deletes-approval.json",
                "photos-state.json",
                "photos-sync.json",
                "timeline.json",
            ] {
                let src = dir.join(name);
                if src.is_file() {
                    let _ = std::fs::rename(&src, dir.join(format!("{name}.old-{stamp}")));
                }
            }
            std::fs::write(&path, want)?;
            eprintln!("sync roots changed; archived the previous state history");
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::write(&path, want)?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

pub fn run_once_cycle(
    cli: &Cli,
    local_root: &str,
    remote_root: &str,
    filter: &Filter,
    propagate_deletes: bool,
    push: Option<&crate::events::PushContext<'_>>,
    force_full: bool,
) -> Result<()> {
    let t0 = SystemTime::now();
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    crate::health::write_health(&Health {
        status: "syncing".to_string(),
        started: Some(
            chrono::DateTime::<chrono::Utc>::from_timestamp(started, 0)
                .unwrap_or_default()
                .to_rfc3339(),
        ),
        ..Default::default()
    });

    ensure_sync_roots_at(&state_dir(), local_root, remote_root)?;
    let mut local = scan_local(Path::new(local_root), filter)?;
    let state_path = state_dir().join("state.json");
    // Fail closed: a corrupt history would make every path look new and
    // disable the wipe/mass-delete guards. Stop before scanning or deleting.
    let st = state::read_checked(&state_path)
        .map_err(|e| anyhow::anyhow!("reading {}: {e}", state_path.display()))?
        .unwrap_or_default();

    // Nothing on disk and no state: a first sync. Read the cloud tree and
    // download it in one overlapped pass instead of walking it, planning,
    // then only then moving bytes.
    let first = st.is_empty() && local.is_empty();
    let mut failed: BTreeSet<String> = BTreeSet::new();
    let mut downloaded: BTreeSet<String> = BTreeSet::new();
    let mut downloaded_fp: BTreeMap<String, (i64, u64)> = BTreeMap::new();
    let mut snapshot_dirty = false;
    let remote = if first {
        let out = crate::firstsync::download_all(cli, remote_root, Path::new(local_root), filter)?;
        failed.extend(out.failed);
        downloaded.extend(out.downloaded);
        downloaded_fp.extend(out.downloaded_fp);
        // the tree on disk changed: plan against what actually landed
        local = scan_local(Path::new(local_root), filter)?;
        crate::scan::RemoteScan {
            tree: out.tree,
            full: true,
        }
    } else if force_full {
        // "Run full check now": neither the event scopes nor the cached tree
        // may answer this cycle - list every folder.
        scan_remote(cli, remote_root, filter, true)?
    } else if let Some(push) = push {
        match scoped_remote(cli, local_root, remote_root, filter, push) {
            Ok(Some(scan)) => {
                snapshot_dirty = true;
                scan
            }
            Ok(None) => scan_remote(cli, remote_root, filter, false)?,
            Err(err) => {
                eprintln!("push: scoped refresh failed: {err:#}; full walk");
                scan_remote(cli, remote_root, filter, false)?
            }
        }
    } else {
        scan_remote(cli, remote_root, filter, false)?
    };
    // Publish the fresh walk immediately, before any transfers, so the GUI's
    // folder tree goes instant as soon as the scan finishes. A reused cached
    // walk keeps its own timestamp/skip bookkeeping; only full walks rewrite.
    if remote.full {
        publish_snapshot(cli, remote_root, filter, &remote.tree);
    }
    let remote = remote.tree;
    // A fast-path edit already advanced state.json; reload it so the planner
    // sees both sides matching instead of planning the same update again.
    let st = state::read_checked(&state_path)
        .map_err(|e| anyhow::anyhow!("reading {}: {e}", state_path.display()))?
        .unwrap_or_default();

    let approval = delete_approval::take(
        &state_dir().join("deletes-approval.json"),
        delete_approval::now_secs(),
    );
    let mut config = PlanConfig {
        propagate_deletes,
        wipe_min: 5,
        approved_mass_delete: false,
    };
    let mut result = plan_cycle(&remote, &local, &st, &config);
    let mut approved_mass_delete = false;
    if let Some(approval) = approval
        && approval_matches(&approval, &result, local_root, remote_root)
    {
        approved_mass_delete = true;
        config.approved_mass_delete = true;
        result = plan_cycle(&remote, &local, &st, &config);
    }
    if approved_mass_delete
        && !result.actions.is_empty()
        && let Err(e) = proton_core::state_snapshot::create(&state_dir(), "mass-delete")
    {
        eprintln!("WARN could not snapshot state before the approved mass delete: {e}");
    }

    if !result.actions.is_empty() {
        let (f, d, dfp) = execute(
            &result.actions,
            &remote,
            &local,
            remote_root,
            Path::new(local_root),
            filter,
        )?;
        failed.extend(f);
        downloaded.extend(d);
        downloaded_fp.extend(dfp);
    }

    let local2 = if result.actions.is_empty() && !first {
        local.clone()
    } else {
        scan_local(Path::new(local_root), filter)?
    };
    // Re-list only the folders this cycle changed (uploads, trashes, moves)
    // instead of re-walking the whole cloud after every upload. This is the
    // Python 3.13.2 scoped post-upload refresh.
    let mut remote2 = remote.clone();
    let mut parents: BTreeSet<String> = BTreeSet::new();
    for action in &result.actions {
        let mut sides: Vec<&str> = Vec::new();
        match action {
            Action::Dl { .. } | Action::TrashLocal { .. } | Action::MvLocal { .. } => continue,
            Action::MvRemote { old, new } => {
                sides.push(old);
                sides.push(new);
            }
            Action::Up { rel, .. }
            | Action::TrashRemote { rel, .. }
            | Action::Conflict { rel, .. } => sides.push(rel),
        }
        for side in sides {
            let mut parent = side.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
            while !parent.is_empty() && !remote.contains_key(parent) {
                parent = parent.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
            }
            parents.insert(parent.to_string());
        }
    }
    if !parents.is_empty() {
        let scoped = crate::cli::with_cli_lock(|| -> Result<()> {
            for parent in &parents {
                crate::scan::apply_scope(cli, remote_root, filter, &mut remote2, parent)?;
            }
            Ok(())
        });
        if let Err(err) = scoped {
            eprintln!("post-cycle refresh failed: {err:#}; full walk");
            let out = scan_remote(cli, remote_root, filter, false)?;
            if out.full {
                publish_snapshot(cli, remote_root, filter, &out.tree);
            }
            remote2 = out.tree;
        } else {
            snapshot_dirty = true;
        }
    }

    let acted: BTreeSet<String> = result.actions.iter().map(|a| a.rel().to_string()).collect();
    let options = RefreshOptions {
        propagate_deletes,
        failed: &failed,
        acted: &acted,
        planned_local: Some(&local),
        downloaded: Some(&downloaded),
        downloaded_fp: Some(&downloaded_fp),
        preserve: Some(&BTreeSet::new()),
    };
    let saved = refresh_state(&remote2, &local2, &st, &options);
    if let Err(e) = state::write(&state_path, &saved) {
        eprintln!("state: write failed: {e}");
    }

    // Fingerprint/cache write is deliberately after planning and transfers:
    // it must never delay the file the user is waiting for.
    if snapshot_dirty {
        publish_snapshot(cli, remote_root, filter, &remote2);
    }

    let secs = t0.elapsed().unwrap_or_default().as_secs_f64();
    if result.conflicts_held > 0 {
        eprintln!(
            "HOLD   {} conflict(s) not copied this cycle; fix the cause and re-check",
            result.conflicts_held
        );
        for rel in &result.conflicts_held_sample {
            eprintln!("HOLD   conflict {rel}");
        }
    }
    let status = if result.deletes_wipe_guard || result.deletes_held > 0 {
        "deletes_held"
    } else if !failed.is_empty() {
        // Partial transfer failures are not "up to date". The GUI maps this
        // to the error orb instead of telling the user everything synced.
        "error"
    } else if result.conflicts_held > 0 {
        "conflicts_held"
    } else {
        "ok"
    };
    crate::health::write_health(&Health {
        status: status.to_string(),
        cycle_seconds: Some(secs),
        actions: result.actions.len() as u64,
        uploaded: uploaded_files(&result.actions, &failed),
        downloaded: downloaded.len() as u64,
        failed: failed.len() as u64,
        conflicts: result
            .actions
            .iter()
            .filter(|a| a.kind() == "conflict")
            .count() as u64,
        conflicts_held: result.conflicts_held as u64,
        conflicts_held_sample: result.conflicts_held_sample.clone(),
        holds: result.holds as u64,
        deletes_held: result.deletes_held as u64,
        deletes_held_local: result.deletes_held_local as u64,
        deletes_held_cloud: result.deletes_held_cloud as u64,
        deletes_held_local_digest: result.deletes_held_local_digest.clone(),
        deletes_held_cloud_digest: result.deletes_held_cloud_digest.clone(),
        deletes_held_sample: result.deletes_held_sample.clone(),
        deletes_wipe_guard: result.deletes_wipe_guard,
        remote_entries: Some(remote2.len() as u64),
        local_entries: Some(local2.len() as u64),
        state_records: Some(saved.len() as u64),
        ..Default::default()
    });
    Ok(())
}

/// Publish a complete remote walk for the GUI's instant folder tree and first
/// paint. Only an unfiltered walk is written: a selective-sync snapshot would
/// omit folders the user can still browse in the cloud, and the GUI treats the
/// snapshot as the whole folder list.
/// Refresh only the folders named by the event stream, reusing the rest of
/// the cached snapshot. Returns None when the snapshot cannot be trusted;
/// the caller then falls back to the normal fingerprint/full walk.
fn scoped_remote(
    cli: &Cli,
    local_root: &str,
    remote_root: &str,
    filter: &Filter,
    push: &crate::events::PushContext<'_>,
) -> Result<Option<crate::scan::RemoteScan>> {
    let path = state_dir().join("remote-snapshot.json");
    let Some(snapshot) = proton_core::snapshot::read(&path) else {
        return Ok(None);
    };
    if snapshot.sig != filter.signature(remote_root) || snapshot.tree.is_empty() {
        return Ok(None);
    }
    let mut tree = snapshot.view();
    let (groups, unknown) =
        crate::events::resolve_event_scopes(push.pending, &tree, push.volume, push.root_uid);
    if unknown > 0 || groups.is_empty() {
        return Ok(None);
    }
    // The old FastEdit path wrote the downloaded file and state directly,
    // without the planner's conflict checks or a post-download fingerprint.
    // Use the normal scoped listing + planner for every event instead; it is
    // slower by one listing but cannot stamp an edit as synced.
    let _ = local_root;
    crate::cli::with_cli_lock(|| -> Result<()> {
        for (rel, _events) in &groups {
            crate::scan::apply_scope(cli, remote_root, filter, &mut tree, rel)?;
        }
        Ok(())
    })?;
    Ok(Some(crate::scan::RemoteScan { tree, full: false }))
}

fn publish_snapshot(
    cli: &Cli,
    remote_root: &str,
    filter: &Filter,
    tree: &proton_core::snapshot::RemoteTree,
) {
    if !filter.is_unfiltered() {
        return;
    }
    let fp = cli
        .run_json(&["fs", "size", remote_root], true)
        .ok()
        .map(|v| {
            vec![
                v.get("size").and_then(|s| s.as_i64()).unwrap_or(-1),
                v.get("numberOfDescendants")
                    .and_then(|n| n.as_i64())
                    .unwrap_or(-1),
            ]
        })
        .unwrap_or_default();
    let snapshot = proton_core::snapshot::Snapshot {
        sig: filter.signature(remote_root),
        fp,
        ts: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0),
        skips: 0,
        tree: tree.clone(),
    };
    let _ = proton_core::snapshot::write(&state_dir().join("remote-snapshot.json"), &snapshot);
}

#[cfg(target_os = "linux")]
fn inotify_watch(
    root: &str,
    wake: Arc<std::sync::atomic::AtomicBool>,
    wake_event: Arc<std::sync::Condvar>,
    wake_mutex: Arc<Mutex<()>>,
) -> Result<()> {
    use anyhow::bail;
    use std::collections::HashMap;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    // Watching only the root missed every change in a subfolder, so a file
    // added in e.g. "personal/" waited for the next interval or Sync now.
    fn add_watch(fd: i32, path: &Path, dirs: &mut HashMap<i32, PathBuf>) {
        let Ok(path_c) = CString::new(path.as_os_str().as_bytes()) else {
            return;
        };
        let mask = libc::IN_MODIFY
            | libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_MOVED_FROM
            | libc::IN_MOVED_TO
            | libc::IN_CLOSE_WRITE;
        let wd = unsafe { libc::inotify_add_watch(fd, path_c.as_ptr(), mask) };
        if wd >= 0 {
            dirs.insert(wd, path.to_path_buf());
        }
    }

    fn add_tree(fd: i32, path: &Path, dirs: &mut HashMap<i32, PathBuf>) {
        add_watch(fd, path, dirs);
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if crate::filter::Filter::skip_name(&name.to_string_lossy()) {
                continue;
            }
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                add_tree(fd, &entry.path(), dirs);
            }
        }
    }

    let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
    if fd < 0 {
        bail!("inotify_init1 failed");
    }
    let mut dirs: HashMap<i32, PathBuf> = HashMap::new();
    // The sync folder may not exist yet on a fresh install. Create it here
    // (the first sync would anyway) so the watch is not silently lost until
    // the service restarts.
    let _ = std::fs::create_dir_all(root);
    add_tree(fd, Path::new(root), &mut dirs);

    let mut buf = vec![0u8; 8192];
    let event_size = std::mem::size_of::<libc::inotify_event>();
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if n <= 0 {
            break;
        }
        let mut offset = 0usize;
        // Files are written in pieces: waking on IN_CREATE/IN_MODIFY starts a
        // cycle mid-copy and uploads a partial file. Only settled changes
        // (close-write, move, delete, new folder) start a cycle.
        let mut settled = false;
        while offset + event_size <= n as usize {
            let event = unsafe { &*(buf.as_ptr().add(offset) as *const libc::inotify_event) };
            // A new folder gets its own watch so later changes inside it
            // are seen too. The event name is relative to the watched dir.
            if event.mask & (libc::IN_CREATE | libc::IN_MOVED_TO) != 0 && event.len > 0 {
                let raw = unsafe {
                    std::slice::from_raw_parts(
                        buf.as_ptr().add(offset + event_size),
                        event.len as usize,
                    )
                };
                if let Ok(name) = std::ffi::CStr::from_bytes_until_nul(raw)
                    && let Some(dir) = dirs.get(&event.wd)
                {
                    let name = name.to_string_lossy();
                    if !crate::filter::Filter::skip_name(&name) {
                        let path = dir.join(name.as_ref());
                        if path.is_dir() {
                            add_tree(fd, &path, &mut dirs);
                            settled = true;
                        }
                    }
                }
            }
            if event.mask
                & (libc::IN_CLOSE_WRITE | libc::IN_MOVED_FROM | libc::IN_MOVED_TO | libc::IN_DELETE)
                != 0
            {
                settled = true;
            }
            offset += event_size + event.len as usize;
        }
        if settled {
            wake.store(true, std::sync::atomic::Ordering::Relaxed);
            let _guard = wake_mutex.lock().unwrap();
            wake_event.notify_all();
        }
    }
    Ok(())
}

/// Block until a wake arrives or the interval deadline passes.
///
/// Checking the flag before waiting closes the race where a change lands
/// while a cycle is running: the condvar notification is lost, but the flag
/// is not, so the next cycle still starts immediately instead of sleeping
/// until the following interval.
fn wait_for_cycle(
    wake: &std::sync::atomic::AtomicBool,
    wake_event: &std::sync::Condvar,
    wake_mutex: &Mutex<()>,
    deadline: Option<Instant>,
) {
    let mut guard = wake_mutex.lock().unwrap();
    loop {
        if wake.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let wait = match deadline {
            Some(deadline) => {
                let now = Instant::now();
                if now >= deadline {
                    return;
                }
                deadline - now
            }
            None => Duration::from_secs(3600),
        };
        guard = wake_event.wait_timeout(guard, wait).unwrap().0;
    }
}

use fs2::FileExt;
fn acquire_process_lock() -> anyhow::Result<std::fs::File> {
    let sd = state_dir();
    std::fs::create_dir_all(&sd)?;
    let lock_path = sd.join("sync.lock");
    let fh = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)?;
    fh.try_lock_exclusive()
        .map_err(|_| anyhow::anyhow!("another proton-sync run is already active"))?;
    Ok(fh)
}

/// Read and remove the Photos page's request. Empty means "check photos now";
/// one uid means the user asked to retry that specific repair.
fn take_photo_request(path: &Path) -> Option<Vec<String>> {
    let text = fs::read_to_string(path).ok()?;
    let _ = fs::remove_file(path);
    Some(
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// One photo pass. A failure is logged and never stops the file cycle. The
/// health file says "syncing" for the duration so a direct Download in the GUI
/// cannot race the engine's own transfer.
fn run_photos(cli: &Cli, values: &std::collections::BTreeMap<String, String>, force: &[String]) {
    if !crate::photos::enabled(values) {
        return;
    }
    let Some(dir) = crate::photos::local_dir(values) else {
        return;
    };
    if !dir.is_dir() {
        return;
    }
    let before = proton_core::health::read(&crate::health::health_path());
    let mut during = before.clone();
    during.phase = Some("photos".to_string());
    crate::health::write_health(&during);
    if let Err(e) = crate::photos::sync(
        cli,
        &dir,
        &state_dir(),
        crate::photos::deletes_enabled(values),
        force,
    ) {
        eprintln!("photos: {e:#}");
    }
    crate::health::write_health(&before);
}

/// Take a GUI request file: `true` only when one was there and is now gone,
/// so a request wakes the engine exactly once. Public because the one-shot
/// engine commands consume a pending request too.
pub fn take_request(path: &Path) -> bool {
    path.exists() && fs::remove_file(path).is_ok()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn approval_must_match_the_reviewed_paths_and_never_a_wipe() {
        let result = crate::plan::PlanResult {
            actions: Vec::new(),
            holds: 0,
            wipe_guard: Vec::new(),
            deletes_held: 2,
            deletes_held_local: 2,
            deletes_held_cloud: 0,
            deletes_held_local_digest: Some("aa".into()),
            deletes_held_cloud_digest: None,
            deletes_held_sample: vec!["A".into()],
            deletes_wipe_guard: false,
            conflicts_held: 0,
            conflicts_held_sample: Vec::new(),
        };
        let approval = delete_approval::DeleteApproval {
            local: 2,
            cloud: 0,
            local_digest: "aa".into(),
            cloud_digest: String::new(),
            created_at: 1,
            local_root: "/home/u/ProtonDrive".into(),
            remote_root: "/my-files".into(),
        };
        assert!(approval_matches(
            &approval,
            &result,
            "/home/u/ProtonDrive",
            "/my-files"
        ));

        let mut wrong_paths = approval.clone();
        wrong_paths.local_digest = "bb".into();
        assert!(!approval_matches(
            &wrong_paths,
            &result,
            "/home/u/ProtonDrive",
            "/my-files"
        ));

        let mut wrong_root = approval.clone();
        wrong_root.local_root = "/tmp/other".into();
        assert!(!approval_matches(
            &wrong_root,
            &result,
            "/home/u/ProtonDrive",
            "/my-files"
        ));

        let mut wipe = result;
        wipe.deletes_wipe_guard = true;
        assert!(!approval_matches(
            &approval,
            &wipe,
            "/home/u/ProtonDrive",
            "/my-files"
        ));
    }

    fn wait_until(mut done: impl FnMut() -> bool, timeout: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        done()
    }

    /// Regression: a file dropped in a subfolder must wake the loop, not
    /// wait for the next interval or a manual "Sync now".
    #[test]
    fn subfolder_change_wakes_the_loop() {
        let root = std::env::temp_dir().join(format!(
            "pd-inotify-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let sub = root.join("personal");
        std::fs::create_dir_all(&sub).unwrap();

        let wake = Arc::new(AtomicBool::new(false));
        let event = Arc::new(std::sync::Condvar::new());
        let mutex = Arc::new(Mutex::new(()));
        {
            let root = root.to_string_lossy().into_owned();
            let (w, e, m) = (wake.clone(), event.clone(), mutex.clone());
            std::thread::spawn(move || {
                let _ = inotify_watch(&root, w, e, m);
            });
        }
        // Give inotify_add_watch a moment to register.
        std::thread::sleep(Duration::from_millis(150));
        std::fs::write(sub.join("new.txt"), b"x").unwrap();

        let woke = wait_until(|| wake.load(Ordering::Relaxed), Duration::from_secs(2));
        std::fs::remove_dir_all(&root).ok();
        assert!(woke, "subfolder change did not wake the engine");
    }

    /// A file copied in pieces must not start a cycle until the writer closes
    /// it, otherwise the CLI uploads a partial (or empty) snapshot.
    #[test]
    fn partial_writes_do_not_wake_until_close() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!(
            "pd-inotify-partial-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let wake = Arc::new(AtomicBool::new(false));
        let event = Arc::new(std::sync::Condvar::new());
        let mutex = Arc::new(Mutex::new(()));
        {
            let root = root.to_string_lossy().into_owned();
            let (w, e, m) = (wake.clone(), event.clone(), mutex.clone());
            std::thread::spawn(move || {
                let _ = inotify_watch(&root, w, e, m);
            });
        }
        std::thread::sleep(Duration::from_millis(150));

        let mut file = std::fs::File::create(root.join("copy.bin")).unwrap();
        file.write_all(b"first half").unwrap();
        file.flush().unwrap();
        std::thread::sleep(Duration::from_millis(400));
        let woke_early = wake.load(Ordering::Relaxed);
        drop(file);
        let woke_after_close = wait_until(|| wake.load(Ordering::Relaxed), Duration::from_secs(2));
        std::fs::remove_dir_all(&root).ok();
        assert!(!woke_early, "a partial write started a sync cycle");
        assert!(woke_after_close, "closing the file did not wake the engine");
    }

    /// Fresh installs have no sync folder yet; the watcher must create it
    /// instead of silently watching nothing until the service restarts.
    #[test]
    fn missing_root_is_created_and_watched() {
        let root = std::env::temp_dir().join(format!(
            "pd-inotify-missing-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let wake = Arc::new(AtomicBool::new(false));
        let event = Arc::new(std::sync::Condvar::new());
        let mutex = Arc::new(Mutex::new(()));
        {
            let root = root.to_string_lossy().into_owned();
            let (w, e, m) = (wake.clone(), event.clone(), mutex.clone());
            std::thread::spawn(move || {
                let _ = inotify_watch(&root, w, e, m);
            });
        }
        std::thread::sleep(Duration::from_millis(200));
        let created = root.is_dir();
        if created {
            std::fs::write(root.join("new.txt"), b"x").unwrap();
        }
        let woke = wait_until(|| wake.load(Ordering::Relaxed), Duration::from_secs(2));
        std::fs::remove_dir_all(&root).ok();
        assert!(created, "the watcher did not create the sync root");
        assert!(
            woke,
            "a file in the newly created root did not wake the engine"
        );
    }

    /// A change that lands while a cycle is running must not be lost: the
    /// flag is checked before sleeping, so the next cycle starts at once.
    #[test]
    fn wake_before_wait_is_not_lost() {
        let wake = AtomicBool::new(true);
        let event = std::sync::Condvar::new();
        let mutex = Mutex::new(());
        let started = Instant::now();
        wait_for_cycle(
            &wake,
            &event,
            &mutex,
            Some(Instant::now() + Duration::from_secs(5)),
        );
        assert!(started.elapsed() < Duration::from_millis(200));
    }

    /// With an interval set, a quiet wait still ends at the deadline rather
    /// than sleeping forever or until a wake.
    #[test]
    fn interval_deadline_ends_the_wait() {
        let wake = AtomicBool::new(false);
        let event = std::sync::Condvar::new();
        let mutex = Mutex::new(());
        let started = Instant::now();
        wait_for_cycle(
            &wake,
            &event,
            &mutex,
            Some(Instant::now() + Duration::from_millis(80)),
        );
        let elapsed = started.elapsed();
        assert!(
            elapsed >= Duration::from_millis(50) && elapsed < Duration::from_secs(2),
            "unexpected wait: {elapsed:?}"
        );
    }

    /// "Run full check now" is only a file drop, so the engine has to consume
    /// it - otherwise the request sits there forever and the button does
    /// nothing (3.16.90 and earlier).
    #[test]
    fn changing_sync_roots_archives_old_state() {
        let dir = std::env::temp_dir().join(format!(
            "pd-roots-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("state.json"), b"old-state").unwrap();
        std::fs::write(dir.join("remote-snapshot.json"), b"old-snap").unwrap();
        std::fs::write(dir.join("sync-roots"), b"/old\n/my-files\n").unwrap();
        ensure_sync_roots_at(&dir, "/new", "/my-files").unwrap();
        assert!(!dir.join("state.json").exists());
        assert!(!dir.join("remote-snapshot.json").exists());
        assert!(std::fs::read_dir(&dir).unwrap().flatten().any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("state.json.old-")
        }));
        assert_eq!(
            std::fs::read_to_string(dir.join("sync-roots")).unwrap(),
            "/new\n/my-files\n"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_gui_request_is_consumed_exactly_once() {
        let dir = std::env::temp_dir().join(format!("pd-engine-request-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("audit-request");
        let _ = std::fs::remove_file(&path);
        assert!(!take_request(&path), "a missing file is not a request");
        std::fs::write(&path, b"").unwrap();
        assert!(take_request(&path), "a written request wakes the engine");
        assert!(!path.exists(), "the engine removes what it consumed");
        assert!(!take_request(&path), "one request wakes once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn photo_request_carries_an_optional_repair_uid() {
        let dir = std::env::temp_dir().join(format!("pd-photo-request-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("photos-request");
        assert_eq!(take_photo_request(&path), None);
        std::fs::write(&path, b"").unwrap();
        assert_eq!(take_photo_request(&path), Some(Vec::new()));
        assert!(!path.exists());
        std::fs::write(&path, b"uid-1\n\n").unwrap();
        assert_eq!(take_photo_request(&path), Some(vec!["uid-1".to_string()]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod upload_count_tests {
    use super::uploaded_files;
    use crate::action::{Action, LocalEntry};
    use std::collections::BTreeSet;

    fn up_file(rel: &str) -> Action {
        Action::Up {
            rel: rel.into(),
            node: LocalEntry::File {
                mtime_ns: 1,
                size: 2,
            },
        }
    }

    #[test]
    fn a_local_only_directory_is_not_an_uploaded_file() {
        // The hourly "1 file(s) uploaded" bug: the planner emits Up for a
        // local-only directory, execute skips it, and the counter still said
        // one file had been sent.
        let actions = vec![
            Action::Up {
                rel: ".proton-debug-1".into(),
                node: LocalEntry::Dir,
            },
            up_file("report.pdf"),
        ];
        assert_eq!(uploaded_files(&actions, &BTreeSet::new()), 1);
    }

    #[test]
    fn a_failed_upload_is_not_counted() {
        let actions = vec![up_file("report.pdf"), up_file("notes.md")];
        let failed = BTreeSet::from(["report.pdf".to_string()]);
        assert_eq!(uploaded_files(&actions, &failed), 1);
    }

    #[test]
    fn a_directory_only_cycle_announces_nothing() {
        let actions = vec![Action::Up {
            rel: ".proton-debug-1".into(),
            node: LocalEntry::Dir,
        }];
        assert_eq!(uploaded_files(&actions, &BTreeSet::new()), 0);
    }
}

#[cfg(test)]
mod failure_tests {
    use super::failure_status;

    #[test]
    fn a_transport_failure_is_not_a_lost_session() {
        assert_eq!(failure_status("request timed out"), "error");
        assert_eq!(failure_status("HTTP 401 from proxy"), "error");
        assert_eq!(failure_status("connection refused"), "error");
        assert_eq!(failure_status("You need to login first"), "needs_login");
        assert_eq!(failure_status("HTTP 401 Unauthorized"), "needs_login");
        assert_eq!(failure_status("permission denied"), "error");
    }
}
