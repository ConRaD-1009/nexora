# 数据库与本地存储

[返回文档目录](README.md)

结构化数据可以保存到 SQLite 或 MySQL。FileDock 的文件内容始终保存在 `NEXORA_DATA_DIR/objects/`，不会写入数据库。

## 默认使用 SQLite

不设置 `NEXORA_DATABASE_URL` 时，Nexora 使用本地 SQLite。数据库文件为 `NEXORA_DATA_DIR/nexora.sqlite3`。

## 可选的 MySQL 8.0 后端

MySQL 模式支持 8.0.17 起的 MySQL 8.0 修订版本，账户、FileDock 元数据、AuthDock 和通知数据都保存在 MySQL 中。本地文件内容不会写入 MySQL。

为新实例预先创建一个空数据库和专用数据库账号。账号需要在该库内读取和修改数据，以及首次启动和升级时创建、修改表、索引和外键的权限。Nexora 不会创建数据库。用空的本地数据目录配置新安装，例如：

```bash
export NEXORA_DATA_DIR=/var/lib/nexora-mysql
export NEXORA_DATABASE_URL='mysql://nexora:ENCODED_PASSWORD@db.example.com:3306/nexora'
cargo run --locked
```

将真实连接串放在只允许服务账号读取的部署配置中，并对密码里的 `@`、`:`、`/` 等字符做 URL 百分号编码。MySQL 连接默认校验证书和主机名，私有 CA 可通过连接参数 `ssl-ca` 指定。仅本地开发若没有 TLS，可显式使用 `?ssl-mode=disabled`。数据库连不上时服务会失败退出，不会回退到 SQLite。

同一个 MySQL 数据库只能供一个 Nexora 进程使用，且必须搭配首次初始化时绑定的本地数据目录。设置连接串不会将旧的 SQLite 数据导入 MySQL，也不要直接给现有 SQLite 数据目录改用 MySQL。数据库迁移是同一种数据库内部的结构升级。

## 数据库初始化与迁移

SQLite 的迁移位于 `migrations/sqlite/`，MySQL 的迁移位于 `migrations/mysql/`。两者各有一份 `0001_initialize_instance.sql`，由服务首次启动时自动应用，不需要手工执行。

首次发布前，旧的 `0001`–`0008` 已合并为初始化迁移。使用旧迁移链创建的开发库不能直接用于当前版本。测试请使用新的数据目录和空数据库；需要保留旧数据时，请保留原库、备份及对应的旧版本。首个版本发布后，调整结构只追加新迁移，不修改已发布的迁移。

## 配置保存位置

系统通知及通道、软件升级、应用配额和权限、AuthDock 客户端以及外部访问地址均进入所选数据库。Gitea 来源地址由主机授权后随升级设置持久化，仓库令牌、通知凭据和 AuthDock 签名私钥加密保存。网页主题仍是当前浏览器的个人偏好。

数据库连接串和主机启动参数不存入所连接的数据库。加密用的实例主密钥仍是数据目录下的 `instance.key`，不要和数据库备份放在同一个无访问隔离的位置。反向代理的 HTTPS 证书及其私钥由反向代理管理。

## 备份所需数据

先停止 Nexora，再一并保管数据库、`NEXORA_DATA_DIR/objects/` 和 `NEXORA_DATA_DIR/instance.key`。SQLite 模式下备份本地数据库文件。MySQL 模式下备份 MySQL 数据库，并另外保留同一数据目录下的 `mysql-storage-id`。

密钥丢失后，已加密的 TOTP、通知配置、软件升级凭据和 AuthDock 签名材料无法解密。恢复时使用原 Issuer、数据库和实例密钥，以延续应用配置、JWKS 签名和用户标识。正式备份恢复流程留到 M3。
