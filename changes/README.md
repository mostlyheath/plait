# Change notes

A pull request that changes something a person using Plait will notice adds one
file here. Name it after the branch, for example `fix-worktree-warning.md`. Each
pull request has its own file, so pull requests never conflict over the
release notes.

The first line is the category: `Added`, `Changed`, `Fixed`, or `Removed`. The
rest is one short note in plain words, written for someone using Plait, not
for a reviewer:

```
Fixed
Creating a thread in its own worktree no longer warns that the worktree
changed on disk.
```

Docs, tests, CI and internal refactors need no note.

A note ships with the first release after it merges. The release reads the
notes added since the previous release's tag and publishes them as its notes on
the GitHub release page; nothing needs collecting first. Notes stay here after
they ship, so:

- To change a note before its release, edit it. To drop it, delete it.
- Do not rename or re-add a note that has shipped; it would ship again.
- A preview with no new notes is refused, so each one says what changed.

Each pull request's note is checked when the pull request runs, with
`python3 scripts/changelog.py check`. See [Releasing](../docs/RELEASING.md).
