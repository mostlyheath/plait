Added
Host packages now include the `plait` command for working with the host on
the same machine from a terminal or script: read status, threads, and
automations, watch a thread, start a thread, send a message, stop a run, and
run an automation now. Run `plait --help` for the full list. On Linux, the host installer, remote machine install, and
`plait-host update` link it at `~/.local/bin/plait` alongside `plait-host`. On
Mac, choose **Install the plait command** from the command palette to link
`~/.local/bin/plait`, and later host updates keep that link current.
