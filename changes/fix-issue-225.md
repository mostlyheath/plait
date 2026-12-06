Fixed
If you turned off the Tailscale listener on Linux, run `systemctl --user status plait-host-tailnet.service` after updating to this release and check that it is inactive and either disabled or masked. If needed, turn it off again with `systemctl --user disable --now plait-host-tailnet.service`. Later updates keep it as you left it.
