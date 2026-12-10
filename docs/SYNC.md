# Sync engine

`proton-engine` keeps two trees in agreement:

- the cloud folder under `PROTON_SYNC_REMOTE` (default `/my-files`);
- the local folder under `PROTON_SYNC_LOCAL` (default `~/ProtonDrive`).

Proton Photos has a separate two-way pass between `/photos` and
`~/ProtonPhotos`. It uses the same CLI boundary and its own `photos-state.json`
safety record; this document describes the file tree first.

## One cycle

`run_once_cycle` in `crates/engine/src/loop_.rs`:

1. Write `health.json` with `status: "syncing"`.
2. Create the state directory. If the local or remote root changed, snapshot
   the old state and rename `state.json`, `remote-snapshot.json`, approvals and
   photo state to `.old-<timestamp>`. A root change starts from scratch.
3. Scan the local tree. A symlink, special file, unreadable directory or
   name that cannot be represented **fails the scan**; it is never treated as
   a deletion.
4. Read `state.json` with the checked reader. A malformed state file stops the
   cycle: treating every path as new would disable the wipe and mass-delete
   guards.
5. If the state is empty and the local folder has no files, run the **first
   sync** (`firstsync.rs`): list the cloud folders and download files as each
   folder is discovered, instead of walking everything first.
6. Otherwise scan the remote tree:
   - event stream changed only some folders → re-list those folders and reuse
     the cached snapshot;
   - otherwise try the fast path: one `fs size` call, compare the cached
     snapshot's fingerprint, timestamp and skip budget;
   - full walk when the cache is stale, the fingerprint differs, the filter is
     active, or the user asked for "Run full check now".
7. Publish an unfiltered complete remote walk to `remote-snapshot.json` before
   transfers, so the GUI's folder tree is usable while files move.
8. Reload `state.json` (a fast-path edit may have advanced it), take a pending
   mass-delete approval, and call the pure planner.
9. If a reviewed mass delete is approved, snapshot state before executing.
10. Execute actions through the CLI: create folders, upload, download to a
    staged path and rename, move, trash local (to the app trash), trash remote,
    or keep both sides of a conflict.
11. Rescan the local tree if anything was acted on; re-list only the remote
    parent folders that changed.
12. Update `state.json` from the plan-time fingerprints and the fresh trees.
13. Publish the snapshot again if the remote tree changed.
14. Write the final `health.json`: `ok`, `error` (some transfers failed), or
    `deletes_held`.

## Planner order

The planner is pure: `(remote tree, local tree, state) -> actions`. It is
deliberately ordered; changing the order can turn a move into a delete and
re-upload.

1. **Moves first.** A vanished cloud UID that reappears at a new path is a
   local rename; a local file with the same `(size, mtime_ns)` that vanished
   and reappeared is a cloud move. Matching requires exactly one candidate.
   A whole folder that moved intact collapses into one folder move.
2. **Wipe guard.** If one side has no files while state remembers files on
   that side and the other side still has files, deletes are held. This guard
   cannot be approved.
3. **Paths, depth first**, then lexical order.

### Decision table

| Remote | Local | State | Action |
|---|---|---|---|
| file | missing | none | download |
| file | missing | known, cloud unchanged, deletes on | trash cloud (the local copy was deleted) |
| file | missing | known, cloud changed | download the newer cloud revision |
| file | missing | known, cloud unchanged, deletes off | hold |
| missing | file | none | upload |
| missing | file | known, local unchanged, deletes on | move local file to app trash |
| missing | file | known, local edited after cloud delete | upload the surviving edit |
| both | both | none | same size → hold; newer local mtime → upload; else download |
| both | both | known, local changed only | upload |
| both | both | known, remote changed only | download |
| both | both | known, both changed, different sizes | **conflict** |
| both | both | known, both changed, same size | hold (same bytes, different clocks) |
| Proton Doc/Sheet | any | any | hold (the CLI cannot download it) |

Folders present on both sides are left alone. A folder trashed on the cloud
trashes the local folder once; its children ride along and are skipped in the
same cycle.

### Conflict policy

Both sides changed and the sizes differ. The remote revision is downloaded to
a new name next to the canonical file:

```text
report (conflict 2026-12-10 02-15-00).pdf
```

The local file keeps its name and is uploaded as a new revision with
`-d merge`. Nothing is overwritten; the conflict copy is the user's recovery.

**Conflict storm cap.** At most 25 conflicts are copied in one cycle. The rest
are held, their state is left untouched, and `health.json` reports
`status: "conflicts_held"` with a count and a sample. This stops a mass edit,
a restore or a clock skew from doubling the library in one pass. Fix the cause,
then run **Run full check now**; held paths retry normally.

## Deletes

Deletes are the only destructive action, so they have three layers:

1. **Local trash.** A locally deleted file is moved to
   `<state>/trash/<relative path>` and recorded in `trash-manifest.json`.
   The Recovery page restores or permanently deletes entries. A symlink is
   refused.
2. **Remote trash.** A remote delete uses `proton-drive fs trash`; it is
   recoverable from Proton's trash, not gone.
3. **Hold and approval.** A batch is held when:
   - one side looks wiped (never approvable);
   - 25 or more files would be deleted on one side;
   - at least half of the known files would be deleted;
   - every known file in a folder would vanish at once (at least 5 known
     files).

   The GUI shows the held paths and a digest. Approving writes
   `deletes-approval.json` bound to the two roots, the exact path sets and a
   10-minute deadline. The engine consumes it once; a same-count but
   different-path batch fails closed. The wipe guard still wins.

The engine also snapshots `state.json` before an approved mass delete.

## Safety details

- Cloud names are validated component by component before any join.
  `..`, absolute names, separators, NUL and empty names are refused.
- Downloads go to a staging path first, verify the expected size, then rename.
  A truncated download never becomes the destination. A file edited after the
  plan is not overwritten.
- Remote moves use the CLI's real verbs: `fs move` to a parent, `fs rename` for
  a name change. A "new name" passed to `move` is rejected by the CLI.
- A local file whose fingerprint changed after the scan is not trashed or
  moved; the action fails and retries next cycle.
- Selective sync and exclude globs are applied on both sides. Names such as
  `.Trash-123`, lock files, `~$…`, `.#…` and `.DS_Store` never sync.
- Unreadable or undecryptable remote listings fail the walk instead of looking
  like deletions.

## Triggers and knobs

| Trigger | Knob | Default |
|---|---|---|
| Interval | `PROTON_SYNC_INTERVAL` | `300` s |
| Local inotify | `PROTON_SYNC_INOTIFY` | on |
| Proton event stream | automatic; falls back | on |
| `fs size` fingerprint | `PROTON_SYNC_PUSH`, `PROTON_SYNC_PUSH_INTERVAL` | on, 3 s |
| Cached remote walk | `PROTON_SYNC_FAST_REMOTE`, `…_MAX_AGE`, `…_MAX_SKIPS` | on, 6 h, 6 |
| Deletes | `PROTON_SYNC_DELETES` | on |
| Workers | `PROTON_SYNC_WORKERS` | adaptive to RAM |
| Transfers | `PROTON_SYNC_TRANSFERS` | 4 (max 10) |

The event stream is the fast path; the fingerprint and interval are fallbacks.
A failure in the event stream never stops the engine.

## Photos

`photos.rs` syncs images only (`jpg`, `jpeg`, `png`, `heic`, `heif`, `webp`,
`gif`, `tif`, `tiff`):

- files only on disk upload; photos only in the cloud download;
- deletions travel both ways **only for photos already recorded in
  `photos-state.json`**;
- at most 25 deletions per cycle;
- a name whose size differs on both sides keeps both copies;
- a 0-byte file left by an interrupted download is replaced from a verified
  copy;
- an unmounted folder guard prevents a missing mount from looking like a mass
  delete; a timeline that is short or unreadable sets a hold marker
  (`.proton-photos-hold`) instead of deleting.

The Photos page reads the CLI's photo timeline for thumbnails and metadata; the
engine owns the file transfer half.

## State files

See [ARCHITECTURE.md](ARCHITECTURE.md#files-and-directories) for the full list.
The important ones for sync are `state.json`, `remote-snapshot.json`,
`health.json`, `trash-manifest.json`, `deletes-approval.json` and
`photos-state.json`.

`state.json` records, per path, the last local `(mtime_ns, size)` and remote
`mtime`, plus remote UIDs for move matching. `state_update.rs` keeps a failed
or held path's old record so it retries; a completed download records the fresh
local file; a path with no history and no action gets no record.

## Failure behaviour

`health.json` differentiates:

- **`needs_login`** — keyring locked/empty, `401`, sign-in required;
- **`error`** — network, proxy, timeout, filesystem or a partial transfer;
- **`deletes_held`** — a deletion batch needs review;
- **`conflicts_held`** — more than 25 conflicts in one cycle; the rest wait;
- **`ok`** — the cycle completed.

The engine retries a boot-time keyring failure on a short timer, then resumes
the normal interval. It never reports a partial transfer as up to date. The
GUI's status orb, Activity list and Troubleshooting page read these fields; see
[TROUBLESHOOTING.md](TROUBLESHOOTING.md).
