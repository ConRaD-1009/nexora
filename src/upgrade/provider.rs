//! 读取 GitHub 与 Gitea 的发布和附件，限制仓库凭据的发送范围。

use super::{Stored, package::Upload, version};
use crate::api::*;
use reqwest::{Client, Response, StatusCode, header};
use serde::Deserialize;
use std::time::Duration;
use url::Url;

/// 规范化受信任的 HTTPS 基址，保留实例子路径以便拼接 API 地址。
pub(super) fn gitea_base(value: &str) -> Option<Url> {
    if value.len() > 2048 {
        return None;
    }
    let mut base = Url::parse(value).ok()?;
    if !valid_https(&base) || base.query().is_some() {
        return None;
    }
    base.path_segments_mut().ok()?.pop_if_empty().push("");
    Some(base)
}

/// 关闭客户端自动重定向，附件改址由下载逻辑单独检查。
pub fn client() -> std::result::Result<Client, reqwest::Error> {
    Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Nexora-Workbench-Updater")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .build()
}

fn valid_https(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}

pub struct Repository {
    github: bool,
    base: Url,
    api: Url,
    credential: Option<String>,
    client: Client,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Clone, Deserialize)]
struct Asset {
    id: i64,
    name: String,
    browser_download_url: String,
}

pub struct Candidate {
    pub version: String,
    deb: Asset,
    sig: Asset,
}

impl Repository {
    pub fn new(a: &App, stored: &Stored) -> Result<Self> {
        let github = stored.provider == "github";
        let base = if github {
            Url::parse("https://api.github.com/").map_err(|_| internal())?
        } else {
            a.gitea_base
                .clone()
                .ok_or_else(|| bad("主机尚未配置可信 Gitea 地址"))?
        };
        let api = base
            .join(if github { "repos/" } else { "api/v1/repos/" })
            .and_then(|url| url.join(&format!("{}/{}/releases", stored.owner, stored.repository)))
            .map_err(|_| internal())?;
        let credential = stored
            .credential
            .as_ref()
            .map(|secret| {
                let context = super::token_context(
                    &stored.provider,
                    &stored.owner,
                    &stored.repository,
                    a.gitea_base.as_ref(),
                );
                let bytes = crate::secrets::open(&a.key, &context, secret)
                    .map_err(|_| bad("无法读取此仓库的令牌，请重新输入并保存"))?;
                String::from_utf8(bytes).map_err(|_| internal())
            })
            .transpose()?;
        Ok(Self {
            github,
            base,
            api,
            credential,
            client: client().map_err(|_| internal())?,
        })
    }

    fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.credential {
            Some(secret) if self.github => req.bearer_auth(secret),
            Some(secret) => req.header(header::AUTHORIZATION, format!("token {secret}")),
            None => req,
        }
    }

    /// 只考虑有配套签名的稳定发布附件，选择比已安装包更高的最大版本。
    pub async fn newest(&self, installed: &str) -> Result<Option<Candidate>> {
        let current = version(installed).ok_or_else(internal)?;
        let mut api = self.api.clone();
        if self.github {
            api.query_pairs_mut().append_pair("per_page", "30");
        } else {
            api.query_pairs_mut().append_pair("limit", "30");
        }
        let mut response = self
            .auth(
                self.client
                    .get(api)
                    .header(header::ACCEPT, "application/json"),
            )
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| bad("无法连接发布仓库"))?;
        if response.status() == StatusCode::NOT_FOUND
            || response.status() == StatusCode::UNAUTHORIZED
            || response.status() == StatusCode::FORBIDDEN
        {
            return Err(bad("仓库不可访问，请检查名称、令牌和读取发布的权限"));
        }
        if !response.status().is_success() {
            return Err(bad("仓库未能返回发布信息"));
        }
        let mut metadata = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| bad("无法读取发布信息"))?
        {
            if metadata.len() + chunk.len() > 8 * 1024 * 1024 {
                return Err(bad("仓库发布列表过大"));
            }
            metadata.extend_from_slice(&chunk);
        }
        let releases: Vec<Release> =
            serde_json::from_slice(&metadata).map_err(|_| bad("仓库发布信息格式无效"))?;
        let mut newest = None;
        for release in releases.into_iter().filter(|r| !r.draft && !r.prerelease) {
            let tag = release
                .tag_name
                .strip_prefix('v')
                .unwrap_or(&release.tag_name);
            if tag.contains('-') || version(tag).is_none() {
                continue;
            }
            for deb in &release.assets {
                let Some(number) = deb
                    .name
                    .strip_prefix("nexora-workbench_")
                    .and_then(|name| name.strip_suffix("_amd64.deb"))
                else {
                    continue;
                };
                let Some(ordinal) = version(number) else {
                    continue;
                };
                if number.split('-').next() != Some(tag)
                    || ordinal <= current
                    || newest
                        .as_ref()
                        .is_some_and(|(latest, _)| &ordinal <= latest)
                {
                    continue;
                }
                let sig = format!("{}.asc", deb.name);
                if let Some(sig) = release.assets.iter().find(|item| item.name == sig) {
                    newest = Some((
                        ordinal,
                        Candidate {
                            version: number.to_owned(),
                            deb: deb.clone(),
                            sig: sig.clone(),
                        },
                    ));
                }
            }
        }
        Ok(newest.map(|(_, candidate)| candidate))
    }

    /// 下载签名与安装包，并通过和手动上传相同的验证流程提交。
    pub async fn stage(&self, installed: &str, candidate: &Candidate) -> Result<String> {
        let upload = Upload::new().await?;
        upload
            .remote("package.sig", self.download(&candidate.sig).await?)
            .await?;
        upload
            .remote("package.deb", self.download(&candidate.deb).await?)
            .await?;
        upload.queue(installed, Some(&candidate.version)).await
    }

    async fn download(&self, asset: &Asset) -> Result<Response> {
        let mut url = if self.github {
            if asset.id <= 0 {
                return Err(bad("发布附件编号无效"));
            }
            Url::parse(&format!("{}/assets/{}", self.api, asset.id)).map_err(|_| internal())?
        } else {
            Url::parse(&asset.browser_download_url).map_err(|_| bad("发布附件下载地址无效"))?
        };
        // Gitea 的网页下载接口通过 Basic 认证接收个人访问令牌，仅向管理员配置的来源发送。
        if !valid_https(&url) || url.origin() != self.base.origin() {
            return Err(bad("发布附件不在可信仓库地址"));
        }
        // 允许受信任的 GitHub CDN 接管下载，但跨来源请求不携带仓库认证头。
        for _ in 0..4 {
            let request = self
                .client
                .get(url.clone())
                .header(header::ACCEPT, "application/octet-stream");
            let response = if url.origin() == self.base.origin() {
                if self.github {
                    self.auth(request)
                } else if let Some(token) = &self.credential {
                    request.basic_auth(token, Some("x-oauth-basic"))
                } else {
                    request
                }
            } else {
                request
            }
            .send()
            .await
            .map_err(|_| bad("无法下载发布附件"))?;
            if response.status().is_success() {
                return Ok(response);
            }
            if response.status().is_redirection() {
                let next = response
                    .headers()
                    .get(header::LOCATION)
                    .and_then(|h| h.to_str().ok())
                    .and_then(|location| url.join(location).ok())
                    .ok_or_else(|| bad("发布附件重定向地址无效"))?;
                let github_cdn = self.github
                    && next.port_or_known_default() == Some(443)
                    && matches!(
                        next.host_str(),
                        Some(
                            "release-assets.githubusercontent.com"
                                | "objects.githubusercontent.com"
                                | "github-releases.githubusercontent.com"
                        )
                    );
                if valid_https(&next) && (next.origin() == self.base.origin() || github_cdn) {
                    url = next;
                    continue;
                }
                return Err(bad("发布附件被重定向到未受信任的下载地址"));
            }
            return Err(bad("无法下载发布附件，请检查仓库读取权限"));
        }
        Err(bad("发布附件重定向次数过多"))
    }
}
