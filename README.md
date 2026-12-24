<div align="center">
  <img src="data/icons/uac-linux.svg" width="120" alt="uac-linux raccoon logo">
  <h1>uac-linux</h1>
  <p><strong>Time-limited passwordless sudo, from the GNOME top bar.</strong></p>
  <p>English · <a href="README.zh-CN.md">中文说明</a></p>
</div>

---

Type your password once. For the next few hours, `sudo` needs no password. Then it asks again.

## Use

| Top bar | State |
|:---:|---|
| <img src="docs/topbar-off.svg" height="28" alt="raccoon asleep"> | sudo asks for a password |
| <img src="docs/topbar-on.svg" height="28" alt="raccoon awake with a green dot"> | passwordless sudo is on |

Click the raccoon to grant 1–24 hours (6 by default) or revoke. The menu shows when the grant ends.

```console
uac on 6       # grant for 6 hours
uac off        # revoke now
uac status     # current state
uac logs 7d    # audit records
uac doctor     # check the installation
```

## Install

```bash
git clone https://github.com/Nongfsq/uac-linux.git
bash uac-linux/scripts/install.sh
```

On a server without a desktop, add `--server`: only the command line is installed, `uac on` asks for your password in the terminal (so it works over SSH), and a grant lasts 1 hour by default, 4 at most.

Needs Ubuntu (with GNOME for the top bar), systemd, Rust 1.89+ (`sudo apt install cargo`), and an account in the `sudo` group. The installer switches `sudo` to classic sudo, because sudo-rs has no `NOTAFTER`.

Uninstall: `bash scripts/uninstall.sh`

## How it works

- The grant is one sudoers rule with `NOTAFTER`, so sudo itself stops honoring it on time.
- The same file sets `verifypw=any` for you, so `sudo -v`, which tools such as topgrade run first, needs no password during the grant either. It is removed with the grant.
- Every grant and revoke is written to the journal (tag `uac-linux`).
- Turning it on goes through the polkit dialog, which uses the system login stack: if `fprintd` has your finger enrolled and PAM uses it, as it does for `sudo`, the finger works there and the password stays as the fallback. Without a reader nothing changes. `uac doctor` says which applies.
- On a server `sudo` asks for the password instead, every time you turn a grant on. The desktop's polkit policy refuses remote sessions, so an SSH login cannot turn on a grant there.
- While a grant is active, every process running as you can use root.
- The top-bar switch runs as the user unit `uac-tray.service`, started at login: a crash brings it back within seconds and it stops at logout (`journalctl --user -u uac-tray`). A second copy exits quietly.

## Languages

English and 简体中文, following your system language. To add one, copy `crates/uac-i18n/i18n/en-US/uac-i18n.ftl` to a new language folder and translate it.

## Develop

`bash scripts/check.sh` runs every check. Security reports: [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
