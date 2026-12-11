# 构建、启动与部署

[返回文档目录](README.md)

## 本地构建与启动

准备 `.node-version` 指定的 Node.js（使用自带的 npm）、`rust-toolchain.toml` 指定的 Rust，以及 C 编译器、链接器与 OpenSSL 开发库（Debian/Ubuntu 为 `pkg-config` 和 `libssl-dev`）。Windows 需准备与 Rust 目标架构匹配的 OpenSSL 开发库。项目专用的工具包下载到 `build/downloads/`，便携程序解压到 `build/tools/` 再加入当前会话的 `PATH`。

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

打开 `http://localhost:3000/` 查看工作台。`GET /api/health` 返回服务版本和就绪状态。服务在数据库不可用时返回 HTTP 503。开发时使用 Ctrl+C 退出，服务将在请求结束后关闭数据库连接。

## 环境变量

| 环境变量 | 默认值 | 用途 |
| --- | --- | --- |
| `NEXORA_LISTEN_ADDR` | `127.0.0.1:3000` | HTTP 监听地址 |
| `NEXORA_ORIGIN` | 已保存的 Issuer；首次启动时默认使用 `http://localhost` 和监听端口 | 浏览器访问的规范 Origin，不带末尾斜杠。首次生产启动前设置固定的 HTTPS 域名 |
| `NEXORA_DATA_DIR` | `build/data` | 本地数据目录，存放文件内容和实例密钥。使用 SQLite 时也存放数据库 |
| `NEXORA_DATABASE_URL` | 不设置时使用 SQLite | 可选的 [MySQL 连接 URL](storage.md)，必须指定数据库名 |
| `NEXORA_WEB_DIR` | `build/web/dist` | 已构建的控制台静态文件 |
| `NEXORA_UPDATE_GITEA_BASE` | 已保存的 Gitea 地址；初次未配置时不可用 | 主机首次授权受信任的 Gitea HTTPS 地址，后续可省略；显式设为空值可撤销 |

启动时，服务检查工作台产物并应用所选数据库的迁移。工作台产物缺失、端口不可用、数据目录不可写或数据库迁移失败时，进程以错误退出。相对路径以启动时的工作目录为准。

启动后，按[首次设置指南](accounts.md)创建首位管理员。

## 生产环境

- 保持管理端监听回环地址，通过 HTTPS 反向代理提供访问，并在第一次启动前将 `NEXORA_ORIGIN` 设为固定的外部访问地址。AuthDock 对 Origin 的约束见[接入文档](authdock.md)。
- 数据库连接串、监听地址和本地路径仍是主机部署配置。反向代理的 HTTPS 私钥、实例主密钥与升级签名信任公钥也不存入应用数据库。
- 数据目录应只允许服务用户访问。单个数据目录只允许运行一个 Nexora 实例。
- 备份应同时保留数据库、本地文件和实例密钥。SQLite 与 MySQL 的文件清单见[存储与备份](storage.md)。

## Debian 安装包

在 Debian 13 amd64 上也可以使用发行安装包和 systemd 服务。参见 [Debian 部署与软件升级](upgrade.md)。
