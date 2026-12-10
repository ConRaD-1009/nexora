# Nexora

Nexora 是一个自托管工具工作台。一个 Rust 服务提供 Web 控制台，SQLite 保存结构化数据，文件内容存放在服务数据目录。FileDock 和 AuthDock 将作为内置工具随整机版本发行，Bark、HTTPS Webhook 和 SMTP 将纳入系统通知设置。

当前为 M0，提供工作台、服务版本、健康接口和 SQLite 初始化。首版后续将加入账号与权限、FileDock 文件管理与公开分发、AuthDock 标准 OIDC 应用登录、系统通知以及 Debian 安装与备份。新版面向全新安装。旧版数据迁移、插件平台、MySQL 和产品内自动更新均超出首版范围。

## 本地构建与启动

准备 `.node-version` 指定的 Node.js（使用自带的 npm）、`rust-toolchain.toml` 指定的 Rust，以及 C 编译器和链接器。项目专用的工具包下载到 `build/downloads/`，便携程序解压到 `build/tools/` 再加入当前会话的 `PATH`。

在项目根目录执行。下面的命令使用 Linux x64 和 Windows x64 的便携 Node.js 目录。Windows 示例使用解压至 `build/tools/winlibs/` 的 MinGW-w64 GCC 及 Rust GNU 主机。使用 MSVC 主机时，在 Visual Studio 开发者 PowerShell 中运行并省略 MinGW-w64 路径。

**Linux**

```bash
export CARGO_HOME="$PWD/build/cargo"
export RUSTUP_HOME="$PWD/build/rustup"
export PATH="$PWD/build/tools/node-v$(cat .node-version)-linux-x64/bin:$CARGO_HOME/bin:$PATH"
node scripts/web.mjs
cargo run --locked
```

**Windows**

```powershell
$env:CARGO_HOME = Join-Path $PWD 'build/cargo'
$env:RUSTUP_HOME = Join-Path $PWD 'build/rustup'
$nodeVersion = (Get-Content -Raw -LiteralPath '.node-version').Trim()
$nodeDir = Join-Path $PWD "build/tools/node-v$nodeVersion-win-x64"
$mingwBin = Join-Path $PWD 'build/tools/winlibs/mingw64/bin'
$env:Path = "$nodeDir;$mingwBin;$env:CARGO_HOME\bin;$env:Path"
node scripts/web.mjs
cargo run --locked
```

首次准备 Rust 时，先设置上述环境变量，再从 `build/downloads/` 运行 rustup 安装器，使用 `--no-modify-path`。Windows GNU 安装另外指定 `--default-host x86_64-pc-windows-gnu`。Cargo 与 npm 使用已跟踪的锁文件，依赖、缓存和构建结果留在 `build/`。

打开 `http://127.0.0.1:3000/` 查看工作台。`GET /api/health` 返回服务版本和就绪状态。服务在数据库不可用时返回 HTTP 503。开发时使用 Ctrl+C 退出，服务将在请求结束后关闭数据库连接。

| 环境变量 | 默认值 | 用途 |
| --- | --- | --- |
| `NEXORA_LISTEN_ADDR` | `127.0.0.1:3000` | HTTP 监听地址 |
| `NEXORA_DATA_DIR` | `build/data` | SQLite 文件所在目录，首次启动自动创建 |
| `NEXORA_WEB_DIR` | `build/web/dist` | 已构建的控制台静态文件 |

启动时，服务检查工作台产物并应用 SQLite 迁移。工作台产物缺失、端口不可用、数据目录不可写或数据库迁移失败时，进程以错误退出。相对路径以启动时的工作目录为准。

## 许可证

GNU GPL v3（GPL-3.0-only）。详见 [LICENSE](LICENSE)。
