# Turn records, review, and undo

With a protocol 5+ host, the host snapshots your checkout before and after every run—across all harnesses and permission modes, including files written by commands—into a private Git store kept for 30 days. If the before-record fails, the run does not start.

A closing line says how the turn ended, and for a failed turn what went wrong.

- **Undo** is always drawn on the latest turn. On an earlier turn it appears when you point at the line or Tab to it, and it can be reached with Tab even when it is not drawn.
- Expand the file count and select a recorded filename or **Review** on a closing line to open that turn in **Changes**.
- Markdown filenames open the current checkout file. Choose **Review** for the recorded version. Its recorded diff remains available even if the file was later committed, edited, or deleted.
- **Latest** returns to the newest turn.
- Undo and Redo use the same safeguards as the closing line.

## Undo a run

Click **Undo** on a run's closing line or press `Cmd-Option-U` (**Thread → Undo Last Turn**) in the visible conversation. Without a confirmation dialog, the host restores file contents, executable bits, and symlinks from the before-record and switches the line to **Undone** with **Redo**. Steering messages share their run's undo; queued follow-ups get their own.

If any file changed after the run ended, Undo changes nothing and opens **Changed since this turn**, offering **Undo the rest** (restoring only unchanged paths) or **Cancel**.

- Undo does not restore Git history (`HEAD moved`), other file permissions, extended attributes, hard links, empty directories, or effects outside the checkout.
- Ignored directories, nested repositories, and submodules are not recorded.
- A record marked **After restart** may include edits made while the host was down.
