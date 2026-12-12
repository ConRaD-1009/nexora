# 安装包发布公钥

仓库发行公钥位于 [`key/nexora-release.asc`](../../../key/nexora-release.asc)。此目录中的 `nexora-release.asc` 若存在，会优先用于打包。可用 `NEXORA_RELEASE_PUBLIC_KEY` 显式指定公钥路径。不要将 GPG 私钥、私钥备份或撤销证书放进此目录。

打包时，公开证书会转换为包内的可信公钥环。对软件包签名的私钥由 `NEXORA_SIGNING_KEY` 独立指定，轮换过渡包可以由旧密钥签名并内置新公钥。具体步骤见[发布签名与密钥轮换](../../../docs/upgrade.md#发布签名与密钥轮换)。
