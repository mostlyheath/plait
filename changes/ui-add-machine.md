Changed
Add machine… now opens a sheet that asks only for the machine: a name,
user@host, or an SSH alias. Continue reaches it over SSH, looks for Plait's
host and connects, showing each step, and says what to try when one fails.
A machine without Plait can be given it from the same sheet. Nothing is
saved until the machine answers; then you can change its name and switch to
it or add it without switching. The SSH port, the store path and a direct
Tailscale connection are under Connection options.
