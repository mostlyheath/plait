# First launch and the local host

Plait separates the desktop client from the host daemon (`plait-host`). On first launch from Applications, if no local host is running or installed, Plait unpacks its bundled host into `~/Library/Application Support/Plait/Host`, registers a per-user LaunchAgent (`dev.plait.host`), and connects to its owner-only socket at `~/.local/share/plait/host.sock`.

First launch only installs a missing local server. It leaves alone:

- any host launchd already runs (including one with active work);
- any host answering on the default socket (such as a manually started development host);
- an existing installed host release that is stopped (it registers that release rather than downgrading).

First launch does nothing for source builds or when `PLAIT_HOST_STORE` points to a development store. If opened directly from a mounted DMG or Downloads, Plait asks you to drag it to Applications first.

The client negotiates host protocol versions **1 through 7** per request and degrades gracefully when connected to an older host, disabling only controls that host does not support.
