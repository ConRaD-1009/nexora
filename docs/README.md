# Nexora 文档

首次部署时，先阅读构建与部署指南，再创建首位管理员。已有运行实例可按模块查阅使用和配置说明。

## 构建与运行

- [构建、启动与部署](deployment.md)
- [SQLite、MySQL 与本地存储](storage.md)

## 功能与设置

- [首次设置、账户与安全](accounts.md)
- [FileDock 文件管理与公开分发](filedock.md)
- [AuthDock 应用登录与 OIDC 接入](authdock.md)
- [系统通知与投递设置](notifications.md)
- [系统日志](logs.md)
- [Debian 部署与软件升级](upgrade.md)

## 版本范围

当前为 M2，面向全新安装。旧版数据迁移、插件平台和产品内自动更新不在首版范围内。Debian 安装包与正式备份恢复流程留到 M3。

## 图标资源

页面图标、Apple Touch 图标和 Web App Manifest 位于 `web/public/icons/`。Vue 界面品牌图标与设计参考位于 `web/src/assets/brand/`。Manifest 仅声明外观及图标，不提供离线模式。

## 许可证

GNU GPL v3（GPL-3.0-only）。详见 [LICENSE](../LICENSE)。
