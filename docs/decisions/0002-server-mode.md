# 0002: Server mode asks through sudo

Status: accepted (2026-12-24)

## Context

An older private helper did the same job on servers reached over SSH. uac-linux
could not replace it: `uac on` goes through polkit, and the policy
refuses remote sessions on purpose.

## Decision

- `auth=sudo` in `/etc/uac-linux.conf` makes the CLI start the same root helper
  through `sudo -k`, which asks for the password in the terminal every time.
- `scripts/install.sh --server` writes that setting, leaves out the tray, the
  icons and the polkit policy, and limits a grant to 4 hours (1 by default).
- The mode comes from the root-owned configuration, never from the environment
  or from guessing whether the session is remote. Anything but `sudo` means
  polkit, so existing desktop installs do not change.

## Rejected

- Allowing remote sessions in the polkit policy: it would let an SSH login turn
  on a grant on every desktop as well.
- Keeping the older helper: two programs with their own rule, audit and cleanup code
  for one job.

## Consequences

- An active grant can be extended without a password, since sudo asks for none
  while it lasts. Any process of that user is already root at that point.
