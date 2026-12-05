# Plait

Plait is a Mac app for working with coding agents. You start threads in your repositories, approve what the agent does, then review and commit the result. The work can run on this Mac or on another machine.

![Plait showing a finished thread and its changed files](docs/images/conversation.png)

The screenshot is Plait's real views drawn over a sample project. The thread is sample data, not a recorded agent run.

## Install

Plait needs Apple Silicon and macOS 15 or later. Read [Install and updates](docs/guide/install.md#install-and-updates) first. Download the DMG from [Releases](https://github.com/mostlyheath/plait/releases), or run this in Terminal:

```sh
curl --proto '=https' -fsSL \
  https://raw.githubusercontent.com/mostlyheath/plait/main/scripts/install.sh |
  bash
```

## Learn more

- [Get started](docs/guide/get-started.md): from download to your first commit.
- [Guide](docs/GUIDE.md): install, projects, threads, approvals, review, undo, and settings.
- [All documentation](docs/README.md)
- [Contributing](CONTRIBUTING.md), which also covers licenses
- [Security policy](SECURITY.md)

Plait is [MIT licensed](LICENSE).
