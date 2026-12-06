# Models, providers, agents, and approvals

## Providers and models

The host owns all provider credentials; the desktop never reads or saves them. Open **Settings → Providers** to add:

- **Subscription:** Sign in via browser (on a remote host, paste the returned code or redirect URL into Plait).
- **API key:** Paste once; the key is masked, sent directly to the host, and cleared from the form.
- **Custom server:** Add an OpenAI-compatible base URL, optional key, and model IDs (**Check connection** lists reported models without saving the entered key).

Each provider row keeps its **Sign in** or **API key** button.

- **Sign out**, **Check**, **Edit** and **Remove** are in the row's **⋯** menu, which shows when you point at the row or tab to it.
- **Find a provider** appears when the host lists more than eight providers.
- To read the providers and keys again, use **Reload providers** in the command palette; the page offers it too if the list could not be loaded.

The model picker lists only signed-in models, grouped by provider. A provider's models are listed once you sign in to it; **Settings → Providers** lists every provider and how to sign in. Click a model's star, or press `Cmd-D`, to pin it under **Favorites** at the top of the picker. Favorites work in the Pi, Codex, and Claude Code pickers alike.

Credentials are stored on the host in `~/.pi/agent/auth.json` (mode `0600`) and custom servers in `~/.pi/agent/models.json`.

- You can also authenticate via the bundled Pi CLI (`/login`) and reload providers without restarting.
- A key or provider header written as `$NAME` or `${NAME}` in `models.json`, and a built-in provider's key variable such as `OPENAI_API_KEY`, are read from your login shell, as in a new terminal.
  - Plait uses these values only to look up provider keys and does not add them to the environment of Git or its hooks. (Trusted commands, MCP servers, Codex, and Claude Code read your login shell themselves.)
  - Shortly after the host starts, such providers show as signed in, and the model picker updates without a restart; after changing a startup file, reload providers.
  - If the host can't read your shell, **Settings → Providers** says so after a reload, and keys from it may be out of date.
- Cloud credentials for Amazon Bedrock, Google Vertex, and Azure OpenAI endpoints still need to be in the host's own environment.
- Changing an endpoint's server forgets its saved key; enter the key again.
- An endpoint whose credentials are not plain text in `models.json` (a variable, a command, or a sign-in) can only be moved to another server by editing `models.json`.
- Set **Harness**, **Model**, and **Thinking** in **Settings → New threads → Defaults**, and change an open thread's model (`Cmd-Shift-M`) or effort in the message box between runs.

**Thread naming:** In **Settings → New threads → Advanced → Naming model**, choose a
naming model to enable short, task-focused names. This model is separate from
the coding model and works for Pi, Codex, and Claude Code threads. For a local
model, add its OpenAI-compatible endpoint in **Providers**, then select it here.
The address must be reachable from the selected host; `localhost` means that
host, not the desktop.

Naming is off until you choose a model. When enabled, the host sends up to
8,000 characters of the first message text in one extra model call. It sends
no images, files, tools, or later conversation. The coding run does not wait
for the name. A timeout, unavailable model, or full naming queue leaves the
prompt-based title in place; no other provider is used. Existing conversations
and names you set yourself stay unchanged. Turn **Automatic names** off to stop
new naming calls and cancel pending ones. These settings belong to the host,
so naming continues when the desktop closes.

## Agents (Pi, Codex, Claude Code)

- **Pi** (built in): Uses Plait's approvals and per-project command policy.
  - Pi threads load your user-level `AGENTS.md`, Pi skills, and prompt templates (listed in **Project settings** and offered via `/`).
  - Pi also supports configured stdio and anonymous or header-key HTTP **MCP servers**: toggle servers per project in **Project settings → Pi agent → MCP servers**.
  - Project-defined entries in `.pi/mcp.json` start disabled as **Needs review** and bind to their exact definition (changing the file disables them as **Changed**).
  - MCP browser OAuth and named CLIs are planned.
- **Codex** and **Claude Code:** Configured in **Settings → New threads**, under **Agent harnesses**.
  - Plait runs your own installed `codex` or `claude` binary (from login `PATH` or an executable you choose under **Advanced**) with its own sign-in, configuration, instructions, and MCP servers.
  - Without one, **Install** puts the tested version in the host's own folder, and **Sign in** runs the CLI's sign-in from the app.
  - **Claude Code one-time setup:** Plait does not bundle Anthropic's Agent SDK. On first use, Claude Code reads **Needs setup**.
    - To start setup, click **Set up** in **Settings → New threads**, choose **Claude Code** in a new thread's harness list, or run **Set up Claude Code threads** from the command palette.
    - Plait downloads the single pinned SDK tarball from npm, verifies its checksum, and stores it beside the host database.
    - The harness list and the palette open **Settings → New threads**, which shows progress and any failure.
    - When Claude Code is ready, choose it for the new thread.

## Approvals and command safety

![A thread waiting for approval to run cargo test in the command sandbox](../images/approval.png)

- **Pi threads:** Set **Approvals** to **Ask each time** or **Automatic** in the Pi card under **Settings → New threads → Agent harnesses**, or override it per thread in the message box.
  - With **Ask each time**, every file edit and command waits for your decision in an approval card drawn in the message box's place (**Allow once** `Cmd-Option-Y`, **Deny once** `Cmd-Option-period`, acting only when the card is visible in conversation).
  - The card asks the question, gives the host's summary first, then the exact call.
  - A call that is only a plain one-line command is shown as the command; any other call is shown as the host sent it.
  - Nothing is folded behind a control, but a long call scrolls inside its box.
  - Choose **Reply instead** below the card to show the message box beneath it for that approval; any unsent draft stays intact while the box is hidden and after the approval is answered.
  - In both modes, Pi's file tools refuse to modify pre-existing dirty files.
  - **Command policy** (**Project settings → Commands**):
    - **Trusted** (default) runs commands as your user with network and full checkout access.
    - On macOS, **Sandboxed** runs commands offline with read-only checkout access and a private per-thread cache (sandboxed projects always ask approval before MCP tool calls, though an enabled local MCP server still runs as a local process).
    - Archiving a thread removes its private build cache once no run or command in it is active (and unarchiving recreates it on demand).
    - Across threads, the host caps idle build caches at the smaller of 20 GB or 10% of the store volume's free space, evicting the oldest-used idle caches first.
    - Linux hosts support trusted commands only; Linux command sandboxing is planned ([LINUX-SANDBOX.md](../LINUX-SANDBOX.md)).
- **Codex and Claude Code threads:** Choose **Permissions** in the harness’s card under **Settings → New threads → Agent harnesses**, or in the message box for one thread.
  - **Codex:** `Read only`, `Ask`, `Approve for me`, `Full access` (default). Mode changes apply on the next turn.
  - **Claude Code:** `Ask`, `Accept edits`, `Plan`, `Auto` (default), `Bypass`. Mode changes apply immediately.
  - Harness permission requests appear as one-shot Plait approval cards. Plait's pre-existing dirty-file guard does not block Codex or Claude Code edits (approval cards list dirty paths as a warning). If the harness's own configuration overrides the chosen mode, an amber notice inside the message box says so.
