# Settings

![The sample thread in Plait Light](../images/conversation-light.png)

Press `Cmd-comma` (or **Plait → Settings…**) for application Settings, and open **Project settings…** from any project's sidebar **…** menu, **File → Project Settings…**, or the command palette. Opening Project settings from a sidebar project menu targets that project without switching the active thread underneath. Press `Escape`, **Done**, or click outside to close.

- **Application tabs:** Settings has six pages with related settings grouped into cards.
  - **New threads** has **Harness**, **Model**, and **Thinking** in the **Defaults** card. Under **Agent harnesses**, use the Pi card for **Approvals** and the Codex or Claude Code card for **Permissions**, installation, and sign-in. **Thread naming** controls automatic names.
  - **Providers** (subscriptions, API keys, custom servers, and the Linear API key).
  - **Machines** (This Mac, remote hosts, and host updates over SSH).
  - **Keyboard** (record, search, and reset shortcuts; each row's **⋯** menu has **Clear** and **Reset**, and the one by the search field has **Reset all shortcuts**; see [SHORTCUTS.md](../SHORTCUTS.md)).
  - **Editor** (file and terminal handoffs).
  - **Appearance** (light/dark/follow macOS, **Stillwater Deep** default dark, **Stillwater**, **Plait Dark**, **Stillwater Light** default light, **Plait Light**, bundled Base16 schemes, **Thread tabs**, **Turns**, and **Show reasoning traces**).
  - Each page that has settings you rarely change ends with **Advanced**, which starts closed every time Settings opens. Under it:
    - on **New threads**, the naming model and each agent's executable (**Choose…**, **Enter path…**, **Use PATH**);
    - on **Machines**, build caches;
    - on **Appearance**, custom `.yaml` Base16 files in `~/Library/Application Support/Plait/themes/`, **Interface font** choosing bundled **Plex Sans** or **System**, monospaced **Code font** defaulting to SF Mono or any installed monospaced family such as `Menlo`, **Code size** from 12 to 14 points defaulting to 12, **Fold earlier turns**, and **Fold finished work**.
  - One line at the foot of every page gives the desktop build, the host's protocol while it is connected, **Third-party notices**, and **Check for Updates**; it says more only when an update is found or a check fails.
  - The line naming the connected machine shows only when the host is not connected, with **Reconnect** and the recovery guide.
  - Whether the changed files show above the message box is **View → Toggle Changed Files**.
- **Project settings:**
  - Below the title, the header names the project's machine and its checkout.
  - Like Settings, the page groups its settings into cards: **Commands** (Trusted vs Sandboxed), **Pi agent** (instructions, **MCP servers**, and any problems with your Pi setup, plus folded lists for skills and prompt templates; each row's **Open folder** shows when you point at it or tab to it), **New threads** (busy-project behavior), and the **Linear** team link.
  - **Advanced** starts closed every time the page opens; under it are **Build output** directories.
  - **Refresh agent setup** is in the command palette.
  - Worktrees are in **File → Worktrees** and the project's sidebar menu.

Preferences live in `~/Library/Application Support/Plait/desktop.json`. Custom Base16 themes automatically adjust low-contrast text and accents for readability.
