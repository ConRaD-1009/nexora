# Debian 部署与软件升级

适用于 Debian 13 amd64 的 `nexora-workbench` 软件包。源码部署可以检查仓库发布，但不会在网页内替换正在运行的程序。

## 首次安装

1. 下载软件包并验证发布者签名，然后在主机执行 `sudo apt install ./nexora-workbench_<版本>_amd64.deb`。软件包不会自动启动 Nexora。
2. 在 `/etc/nexora-workbench/nexora.env` 设置访问 Origin。MySQL 8.0 用户在第一次启动前设置 `NEXORA_DATABASE_URL`；未设置时用 SQLite。参见[部署配置](deployment.md)和[存储说明](storage.md)。
3. 执行 `sudo systemctl enable --now nexora-workbench.service`，按[首次设置](accounts.md)创建管理员。首装码在 `/var/lib/nexora-workbench/setup-code`。
4. 网页安装需要管理员从受信任渠道独立获取发布者公钥，再安装二进制 OpenPGP 公钥环。确认密钥指纹后，可用 `gpg --dearmor < publisher.asc > trustedkeys.gpg` 生成公钥环。不要从待安装的同一份发布附件临时取得信任。仓库令牌不能代替发布者签名。

```sh
sudo install -d -o root -g root -m 0755 /etc/nexora-upgrade
sudo install -o root -g root -m 0644 trustedkeys.gpg /etc/nexora-upgrade/trustedkeys.gpg
systemctl is-active nexora-upgrade.path
```

手动安装和自动安装都只允许更高的 Debian 版本，等版本和较低版本均拒绝。安装保留 `/etc/nexora-workbench/nexora.env` 与数据目录，已有服务会短暂停止后启动。升级前在主机备份数据库、文件对象和实例密钥，确保有足够的空间以及新软件包所需依赖。升级失败时用 `sudo journalctl -u nexora-upgrade.service -u nexora-workbench.service` 检查主机日志，不会自动安装旧版本。

## 从发布仓库升级

在「设置 → 系统设置 → 软件升级」选择托管平台和仓库。默认使用 `ConRaD-1009/nexora` 的 GitHub Releases。GitHub 私有仓库使用有仓库 Contents 读取权限的令牌。对于 Gitea，先在 `nexora.env` 中填写主机信任的 HTTPS 根地址（含子路径亦可），例如 `NEXORA_UPDATE_GITEA_BASE=https://git.example.com/`，然后重启服务，地址会加密存入数据库，后续可以省略此变量。要更换地址，重新设置该变量；要撤销，显式设置为空并重启。更换或撤销时会清除旧 Gitea 令牌。已有 Gitea 实例首次升级到这一版本时请保留原变量，以便导入现有地址。Gitea 私有仓库需要有该仓库读取权限的 Personal Access Token（`read:repository`）。私有 CA 须由主机信任；Gitea 发布附件应由配置的 Gitea Origin 提供。保存后不回显令牌；改换仓库时旧令牌不发送给新仓库。

「检查更新」检查近期稳定发布并显示找到的最高可安装版本。点击「安装此版本」并确认即可提交安装。可选「定时检查」，间隔为 1–168 小时，再选择是否在找到更新时自动安装。两项默认关闭。自动检查不要求保持浏览器打开。

发布标签使用 `v主.次.修`，附件包含对应版本的 `nexora-workbench_<主.次.修>-<打包修订>_amd64.deb` 和同名追加 `.asc` 的分离签名文件。预发布与草稿不参与检查。不接受源码 ZIP、任意 Debian 包或缺少受信任签名的包。构建发布件

```sh
NEXORA_DEB_REVISION=1 NEXORA_SIGNING_KEY=发布密钥指纹 ./packaging/debian/build.sh
```

构建者将生成的 `.deb` 与 `.deb.asc` 上传至 GitHub 或 Gitea 的发布。程序版本来自 `Cargo.toml`，同一程序版本若只调整打包内容，可以增加打包修订。密钥私钥不要放进仓库。若未配置签名密钥，构建仍可生成 Debian 包，但不能作为网页升级的可信发布件。

## 上传安装包

在同一页面分别选择 `.deb`（最多 128 MiB）与对应签名（最多 4 KiB），点击「上传并升级」并确认。此方式不读取或修改仓库配置，也不依赖自动检查开关。与仓库安装使用相同的验签、版本比较及安装服务；已有升级处理中时不会并行安装。使用反向代理时，按包大小和连接速度配置上传限制与超时。
