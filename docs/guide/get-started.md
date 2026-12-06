# Get started

This page takes you from the download to your first commit. You need an Apple Silicon Mac on macOS 15 or later, Git, and an account with a model provider. It is the short path; each step links to the page with the detail.

## Install and open Plait

1. Download the **DMG** from [GitHub Releases](https://github.com/mostlyheath/plait/releases) and open it.
2. Drag **Plait** into **Applications**.
3. Open Plait from **Applications**. If you open it straight from the DMG, it asks you to drag it to Applications first.
4. On this first launch Plait sets up its local host for you and shows a line while it works. Wait until that line goes away. If it shows an error, click **Retry**.

More about [installing and updating](install.md) and [what first launch does](first-launch.md).

<!-- TODO: screenshot of the first window after install -->

## Sign in to a provider

1. Press `Cmd-comma` to open Settings, then choose **Providers**.
2. Find your provider and click **Sign in** to use a subscription, or **API key** to paste a key.
3. For **Sign in**, click **Open in browser** and finish there; on a remote host you may also paste back a code or redirect URL. For **API key**, paste the key and click **Save key**; it is sent to the host and cleared from the form.
4. When the provider shows as signed in, press **Done**.

The model picker lists only models from providers you have signed in to. More in [Providers and models](models-and-approvals.md#providers-and-models).

<!-- TODO: screenshot of Settings, Providers -->

## Open a project

1. Click **Open project…** below the project list in the sidebar.
2. Choose the folder of a Git repository.
3. The project appears in the sidebar.

More in [Projects, threads, tabs, and drafts](threads.md).

## Send your first message

1. Hover over the project row and click **+**, or choose **New thread**. A draft opens, and nothing exists on the host until you send.
2. In the row above the message box, check the project and that the harness is **Pi**, the built-in agent. In the message box, choose a model. It says **Choose a model** until you pick one.
3. To see an approval in the next step, make sure **Approvals** in the message box reads **Ask each time**. You can also set it in **Settings → New threads**.
4. Ask for one small edit to a file, for example a line added to `README.md`. A question alone may give a reply with nothing to commit.
5. Press `Enter`. The reply appears in the thread while the agent works.

More in [Drafts, messaging, and search](threads.md#drafts-messaging-and-search).

<!-- TODO: screenshot of a new thread with a message typed -->

## Answer an approval

1. With **Ask each time**, a card takes the place of the message box when the agent wants to edit a file or run a command. It shows the host's summary, then the exact call.
2. Read it. Click **Allow once** to let it run, or **Deny once** to refuse.
3. To write a reply instead, click **Reply instead**.
4. The agent may ask more than once. Answer each, and wait for the turn to finish before you review.

<!-- TODO: screenshot of a thread waiting for approval -->

More in [Approvals and command safety](models-and-approvals.md#approvals-and-command-safety).

## Review the changes

1. Click **Toggle Panel** (`Cmd-L`) in the thread, then choose **Changes**.
2. **This turn** shows the selected turn's recorded diff. **Uncommitted** shows the checkout's current changes and the commit controls.
3. Read the diff. Nothing is committed yet.

More in [Changes, History, Files, and Worktrees](changes-and-worktrees.md).

## Commit

1. In **Uncommitted**, stage the files you want, or click **Stage all**. **Stage all** takes every change in the checkout, so check the list first.
2. Type a one-line commit message.
3. Click **Commit**; the button also shows the number of files.
4. Plait reports `Committed` with the new commit. Hooks run as you have configured them. If Git refuses, for example for a missing name and email, Plait shows Git's message.

<!-- TODO: screenshot of Changes, Uncommitted, ready to commit -->

## Next steps

- [Add a machine](machines.md) to run threads on another Mac or a Linux host.
- [Use worktrees](changes-and-worktrees.md#worktrees) so threads do not write to the same checkout.
- [Use Codex and Claude Code](models-and-approvals.md#agents-pi-codex-claude-code) as well as Pi.
- [See the agents](threads.md#agents-started-by-claude-code) and background commands a Claude Code thread starts.
- [Make an automation](automations.md) from a thread that the host runs on a schedule.
