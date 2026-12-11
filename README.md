# Nexora

Nexora 是一个自托管工具工作台。一个 Rust 服务提供 Web 控制台，SQLite 保存结构化数据，文件内容存放在服务数据目录。FileDock 是内置文件工具，Bark、HTTPS Webhook 和 SMTP 位于系统通知设置。AuthDock 为外部应用提供 Nexora 账户登录。

当前为 M2，提供一次性首装、账户及会话、FileDock 文件管理与公开分发、系统通知和 AuthDock OIDC 应用登录。Debian 安装与备份属于 M3。新版面向全新安装。旧版数据迁移、插件平台、MySQL 和产品内自动更新均超出首版范围。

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

| 环境变量 | 默认值 | 用途 |
| --- | --- | --- |
| `NEXORA_LISTEN_ADDR` | `127.0.0.1:3000` | HTTP 监听地址 |
| `NEXORA_ORIGIN` | `http://localhost:3000`（默认取监听端口） | 浏览器访问的规范 Origin，不带末尾斜杠。生产环境使用固定的 HTTPS 域名 |
| `NEXORA_DATA_DIR` | `build/data` | SQLite 文件所在目录，首次启动自动创建 |
| `NEXORA_WEB_DIR` | `build/web/dist` | 已构建的控制台静态文件 |

启动时，服务检查工作台产物并应用 SQLite 迁移。工作台产物缺失、端口不可用、数据目录不可写或数据库迁移失败时，进程以错误退出。相对路径以启动时的工作目录为准。

## 首次使用

1. 从本机服务数据目录读取 `setup-code`。打开工作台创建首位管理员。首装码 15 分钟有效，用后删除。若到期且尚未完成首装，重启服务即可生成新码。不要将该文件共享或写入日志。
2. 登录后在「个人账户」启用 TOTP、妥善离线保存一次性恢复码，并可注册通行密钥。通行密钥绑定浏览器访问的域名和 Origin。请用 `localhost` 本机开发地址或配置后的 HTTPS 域名访问，不要用 IP 地址替代。
3. 在「用户管理」邀请或重置成员时，通过私密渠道交付 24 小时有效的一次性代码。成员在登录页选「使用邀请或重置码」设置初始密码。停用和重置会撤销已有会话及通行密钥。成员没有管理 API 权限。
4. 在 FileDock 上传文件或目录，管理文件位置和名称。目录上传逐文件处理，并列出成功数量及失败项。浏览器的目录选择器不会返回纯空目录，可用「新建目录」补建。公开分发默认关闭，必须同时开启全局分发并发布单个文件。关闭全局开关或下架文件会阻止后续公开下载。重命名和移动不会改变公开链接。

## 接入 AuthDock

1. 在实例首次运行 M2 前设置固定的 `NEXORA_ORIGIN`，生产环境必须为 HTTPS。AuthDock 将它作为 Issuer 保存到数据库；后续用不同的 Origin 启动同一数据目录会被拒绝。仅本机开发允许 `http://localhost`。
2. 管理员在「AuthDock 应用登录」注册客户端。登记所有回调完整地址（包括路径、结尾斜杠与查询参数），请求须逐字符匹配。一些客户端库在兑换时会丢弃回调自带的查询参数，接入时优先选不带查询参数的地址。一个客户端的回调必须使用同一主机名，主体标识 `sub` 按回调主机配对且稳定。回调应使用 HTTPS，本机回环 HTTP 仅用于开发或本地应用。
3. 在应用中填写 Issuer、Client ID 和原样登记的回调地址。机密客户端用 `client_secret_basic`（推荐）或 `client_secret_post`；公开客户端用 `none`。应用密钥只在创建和轮换时显示。所有客户端都使用授权码流程和 PKCE S256。在请求中带上 `state` 与 `nonce` 并在客户端校验。
4. 获取 ID Token 后校验签名、Issuer、Audience、时效和请求中的 Nonce，再用 Bearer 访问令牌请求 UserInfo。其 `sub` 应与 ID Token 一致。请求 `openid profile` 可在 UserInfo 获得用户名，仅请求 `openid` 时返回主体标识。

| 接口 | 路径 |
| --- | --- |
| OIDC 发现 | `/.well-known/openid-configuration` |
| 签名公钥集 | `/oidc/jwks` |
| 浏览器授权 | `/oidc/authorize` |
| 授权码兑换（表单 POST） | `/oidc/token` |
| 用户信息（Bearer） | `/oidc/userinfo` |

交互式登录需在 Nexora 确认授权。从浏览器顶层导航使用 `prompt=none` 时，必须有 Nexora 会话及对应授权，否则在注册回调返回 `login_required` 或 `consent_required`。退出 Nexora 会立即使该会话关联的授权码和访问令牌失效，但不会退出第三方应用自己的会话或撤回已签发的 ID Token。轮换密钥会使该客户端已有的授权码和访问令牌失效。停用客户端或撤销授权后，相应授权码和令牌也会失效。

AuthDock 目前不提供刷新令牌、第三方单点退出、动态客户端注册或其他授权流程。部署时将上述端点、工作台和 `/oidc/interaction/` 一并代理到同一 Nexora 服务。不要在反向代理日志中记录 OIDC 查询字符串或请求凭据。

## 通知与运行配置

- Bark 填写完整 HTTPS `/push` 地址与设备密钥。
- Webhook 使用 HTTPS POST，可选 Bearer 令牌，不跟随重定向。系统只发送不含文件名、公开链接或用户信息的事件及提示。
- SMTP 端口 465 使用隐式 TLS，其他端口要求 STARTTLS，支持可选用户名和密码。HTTPS 与 SMTP 都验证服务证书，私有服务需由部署主机信任其 CA。
- 启用通道后可测试发送。文件上传成功和 AuthDock 交互式授权成功事件可分别订阅。静默授权、拒绝授权和其他失败不发通知，通知失败不阻断业务。队列单任务投递，失败自动退避重试，四次尝试后可在界面手动重试。待发送项可在进程重启后继续。若在外部已接收但本地尚未记账时中断，重启后可能重复发送。
- 管理端保持回环监听，实际部署通过 HTTPS 反向代理访问，并设置准确的 `NEXORA_ORIGIN`。上线前限制数据目录只允许服务用户访问。单个数据目录只允许运行一个实例。
- `NEXORA_DATA_DIR` 中的 SQLite、`objects/` 和 `instance.key` 必须一起保管。密钥丢失时，已加密的 TOTP、通知配置和 AuthDock 签名材料无法解密。恢复时保留同一 Issuer、数据库和实例密钥，原应用配置、JWKS 签名和用户标识才能延续。正式安装包和备份恢复流程留到 M3。

## 图标资源

页面图标、Apple Touch 图标和 Web App Manifest 位于 `web/public/icons/`。Vue 界面品牌图标与设计参考位于 `web/src/assets/brand/`。Manifest 仅声明外观及图标，不提供离线模式。

## 许可证

GNU GPL v3（GPL-3.0-only）。详见 [LICENSE](LICENSE)。
