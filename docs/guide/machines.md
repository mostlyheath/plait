# Machines

- The header names the machine this window works on in its first chip, before the project, with the sidebar open or hidden, and it stays there when the window is too narrow for the project and branch.
  - Hover over it for how the machine is reached and whether it is connected.
- With the sidebar open, the thread's own row names the project, so the header leaves the project chip out until **View → Show → Header Chips** is on. The machine chip stays.
- The header also keeps the project chip for a view the sidebar has no row for (Worktrees, Linear issues, the Graph), or a thread whose row it is not listing, such as one in a folded project.
- With thread tabs the header has no chips, so the machine is the first item in the message box's settings row and the branch sits under the box, with the project when Header Chips is on or the sidebar is hidden; when the window is under 760 wide, the project and branch sit there the same way.
- The message box's settings row starts with the machine chip in every thread and draft, in main text on the machine's tint fill, or the hover fill when it has none. A tight row shortens it to the glyph first.
- The window title is **Plait — _machine_** on every machine, this Mac included.

- The machine control is at the top of the sidebar, above **New thread**: a dot for the link (the running mark while connecting), the machine's name, and **This Mac**, **SSH** or **Tailscale** for how it is reached; when the machine is not connected it says **Connecting…** or **Offline** instead.
  - When the sidebar lists all machines, the connected switcher says **All machines**. Hover over it for the connection details.
  - Click it, or the machine chip in the header, or press **Ctrl-M**; the menu opens under it.
  - Each row shows a machine's state: a mint dot when its host answers, a hollow one when it does not, and under its name what the host reports, such as **2 working · 1 needs you · 3 automations**, or **Not reachable**.
  - The current machine says **This window**.
  - Hover over a row for how the machine is reached.
  - Plait keeps a connection to each saved machine for this; it starts a few seconds after launch, reads every 20 seconds, and tries a machine that is off less and less often, up to every five minutes.
  - With more than eight saved machines the menu opens with a search field focused: type part of a machine's name or address to filter the list. With eight or fewer it has no field, because the whole list fits.
  - Use the arrow keys and Return to choose, or Escape to close.
  - **Ctrl-1** through **Ctrl-9** choose machines in list order.
  - The command palette also lists each machine by name.
  - In **Settings → Keyboard**, you can change individual machine shortcuts and assign keys to machines beyond the ninth. Bindings follow list order.

- While a switch connects, the control shows the current machine and, after an arrow, its destination.
- If it fails, the menu says why under that machine, with **Retry** and **Edit connection…**.
- The chevron at the right of a row opens that machine's details: how it is reached, its host's version when Plait has read it, and **Rename…**, **Edit connection…** and **Remove…** (removal is confirmed in Settings).
- An offline machine offers **Reconnect**.
- After a host update check finds a release, **Host update** opens its settings.
- **Add machine…** opens the Add a machine sheet.

**Settings → Machines** selects which machine's host this window works with: **This Mac**, or another Mac or Linux machine over **SSH** or **Tailscale**. Each window works with one machine at a time.

- The sidebar starts with this window's projects and threads. With several machines saved, open the machine menu and choose **Sidebar shows → All machines** to include the other machines' projects and threads as they last reported them. Choose **Only this window's machine** to follow the window again. Plait remembers this choice on the device.
- A project that is also on another machine says so in its **…** menu and when you hover over its row, and the copies are matched by the repository's first commit, so the folders may have different paths.
- When the sidebar lists several machines, each thread starts with its machine's glyph in its chosen tint, or in the hint text colour if it has no tint. Hover over another machine's thread to see its machine name, or select the thread to open it on that machine.
- A machine that has stopped answering keeps its threads in the list, greyed, with **Not reachable**.
- A project hidden on its own machine is not listed.
- **Needs you** counts what waits for you on every listed machine, and its overview shows what waits on the others under **On other machines**; click one to go to it.
  - A machine that is not answering is not counted.
- In a new thread's draft, the machine chip at the start of the message box's settings row is a control when more than one machine is saved: click it to list the saved machines, each with the folder this project has there, and choose one. With one saved machine it is a label.
  - The window moves to that machine and opens the draft there, in the same project when that machine has it, with what you typed.
  - Nothing moves until the machine answers, and the draft you left keeps its words.
- A project that exists only on another machine has **New thread on _machine_** on its row, which does the same.
- The keyboard shortcuts that step through threads, **Next Thread Needing Me** among them, still cover only the window's machine.
- The open folder belongs to the machine it was chosen on: after a switch, the window opens one of the new machine's projects and never lists or saves the other machine's folder as its own.
- Folding a project folds it only on that machine.
- A worktree removal that finishes after a switch or a reconnect changes the lists, and shows its result, only on the machine it ran on, once that machine's host is checked.

**Saved work per machine.** Unsent work belongs to the machine entry selected in Plait when you typed it:

- **Unsent drafts, thread message boxes, waiting messages and a thread's approval choice** are saved for that machine and shown only while it is selected. A thread with the same ID on another machine, or in another folder, neither shows nor changes them. Reinstalling a machine's host keeps its saved work, because the work belongs to the machine entry, not to that host's identity.
- **Typing is always saved,** including during a switch or a reconnect, or while the machine's host is still being checked.
- **Sending waits** until the selected machine's host has been checked, and sends only a draft written for that machine. This includes Retry, Wait and **Own worktree**. A waiting message is settled by host receipts only from the host that accepted it.
- **Before a switch,** Plait saves the open draft and the machine's tabs, then puts its workspace away. Each machine keeps its own tabs.
- **Drafts from earlier versions** of Plait are copied once to This Mac on the first launch. An earlier version opening the same saved workspace still sees them.

Each machine's saved work is its own file in the desktop state folder, under `desktop-machines/`, and holds up to 8 MiB.

- Past that, the work stays in memory with a notice.
- Plait stays open, rather than close a window or quit, until it can save.
- If the system ends Plait anyway, for example at shutdown, the unsaved work is written whole to `desktop-machines/recovery/`, and the next launch tells you where it is.

To add a remote machine, choose **Add machine…** in the machine menu, the command palette, or **Settings → Machines**. Type the machine: a host name, `you@workstation`, or an alias from `~/.ssh/config`. **Continue** checks it in three steps and shows each one:

1. **Reach it over SSH.** Plait runs `ssh -T -o BatchMode=yes … -- <destination>` with your own SSH keys or agent and never asks for or stores a password. If this fails, the line says which way: no machine by that name, no answer within 15 seconds, your key was refused, or this Mac has not accepted the machine's host key. Each says what to try.
2. **Look for Plait's host.** If the machine has none, **Install Plait on _machine_** installs it: the machine downloads the release's prebuilt host for Linux x86_64 or arm64, with Node and the runtime included, checks it against the signed manifest, and starts it as your user. Nothing is compiled there and nothing uses `sudo`.
3. **Connect.** Plait opens its link to the host and checks that the two can talk.

Under the field, Plait suggests machines it can see from this Mac: the host aliases in your `~/.ssh/config` and the Linux and macOS machines your Tailscale lists, with whether each is online.

- Click one to type it.
- The suggestions follow what you type and leave out machines you have already added.
- Plait reads both on this Mac and sends them nowhere; it follows an `Include` in your SSH configuration only to files inside `~/.ssh`.

When all three pass, the sheet shows the name the machine gives itself, which you can change, and **Switch to _machine_** or **Add without switching**. Nothing is saved before the machine answers, and Escape or **Cancel** saves nothing. If a step fails, what you typed stays and **Retry** runs the checks again.

- **Connection options** holds the SSH port and the host's store path, for a machine that needs them.
- SSH works over Tailscale too: type the machine's Tailscale name.
- To skip SSH, choose **Tailscale directly** there and give the port (`7419` by default).
  - That needs a Linux host that has authorized your login with `plait-host tailnet allow --me` (and `plait-host tailnet allow-node <name>` for tagged devices) and runs `plait-host serve --tailnet` (or `plait-host install-service --tailnet`).
  - Plait cannot install or update a host it reaches only this way.

- Switch machines from the machine menu at the top of the sidebar; it connects in the background, and if connecting fails, Plait stays on the current machine and reports the error.
- The window remembers its last machine and reconnects at launch without blocking.
- Each machine row in **Settings → Machines** has a **⋯** button, shown when you point at the row or tab to it. Its menu has:
  - **Tint**, which gives the machine a colour of your own: **None** or one of eight swatches.
    - A tinted machine shows its colour beside its name on the row.
    - A tinted machine's chip in the header and the message box, and its glyph at the top of the sidebar, take that colour, so two windows on two machines are told apart at a glance. The tint is a small fill or glyph colour, never a line along the window's edge.
    - The tint is kept on this device.
  - **Rename…** changes the name Plait shows for a saved machine.
  - **Edit connection…** opens the same sheet with the machine's address, port and store filled in; it runs the same checks and saves only when the machine answers, so a mistyped address never replaces one that works. **Rename…** and **Edit connection…** both keep the machine's drafts and tabs.
  - **Remove…** forgets a machine locally without affecting its host or threads.
- For the current machine, **Settings → Machines** also shows the space used by per-thread build caches with a **Clear** control (which asks for confirmation and removes idle thread caches only; active runs keep theirs).
- Live remote verification against a separate Linux host remains open; see [Remote hosts](../REMOTE.md) for transport and Linux service details.

**Manage machines…** opens the saved list in Settings. The menu uses the names you saved. Once connected, the header chip, the message box, the sidebar's machine control and the window title use the name the machine's host reports.

Press **Cmd-Option-J** (Next Thread Needing Me) to open the oldest waiting approval, followed by failures or interruptions, then unread results. Archived threads are excluded. Settings and any available Update sit beside the machine control.

A blue open ring marks an active thread in the sidebar and tabs, and appears
beside the current turn’s state and any tool still running. The ring turns
while work is in progress. It stays still when macOS **System Settings →
Accessibility → Display → Reduce motion** is enabled. If the host disconnects, cached activity stops animating until
the connection returns.

**Each machine's own projects:** Hosts supporting the workspace stream ([HOST.md](../HOST.md#workspace)) keep their own opened and hidden projects, worktree ownership, and read/unread state.

- On this Mac, existing desktop lists import into this Mac's host once.
- Switching machines shows that machine's projects.
- Choose **Open project…** (`Cmd-O`) to pick a folder on this Mac, or browse another machine's folders through its host (repositories open in one step; a typed absolute path also works).

**Plain folders:** A folder that is not a Git repository opens too. Threads, approvals, and the file viewer work there; Changes, History, branches, worktrees, and undo need Git and say so. Nothing an agent changes in a plain folder can be undone, and no file is protected as already changed.
