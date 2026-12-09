Fixed
On Linux, if `plait-host update` starts the new host but cannot update `~/.local/bin/plait-host`, it now restarts the previous release, so the running host and the command stay on the same release.
