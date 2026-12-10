# Authentication and sessions

This app never handles a Proton password and never sees the session token.
Authentication belongs to Proton's official `proton-drive` CLI:

- `proton-drive auth login` runs Proton's browser/device flow;
- the CLI stores the session in the OS keyring (Secret Service / D-Bus);
- the CLI refreshes the token when it makes a call;
- `proton-drive auth logout` removes it.

The app's job is to open the sign-in, probe whether a session exists, and keep
the GUI and engine from refreshing the same keyring item at the same time.

## Sign-in flow

1. The GUI resolves the CLI (`PROTON_DRIVE_BIN`, the AppImage payload, a dev
   checkout, `~/.local/bin`, then `PATH`).
2. It finds a terminal: `$TERMINAL` first, then konsole, kitty, alacritty,
   xfce4-terminal, gnome-terminal, ptyxis, kgx, foot, wezterm, terminator,
   urxvt, st, xterm.
3. It runs this command in that terminal:

   ```sh
   flock -w 300 ~/.local/state/proton-sync/cli.lock \
     '<path-to-proton-drive>' auth login
   ```

   The lock is the same one every other CLI call uses. Without it, a sign-in
   that overlaps a sync cycle can clobber the session it is writing.
4. The user finishes the Proton sign-in (password, 2FA) in the terminal or
   browser. The CLI writes the session to the keyring.
5. The GUI probes the session with a read-only `fs info` / `fs list` and reads
   `ownedBy.email` for the account pill.

In the **Flatpak** sandbox there is no host terminal, so the GUI shows the
command instead:

```sh
flatpak run --command=proton-drive io.github.zhafribs.protondrivecli auth login
```

Finish it in a host terminal; the window notices when the session appears.

If no terminal can be found, the GUI shows `proton-drive auth login` to run by
hand.

## Why the lock exists

The official CLI rotates the refresh token on every refresh. Two CLI processes
that refresh at the same time can lose the session: the new token is never
persisted and the old one is dropped. Every later call returns
`401 You need to login first`, and sync stays stuck until the user signs in
again.

`cli.lock` serializes:

- every GUI CLI call (browsing, identity, upload/download, logout);
- the engine's scans and transfers;
- the sign-in terminal (`flock -w 300`).

The GUI waits up to 60 seconds for the engine to finish a scan; past that it
runs unprotected rather than showing an empty folder forever. The engine
probes the session **once** (`warm_session`, a single `fs info`) before it
starts parallel transfer workers, so no worker races the refresh. A dead
session fails before any batch starts.

## Read-only session use

The engine reads the same keyring session for two read-only calls:

- the Proton event stream (`events.rs`), to know which cloud folders changed;
- the account quota (`quota.rs`), because the CLI has no quota command.

Both keep the token in memory, never write it to a file, and never log headers
or tokens. If either call fails, the engine falls back to the fingerprint
watcher and the interval; it does not take sync down.

## Sign-out

An explicit sign-out:

1. takes the CLI lock and runs `proton-drive auth logout`;
2. only on success, removes `state.json`, `remote-snapshot.json`,
   `deletes-approval.json`, `sync-roots`, `quota.json`, `photos-state.json`,
   `photos-sync.json`, `timeline.json` and `last-email`;
3. returns to the welcome screen.

A failed logout keeps the files and shows the error. A **lost** or **expired**
session does not clear state: the user can sign in again and keep syncing.

## How session loss is classified

`health.json` is written by the engine and read by the GUI. The message is
classified (`crates/core/src/health.rs`):

- `needs_login` — "you need to login", "login first", `401`, keyring;
- `error` — timeout, connection reset/refused, DNS, TLS, proxy, offline;
- `ok` — the cycle completed.

A locked keyring looks like "not signed in" until it is unlocked. The GUI
re-probes identity after the engine reports a keyring issue and asks the
desktop to unlock it.

## Login regression runbook

Use this when sign-in succeeds but sync does not start, or the app flips back
to the welcome screen.

1. **Confirm the CLI works outside the app.** In a terminal:

   ```sh
   proton-drive fs info /my-files
   ```

   In the AppImage, use the bundled binary. A `401`/login message means the
   keyring item is missing or locked; a timeout/DNS/TLS message is a network
   problem, not a session problem.

2. **Check the keyring.** Unlock the login keyring (GNOME Keyring, KWallet or
   the desktop's Secret Service). The CLI's item is
   `ch.proton.drive/drive-sdk-cli/auth-session`.

3. **Check the engine and lock.**

   ```sh
   systemctl --user status proton-sync
   journalctl --user -u proton-sync -n 200 --no-pager
   ls -l ~/.local/state/proton-sync/cli.lock
   ```

   A held lock with no running CLI usually means a crashed process left the
   file; the lock is advisory and released when the holder exits. Restart the
   user service:

   ```sh
   systemctl --user restart proton-sync
   ```

4. **Check the app's report.** `--diagnose` prints the failure kind and the
   last engine lines without tokens:

   ```sh
   ./ProtonDrive-CLI-*-x86_64.AppImage --diagnose
   ```

5. **Re-sign in.** If the item is gone or belongs to another account, sign out
   in the app (or `proton-drive auth logout`), then sign in again. A wrong
   account is the usual cause of "my files are missing"; state is per account
   and is cleared on an explicit sign-out.

6. **Flatpak only.** Run the printed `flatpak run --command=proton-drive … auth
   login` command in a host terminal. The sandbox cannot open one.

Do not paste a session token, password, cookie or full keyring dump into an
issue. Redact paths and emails.

## Code map

| File | Role |
|---|---|
| `gui/src/cli.rs` | CLI resolution, login terminal/script, identity probe, logout |
| `gui/src/clilock.rs` | GUI side of the shared CLI lock (60 s wait) |
| `gui/src/ui/mod.rs` | sign-in/out UI, keyring re-probe, Flatpak command |
| `crates/engine/src/cli.rs` | engine CLI wrapper, lock, `warm_session`, timeouts |
| `crates/engine/src/events.rs` | read-only event stream session |
| `crates/engine/src/quota.rs` | read-only quota session |
| `crates/core/src/health.rs` | `needs_login` vs `error` classification |
| [`audit/THREAT-MODEL.md`](audit/THREAT-MODEL.md) | assets, trust boundaries, session threats |
