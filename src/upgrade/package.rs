use super::version;
use crate::api::*;
use axum::{body::HttpBody, http::StatusCode};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncWriteExt, process::Command};

const INBOX: &str = "/var/lib/nexora-workbench/upgrade-inbox";
const RESULT: &str = "/var/lib/nexora-upgrade/result.json";
const KEYRING: &str = "/etc/nexora-upgrade/trustedkeys.gpg";
const MAX_PACKAGE: usize = 128 * 1024 * 1024;
pub const MAX_SIGNATURE: usize = 4096;

fn command(path: &str) -> Command {
    let mut cmd = Command::new(path);
    cmd.env("LC_ALL", "C")
        .stderr(Stdio::null())
        .kill_on_drop(true);
    cmd
}

pub async fn installed() -> Option<String> {
    if std::env::current_exe().ok()?.as_path() != Path::new("/usr/lib/nexora-workbench/nexora") {
        return None;
    }
    let output = command("/usr/bin/dpkg-query")
        .args([
            "-W",
            "-f=${db:Status-Status}\n${Version}",
            "nexora-workbench",
        ])
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&output.stdout).ok()?;
    let v = text.strip_prefix("installed\n")?;
    version(v)?;
    Some(v.to_owned())
}

pub async fn available(installed: &str) -> bool {
    let running = env!("CARGO_PKG_VERSION");
    (installed == running
        || installed
            .strip_prefix(running)
            .is_some_and(|rest| rest.starts_with('-')))
        && tokio::fs::File::open(KEYRING).await.is_ok()
        && Path::new("/usr/bin/sqv").is_file()
        && Path::new("/usr/lib/systemd/system/nexora-upgrade.path").is_file()
        && Path::new("/run/systemd/system").is_dir()
}

pub fn pending() -> bool {
    Path::new(INBOX).join("request").exists()
}

pub async fn result() -> Option<serde_json::Value> {
    let data = tokio::fs::read(RESULT).await.ok()?;
    serde_json::from_slice(&data).ok()
}

pub struct Upload {
    folder: PathBuf,
    submitted: bool,
}

impl Upload {
    pub async fn new() -> Result<Self> {
        if pending() {
            return Err(Error(StatusCode::CONFLICT, "已有升级正在等待安装或执行"));
        }
        let folder = PathBuf::from(INBOX);
        tokio::fs::create_dir_all(&folder).await?;
        // Only one operation holds the upgrade lock. Replace incomplete uploads
        // that may be left by abrupt service shutdown before the request marker.
        for name in ["package.deb", "package.sig"] {
            let file = folder.join(name);
            match tokio::fs::remove_file(file).await {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
        }
        Ok(Self {
            folder,
            submitted: false,
        })
    }

    pub async fn local(&self, signature: &[u8], body: axum::body::Body) -> Result<()> {
        if signature.is_empty() || signature.len() > MAX_SIGNATURE {
            return Err(bad("签名文件为空或超过 4 KiB"));
        }
        tokio::fs::write(self.folder.join("package.sig"), signature).await?;
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.folder.join("package.deb"))
            .await?;
        tokio::time::timeout(Duration::from_secs(300), async {
            let mut size = 0;
            let mut body = std::pin::pin!(body);
            while let Some(frame) = std::future::poll_fn(|cx| body.as_mut().poll_frame(cx)).await {
                let frame = frame.map_err(|_| bad("安装包上传已中断"))?;
                if let Ok(bytes) = frame.into_data() {
                    size += bytes.len();
                    check_size(size, MAX_PACKAGE)?;
                    file.write_all(&bytes).await?;
                }
            }
            file.sync_all().await?;
            Ok(())
        })
        .await
        .map_err(|_| Error(StatusCode::REQUEST_TIMEOUT, "安装包上传超时"))?
    }

    pub async fn remote(&self, name: &str, mut response: reqwest::Response) -> Result<()> {
        let max = if name == "package.sig" {
            MAX_SIGNATURE
        } else {
            MAX_PACKAGE
        };
        if response.content_length().is_some_and(|n| n > max as u64) {
            return Err(Error(StatusCode::PAYLOAD_TOO_LARGE, "发布附件超过大小上限"));
        }
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.folder.join(name))
            .await?;
        let mut size = 0;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| bad("无法读取发布附件"))?
        {
            size += chunk.len();
            check_size(size, max)?;
            file.write_all(&chunk).await?;
        }
        file.sync_all().await?;
        Ok(())
    }

    pub async fn queue(mut self, installed: &str, expected: Option<&str>) -> Result<String> {
        let signature = self.folder.join("package.sig");
        let deb = self.folder.join("package.deb");
        let verified = command("/usr/bin/sqv")
            .args(["--keyring", KEYRING, "--signature-file"])
            .arg(signature)
            .arg(&deb)
            .stdout(Stdio::null())
            .status()
            .await?;
        if !verified.success() {
            return Err(bad(
                "安装包签名验证失败，请使用可信发布者的原始安装包与签名",
            ));
        }
        let info = command("/usr/bin/dpkg-deb")
            .arg("-f")
            .arg(&deb)
            .args(["Package", "Version", "Architecture"])
            .output()
            .await?;
        let fields = String::from_utf8_lossy(&info.stdout);
        let field = |prefix: &str| fields.lines().find_map(|line| line.strip_prefix(prefix));
        if !info.status.success()
            || field("Package: ") != Some("nexora-workbench")
            || field("Architecture: ") != Some("amd64")
        {
            return Err(bad("请选择 Nexora Workbench 的 Debian amd64 安装包"));
        }
        let candidate = field("Version: ")
            .and_then(|s| version(s).map(|v| (s, v)))
            .ok_or_else(|| bad("安装包版本格式无效"))?;
        if expected.is_some_and(|wanted| candidate.0 != wanted) {
            return Err(bad("安装包本身的版本与发布附件名称不一致"));
        }
        if version(installed).is_none_or(|current| candidate.1 <= current) {
            return Err(bad("只能安装高于当前已安装版本的安装包"));
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.folder.join("request"))?;
        self.submitted = true;
        Ok(candidate.0.to_owned())
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        if !self.submitted {
            for name in ["package.deb", "package.sig"] {
                let _ = std::fs::remove_file(self.folder.join(name));
            }
        }
    }
}

fn check_size(size: usize, max: usize) -> Result<()> {
    if size > max {
        return Err(Error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "安装包或签名超过大小上限",
        ));
    }
    Ok(())
}
