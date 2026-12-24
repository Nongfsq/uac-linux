<div align="center">
  <img src="data/icons/uac-linux.svg" width="120" alt="uac-linux 浣熊图标">
  <h1>uac-linux</h1>
  <p><strong>限时免密 sudo，在 GNOME 顶栏一键开关。</strong></p>
  <p><a href="README.md">English</a> · 中文说明</p>
</div>

---

输入一次密码，接下来几个小时 `sudo` 不用再输密码。到时间自动恢复。

## 用法

| 顶栏 | 状态 |
|:---:|---|
| <img src="docs/topbar-off.svg" height="28" alt="浣熊闭眼"> | sudo 要密码 |
| <img src="docs/topbar-on.svg" height="28" alt="浣熊睁眼带绿点"> | 免密已开启 |

点浣熊，选 1–24 小时（默认 6 小时）开启，或立即关闭。到期时间在菜单里。

```console
uac on 6       # 开启 6 小时
uac off        # 立即关闭
uac status     # 当前状态
uac logs 7d    # 审计记录
uac doctor     # 检查安装
```

## 安装

```bash
git clone https://github.com/Nongfsq/uac-linux.git
bash uac-linux/scripts/install.sh
```

没有桌面的服务器请加 `--server`：只装命令行，`uac on` 在终端里问密码，所以通过 SSH 也能用；默认开启 1 小时，最多 4 小时。

需要 Ubuntu（顶栏图标需要 GNOME）、systemd、Rust 1.89 以上（`sudo apt install cargo`），账户在 `sudo` 组里。安装脚本会把 `sudo` 切到经典 sudo，因为 sudo-rs 不支持 `NOTAFTER`。

卸载：`bash scripts/uninstall.sh`

## 原理

- 授权就是一条带 `NOTAFTER` 的 sudoers 规则，到点由 sudo 自己失效。
- 同一个文件还为你设置了 `verifypw=any`，所以 topgrade 等工具开头执行的 `sudo -v` 在授权期间也不要密码；它随授权一起删除。
- 每次开启和关闭都记进 journal（标签 `uac-linux`）。
- 开启走 polkit 验证窗口，用的是系统的登录验证配置：如果 `fprintd` 录入了你的指纹，并且 PAM 像给 `sudo` 那样用上了它，这里也能用指纹确认，密码仍可作为后备。没有指纹读取器的机器不受影响。`uac doctor` 会说明属于哪种情况。
- 在服务器上改由 `sudo` 问密码，每次开启都要输入。桌面版的 polkit 策略不接受远程会话，所以通过 SSH 登录桌面电脑时不能开启授权。
- 授权期间，你账户下的所有程序都能用 root。
- 顶栏开关是 systemd 用户服务 `uac-tray.service`，登录时启动：崩溃后几秒内自动恢复，注销时一起停止（日志：`journalctl --user -u uac-tray`）。重复启动的第二份会自己退出。

## 语言

支持 English 和简体中文，跟随系统语言。要加新语言，把 `crates/uac-i18n/i18n/en-US/uac-i18n.ftl` 复制到新的语言目录再翻译即可。

## 开发

`bash scripts/check.sh` 运行全部检查。安全问题请看 [SECURITY.md](SECURITY.md)。

## 许可证

[MIT](LICENSE)
