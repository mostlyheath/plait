# Changes, History, Files, and Worktrees

![The Changes view with four staged files and the diff of src/client.rs, ready to commit](../images/changes.png)

Git operations run on the machine that owns the checkout.

- On a remote machine, that machine's host executes every Git read and write (`git_read` / `git_write`) using its own Git configuration, hooks, and credentials (your Mac's SSH agent is not forwarded).
- On this Mac, refreshing Git status and opening an uncached file also go through this Mac's host, so a failure there can come from the host, not only the desktop ([Host-first Plait](../HOST-FIRST.md)).
- All Git reads are hardened (no optional locks, external diff, textconv, or filters); explicit writes run under the checkout lease and are refused while a thread is writing there.

- In a thread header, **Commit…** (drawn as an outline) opens **Changes → Uncommitted** and focuses the commit message.
  - It is not drawn while that panel is open, because the panel's own **Commit** button is there; it returns with the panel closed or on another tab.
  - Stage and commit from that panel.
- With a clean working tree, the header offers **Publish** for an unpublished branch, **Push** for outgoing commits, or **Pull** for a fast-forward update.
- Hover over a disabled action to read its blocker.
- An up-to-date branch has no header Git action.

- **Changes** (`Cmd-Shift-2`):
  - Stage or unstage files or individual `@@` hunks, **Stage all** (when something is unstaged) / **Unstage all** (when something is staged), or **Mark resolved** on merge conflicts.
  - **Discard…** / **Discard hunk…** (or **Delete…** for untracked files) asks for confirmation and saves the exact bytes in the repository's Git object store so **Undo** can restore them until your next Git action.
  - If the file changed after the discard, Undo leaves your newer edit alone and says so.
  - Press `Cmd-Shift-C` to open Changes and focus the commit message.
  - With changes staged and a one-line message entered, click **Commit**, or press Return or `Cmd-Shift-C` while the message field is focused.
  - Hooks and filters run as configured.
  - Use **Fetch**, **Push** (or **Publish** when no upstream exists), and fast-forward **Pull** (no merge, rebase, amend, or force push).
  - Click the branch name (`Cmd-Shift-B`) to switch or create local branches.
  - Click or Shift-click diff line numbers and choose **Ask about this** to append a quoted line reference to your draft.
  - Joined to the top of the message box, a toggleable **Changed files** strip (closed at first, expanding up to six rows before scrolling) tracks uncommitted files edited by the thread's file tools and opens them in Changes.
  - Markdown paths open the checkout file in Files.
- **History** (`Cmd-Y`): Lists commits on the current branch, newest first, 100 at a time, with message and first-parent patch. The branch is named in the header, or under the message box in a narrow window; where neither names it, such as a panel that fills a narrow window, History names it itself.
- **Files** (`Cmd-P`): Read-only syntax-highlighted viewer rooted strictly inside the checkout (no symlinks; files over 8 MiB, binary, or non-UTF-8 are described instead).
  - The header shows the file's name and folder and an **Editor** button; hover over the name for its line count and size.
  - **Find** (`Cmd-F`, up to 1,000 matches), **Open File…** (`Cmd-P`), and **Show in Finder** (File menu or `Cmd-K`) are on their keys and in the menus and palette, not in the header.
  - Files reloads changed files on focus, status refresh, or tab return.
  - Markdown files (`.md` and `.markdown`) open in **Rendered**.
    - Choose **Source** to read the highlighted file. The viewer remembers the choice for each file.
    - **Metadata** expands frontmatter, **Outline** jumps to headings, and **Find** searches the displayed document text.
    - Follow local links to open another checkout file or heading.
    - **Check Links**, in the File menu and the command palette (`Cmd-K`) while a rendered document is open, lists local files and headings that could not be found.
    - Remote images appear as links.
- **External handoffs** (this Mac only):
  - **Open in Editor** (`Cmd-Option-E`, or `Cmd-K`) opens the active file in Files or Changes at its current/picked line (Changes has no button for it).
  - **Show in Finder** (File menu or palette) reveals it.
  - **Open Terminal Here** (`Cmd-Option-T`) opens the checkout folder.
  - Configure them in **Settings → Editor** using macOS's default app/Terminal or a single-line custom command with `{file}`, `{line}`, and `{project}` placeholders.
  - Custom commands do not run through a shell (`$`, `~`, and globs stay literal), so pass full executable paths for binaries outside `/usr/bin` and `/bin`.

## Worktrees

![The Worktrees tab with four branches, thread states, storage sizes, and the selected checkout's removal details](../images/worktrees.png)

Open a project's **Worktrees** tab from its sidebar menu, **File → Worktrees**, the command palette, or the **⋯** menu of a thread that runs in a worktree.

- The graph draws the main checkout's branch as the trunk and each worktree as a lane (capped at 300 commits), showing thread state, uncommitted and unpushed counts, commits kept only there, and each lane's size (walks stop at 50,000 entries or 250 ms and show **over** when clipped).
- Hover over a lane's size to see source against build output, and over the word under the selected lane's name (**Removable**, or why not) to see its counts, its build output, and whether the build cache was warm or cold.
- **Refresh Git Status** (`Cmd-R`, or the palette) reads the worktrees again.

Host-owned worktrees are created on `plait/<uuid-prefix>` branches under `<main-repo>.worktrees/` from a captured `HEAD`.

- Nothing is removed automatically: select a lane and choose **Remove** to confirm (**Remove if pushed**, or **Keep local commits only** when only unpushed/unknown upstream state blocks removal).
- Active work, uncommitted changes, unapproved ignored files, and detached-HEAD commits block removal.
- Branches, thread history, and private caches remain.

**Build output seeding** (macOS only; Linux worktrees start cold):

- In **Project settings → Advanced → Build output**, approve reproducible ignored directories (for example `target` or `node_modules`) to clone copy-on-write from an idle main checkout seed into new worktrees.
- Approve only reproducible output you are willing to remove with a worktree (everything inside an approved directory is cloned and excluded from removal blocks).
- Choose **Skip** during creation to start cold.
