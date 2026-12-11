# Nexora

Nexora 是一个自托管工具工作台，由 Rust 服务提供 Web 控制台。结构化数据默认存入 SQLite，也可使用 MySQL 8.0。文件内容保存在服务的本地数据目录。

- **账户与安全**支持管理员首装、成员管理、双因素验证、通行密钥和会话撤销。
- **FileDock** 用于管理文件和目录，以及按需发布公开下载链接。
- **AuthDock** 通过 OpenID Connect（OIDC）让外部应用使用 Nexora 账户登录。
- **系统通知**通过 Bark、HTTPS Webhook 和 SMTP 投递文件上传和应用授权事件。

[查看项目文档](docs/README.md)

WebUI 设计基线和组件约定见 [Nexora 设计系统](design-system/nexora/MASTER.md)。
