# Debian 部署与软件升级

适用于 Debian 13 amd64 的 `nexora-workbench` 软件包。源码部署可以检查仓库发布，但不会在网页内替换正在运行的程序。

## 首次安装

1. 下载软件包并验证发布者签名，然后在主机执行 `sudo apt install ./nexora-workbench_<版本>_amd64.deb`。软件包不会自动启动 Nexora。
2. 在 `/etc/nexora-workbench/nexora.env` 设置访问 Origin。MySQL 8.0 用户在第一次启动前设置 `NEXORA_DATABASE_URL`；未设置时用 SQLite。参见[部署配置](deployment.md)和[存储说明](storage.md)。
3. 执行 `sudo systemctl enable --now nexora-workbench.service`，按[首次设置](accounts.md)创建管理员。首装码在 `/var/lib/nexora-workbench/setup-code`。
4. 安装包内置发布公钥时，安装后即可用于后续网页升级，不必再手工导入同一份公钥。首次安装仍应从可信渠道独立获取发布者公钥、核对指纹并验签，不能用待安装包提供的公钥给它自己验签。

升级服务按以下顺序选择一份公钥环，不把它们合并。首次找到的文件若无效，会拒绝升级，不会改用下一份。

1. `/etc/nexora-upgrade/override.gpg` 是主机管理员显式指定的公钥环。使用此文件时，主机管理员负责轮换信任。
2. `/usr/share/nexora-workbench/release-keys.gpg` 是**当前已安装包**随附的公钥环，随已通过验签的升级包更新。
3. `/etc/nexora-upgrade/trustedkeys.gpg` 兼容尚未内置公钥的安装。升级到内置公钥的包后，该兼容文件仍保存，但不再参与验签。

如果现有实例尚未配置公钥，从可信渠道取得并核对文件后，把公钥转换成二进制公钥环供旧包使用。如希望主机始终保留自己的信任设置，将下方安装目标改为 `override.gpg`。

```sh
gpg --dearmor < publisher.asc > trustedkeys.gpg
sudo install -d -o root -g root -m 0755 /etc/nexora-upgrade
sudo install -o root -g root -m 0644 trustedkeys.gpg /etc/nexora-upgrade/trustedkeys.gpg
systemctl is-active nexora-upgrade.path
```

手动安装和自动安装都只允许更高的 Debian 版本，等版本和较低版本均拒绝。安装保留 `/etc/nexora-workbench/nexora.env` 与数据目录，已有服务会短暂停止后启动。升级前在主机备份数据库、文件对象和实例密钥，确保有足够的空间以及新软件包所需依赖。升级失败时用 `sudo journalctl -u nexora-upgrade.service -u nexora-workbench.service` 检查主机日志，不会自动安装旧版本。

## 从发布仓库升级

在「设置 → 系统设置 → 软件升级」选择托管平台和仓库。默认使用 `ConRaD-1009/nexora` 的 GitHub Releases。GitHub 私有仓库使用有仓库 Contents 读取权限的令牌。对于 Gitea，先在 `nexora.env` 中填写主机信任的 HTTPS 根地址（含子路径亦可），例如 `NEXORA_UPDATE_GITEA_BASE=https://git.example.com/`，然后重启服务，地址会加密存入数据库，后续可以省略此变量。要更换地址，重新设置该变量；要撤销，显式设置为空并重启。更换或撤销时会清除旧 Gitea 令牌。已有 Gitea 实例首次升级到这一版本时请保留原变量，以便导入现有地址。Gitea 私有仓库需要有该仓库读取权限的 Personal Access Token（`read:repository`）。私有 CA 须由主机信任；Gitea 发布附件应由配置的 Gitea Origin 提供。保存后不回显令牌；改换仓库时旧令牌不发送给新仓库。

「检查更新」检查近期稳定发布并显示找到的最高可安装版本。点击「安装此版本」并确认即可提交安装。可选「定时检查」，间隔为 1–168 小时，再选择是否在找到更新时自动安装。两项默认关闭。自动检查不要求保持浏览器打开。

发布标签使用 `v主.次.修`，附件包含对应版本的 `nexora-workbench_<主.次.修>-<打包修订>_amd64.deb` 和同名追加 `.asc` 的分离签名文件。预发布与草稿不参与检查。上传发布时同时上传安装包和签名。

## 发布签名与密钥轮换

在自己的发布机上运行，使用真实发布者身份并设置口令。密钥库放在仓库外，Git 只提交导出的公钥。

```sh
install -d -m 0700 "$HOME/.local/share/nexora-signing"
export GNUPGHOME="$HOME/.local/share/nexora-signing"
gpg --quick-generate-key 'Nexora Release <release@example.com>' ed25519 sign 2y
gpg --list-secret-keys --fingerprint

# 把下方占位值替换成上一条命令显示的完整指纹。
FINGERPRINT=替换为完整指纹
gpg --armor --export "$FINGERPRINT" > key/nexora-release.asc
export GPG_TTY="$(tty)"
NEXORA_DEB_REVISION=1 NEXORA_SIGNING_KEY="$FINGERPRINT" ./packaging/debian/build.sh
```

`NEXORA_SIGNING_KEY` 指定给本次安装包签名的本地私钥。安装后用于验证后续包的 ASCII 公钥按顺序从 `NEXORA_RELEASE_PUBLIC_KEY` 指定的文件、`packaging/debian/keys/nexora-release.asc`、仓库中的 `key/nexora-release.asc` 选取。签名私钥与内置公钥可以对应不同的密钥。签名构建须同时提供内置公钥。无签名构建仍可生成普通安装包。网页升级要求候选包带有有效签名。包版本来自 `Cargo.toml` 和 `NEXORA_DEB_REVISION`，每次可安装的发布都需提高版本。

### 从旧密钥换到新密钥

1. 生成新密钥，用新指纹导出的公钥替换打包使用的公钥文件。使用仓库公钥时替换 `key/nexora-release.asc`。
2. 构建版本更高的**过渡包**，但 `NEXORA_SIGNING_KEY` 仍填写旧指纹。发布此包和对应签名。实例先用当前的旧公钥验证整个包；验证通过并安装后，才改用包内的新公钥。未签名的候选包或签名不受信任的包不能改变信任。
3. 实例完成过渡升级后，后续包内仍保留新公钥，用新指纹签名即可。若需给未及时安装过渡包的实例留出窗口，可以同时设置 `NEXORA_SIGNING_KEY=旧指纹` 和 `NEXORA_SECONDARY_SIGNING_KEY=新指纹`，把两个签名写入**同一个** `.deb.asc`；任一当前受信任的签名通过即可升级。
4. 停用旧签名后，仍只信任旧密钥的实例不能直接跳到仅由新密钥签名的版本。应先上传保留的过渡包及其签名，再升级到当前版本。使用主机覆盖公钥环的实例由管理员手工更新信任，不随包替换。

若旧私钥遗失或疑似泄露，不能依赖它为新公钥建立信任，应通过独立可信渠道向实例管理员交付新公钥。

## 上传安装包

在同一页面分别选择 `.deb`（最多 128 MiB）与对应签名（最多 4 KiB），点击「上传并升级」并确认。此方式不读取或修改仓库配置，也不依赖自动检查开关。与仓库安装使用相同的验签、版本比较及安装服务；已有升级处理中时不会并行安装。使用反向代理时，按包大小和连接速度配置上传限制与超时。
