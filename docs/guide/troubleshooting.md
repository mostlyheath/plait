# Recovery and troubleshooting

- **If the host restarts during a run:** Plait never loses what was already saved, and never repeats work behind your back.
  - **Kept:** every thread, its conversation up to the last saved event, its model and settings, your drafts and images, queued messages, and turn records for Undo. A record started before the restart is marked **After restart**, because edits made while the host was down can be in it.
  - **Stopped:** a run that was in progress, including one waiting for your approval, ends as **Interrupted**. Commands it started are stopped with it, unless a command deliberately detached itself. Plait does not run the model again or replay commands on its own; send a message to continue from the saved conversation.
  - **Held:** queued messages that had not started stay in the queue as **Held** until you choose **Resume**.
  - **When it happens:** updates wait until no thread is running or awaiting approval, so an update never interrupts a run. A restart mid-run happens only if the host crashes, the Mac restarts, or you stop the host yourself.
  - **Runs that keep going through a restart** are not part of v0.1.0. Detached Pi runners are built behind `PLAIT_DETACHED_RUNNERS=1` and off by default; they are unverified, cover Pi only, and can't use provider keys from your login shell. Their future is decided after v0.1.0 ([#201](https://github.com/mostlyheath/plait/issues/201)).
- **Workspace and draft recovery:** Under `~/Library/Application Support/Plait/`, Plait saves each machine’s unsent drafts, image references, and pending submission IDs in `session/desktop-machines/<machine-id>.json`.
  - These files are private, unencrypted JSON.
  - Each machine file can hold up to 8 MiB. If it grows too large to save, keep Plait open and shorten or send drafts.
  - Reopening restores saved tabs and drafts without sending anything.
  - **Retry safely** reuses the original request ID to prevent duplicate submissions.
  - To back up your workspace and drafts, copy the entire `session/` folder, including `desktop.json`, all files in `desktop-machines/`, and the draft images. If a session file is damaged, close duplicate Plait windows and keep a backup before attempting recovery.
- **Host will not connect:** Click **Reconnect** once. On this Mac, inspect the installed host and its last startup record without stopping running work:

```sh
build_id=$(/usr/bin/plutil -extract build_id raw -o - \
  "$HOME/Library/Application Support/Plait/Host/installed.json")
"$HOME/Library/Application Support/Plait/Host/releases/$build_id/bin/plait-host" status
/usr/bin/plutil -p "$HOME/.local/share/plait/startup.json"
```

Do not delete `~/.local/share/plait` to clear an error.

- **Stop unconfirmed:** If Plait cannot confirm that a stopped run's or Git command's processes exited (including after a host restart or a lingering Git hook/credential helper), the checkout header shows **Stop unconfirmed** and blocks new runs and Git writes there.
  1. Check for lingering processes using that folder.
  2. Click **Stop unconfirmed** and choose **Stop processes** (offered when Plait can verify the surviving Git process group) or **Confirm stopped** after verifying they have exited.
  3. Once cleanup is finished, send a message to continue the thread.
- **Isolated development instances:** Set absolute paths for `PLAIT_HOST_STORE`, `PLAIT_DESKTOP_STATE_DIR`, and `PLAIT_DESKTOP_PREFERENCES_FILE` together so test instances do not share state with your daily install.
