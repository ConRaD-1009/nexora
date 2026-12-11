# AuthDock 应用登录

[返回文档目录](README.md)

AuthDock 为第三方应用提供 Nexora 账户登录。管理员负责注册和停用客户端、轮换机密客户端密钥及管理授权。普通成员只能在 AuthDock 工具页查看本人已授权的应用与范围，不可配置客户端或查看其他成员的授权。成员仍可从「个人账户」撤销本人授权。

## 接入 AuthDock

1. 在启用 AuthDock 的实例首次启动前，按[部署指南](deployment.md)设置固定的 `NEXORA_ORIGIN`，生产环境必须为 HTTPS。AuthDock 将它作为 Issuer 保存到数据库。初始化后可省略此变量，服务会读取已保存的 Issuer；如果显式设置成另一个地址，启动会被拒绝。仅本机开发允许 `http://localhost`。
2. 管理员在「AuthDock 应用登录」注册客户端。登记所有回调完整地址（包括路径、结尾斜杠与查询参数），请求须逐字符匹配。一些客户端库在兑换时会丢弃回调自带的查询参数，接入时优先选不带查询参数的地址。一个客户端的回调必须使用同一主机名，主体标识 `sub` 按回调主机配对且稳定。回调应使用 HTTPS，本机回环 HTTP 仅用于开发或本地应用。
3. 在应用中填写 Issuer、Client ID 和原样登记的回调地址。机密客户端用 `client_secret_basic`（推荐）或 `client_secret_post`；公开客户端用 `none`。应用密钥只在创建和轮换时显示。所有客户端都使用授权码流程和 PKCE S256。在请求中带上 `state` 与 `nonce` 并在客户端校验。
4. 获取 ID Token 后校验签名、Issuer、Audience、时效和请求中的 Nonce，再用 Bearer 访问令牌请求 UserInfo。其 `sub` 应与 ID Token 一致。请求 `openid profile` 可在 UserInfo 获得用户名，仅请求 `openid` 时返回主体标识。

## HTTPS 证书与签名密钥

接入 AuthDock 的应用不需要为 OIDC 另外上传证书。生产环境下，Nexora 的访问域名和第三方应用的 HTTPS 回调由各自的 HTTPS 服务或反向代理提供证书，可使用已有证书。Nexora 继续通过反向代理对外提供 HTTPS，不在数据库中托管代理私钥。

AuthDock 首次启动时自动生成实例级 RS256 签名密钥。签名私钥和生成用户标识的密钥由实例主密钥加密后存入 SQLite 或 MySQL，应用从 JWKS 获取公钥验证令牌。客户端密钥与 HTTPS 证书、令牌签名密钥是三种不同的凭据。

## OIDC 接口

| 接口 | 路径 |
| --- | --- |
| OIDC 发现 | `/.well-known/openid-configuration` |
| 签名公钥集 | `/oidc/jwks` |
| 浏览器授权 | `/oidc/authorize` |
| 授权码兑换（表单 POST） | `/oidc/token` |
| 用户信息（Bearer） | `/oidc/userinfo` |

## 授权与会话

交互式登录需在 Nexora 确认授权。从浏览器顶层导航使用 `prompt=none` 时，必须有 Nexora 会话及对应授权，否则在注册回调返回 `login_required` 或 `consent_required`。退出 Nexora 会立即使该会话关联的授权码和访问令牌失效，但不会退出第三方应用自己的会话或撤回已签发的 ID Token。轮换密钥会使该客户端已有的授权码和访问令牌失效。停用客户端或撤销授权后，相应授权码和令牌也会失效。

AuthDock 目前不提供刷新令牌、第三方单点退出、动态客户端注册或其他授权流程。部署时将上述端点、工作台和 `/oidc/interaction/` 一并代理到同一 Nexora 服务。不要在反向代理日志中记录 OIDC 查询字符串或请求凭据。
