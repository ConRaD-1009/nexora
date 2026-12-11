# Nexora 项目协作规则

## 项目结构

- 从当前仓库继续开发，沿用根目录 `LICENSE`。旧版 Nexora 仅作功能参考，新版面向全新安装。
- `src/` 是单一 Rust 服务，`web/` 是单一 Vue 控制台，`migrations/` 放新版 SQLite 向前迁移，`migrations/mysql/` 放 MySQL 8.0 向前迁移。FileDock 和 AuthDock 随服务发行，通知归系统设置。功能落地时再增加模块，路由由应用入口显式装配。
- 修改数据库结构时新增迁移，保留已应用的 SQL 文件及其换行。默认在回环地址监听，实际部署通过 HTTPS 反向代理访问。

## 本地目录

- `docs/plans/` 存放开发计划和实施方案，仅在本地保留。方案缺失时使用 README 和已跟踪代码确认项目边界。
- 项目下载的安装包、第三方程序、Cargo 和 npm 依赖及缓存、构建产物和本地运行数据全部放在根目录 `build/`。Rust 使用 `build/rustup`、`build/cargo` 和 `build/target`，前端通过 `node scripts/web.mjs` 安装和构建。
- 测试代码、脚本、数据、报告、录屏和测试工具配置全部放 `build/verification/`。产品源码禁止混入单元测试和测试专用分支，真实配置、数据库、凭据和密钥也只留在本地。

## 提交和推送

- Git 提交说明使用简短的中文，概括本次改动。
- 逐个暂存已确认需要的文件。项目源码、必要的项目配置和锁文件、数据库迁移、构建部署入口、许可证以及必要的使用和协作文档可以提交。
- 提交前检查 `git diff --cached --name-status`、`git diff --cached` 和 `git ls-files -ci --exclude-standard`。最后一条命令必须无输出。检查源码差异中的内嵌测试，禁止强制添加忽略项。
- 推送前检查目标分支将收到的每个提交及其差异，确认提交历史中没有测试内容、`docs/plans/`、`build/` 或敏感数据。若误纳入提交，先处理待推送历史。
- CI 保留格式、Clippy、前端类型检查和构建。功能验证在本地运行，并在交付时记录验证结果。

## Windows 桌面操作

- 先读取已安装的 `computer-use:computer-use` 技能，按其 Initialize 在 `node_repl` 中导入 `@oai/sky`，再调用 `sky.list_windows()` 验证。
- `cua_repl` 的 “Native computer APIs are disabled” 仅描述该工具的能力。按各工具自己的权限及安全限制操作。
- 技能缺失、执行工具缺失或按技能恢复流程仍调用失败时，报告具体错误。禁止绕过权限、手动启动 helper 或改用自制 UI 自动化。
