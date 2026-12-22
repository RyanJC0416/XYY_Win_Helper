use crate::config::{APP_VERSION, DEFAULT_RELEASE_ASSET};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseInfo {
    pub version: String,
    pub html_url: String,
    pub download_url: Option<String>,
    pub asset_name: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: Option<String>,
    html_url: Option<String>,
    message: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub fn is_version_greater(candidate: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .split('.')
            .map(|part| {
                part.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u32>()
                    .unwrap_or(0)
            })
            .collect()
    };
    let a = parse(candidate);
    let b = parse(current);
    let n = a.len().max(b.len());
    for i in 0..n {
        let va = *a.get(i).unwrap_or(&0);
        let vb = *b.get(i).unwrap_or(&0);
        if va != vb {
            return va > vb;
        }
    }
    false
}

pub fn check_latest_release(repo: &str, token: &str) -> Result<Option<ReleaseInfo>, String> {
    let repo = repo.trim();
    if repo.is_empty() {
        return Err("未配置 GitHub 仓库".into());
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .build();

    let call = |use_token: bool| -> Result<GhRelease, String> {
        let mut req = agent
            .get(&url)
            .set("Accept", "application/vnd.github+json")
            .set("User-Agent", "XYY_Win_Helper");
        if use_token && !token.trim().is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", token.trim()));
        }
        let resp = req.call().map_err(|e| format!("请求 GitHub Releases 失败: {e}"))?;
        resp.into_json::<GhRelease>()
            .map_err(|e| format!("解析 Release JSON 失败: {e}"))
    };

    let rel = match call(false) {
        Ok(r) => r,
        Err(first_err) if !token.trim().is_empty() => call(true).map_err(|_| first_err)?,
        Err(e) => return Err(e),
    };

    if let Some(msg) = rel.message {
        return Err(format!("GitHub API 返回异常: {msg}"));
    }

    let tag = rel.tag_name.unwrap_or_default();
    let ver = tag.trim_start_matches(['v', 'V']).to_string();
    if ver.is_empty() || !is_version_greater(&ver, APP_VERSION) {
        return Ok(None);
    }

    let asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(DEFAULT_RELEASE_ASSET) || a.name.ends_with(".zip"));

    Ok(Some(ReleaseInfo {
        version: ver,
        html_url: rel
            .html_url
            .unwrap_or_else(|| format!("https://github.com/{repo}/releases")),
        download_url: asset.map(|a| a.browser_download_url.clone()),
        asset_name: asset
            .map(|a| a.name.clone())
            .unwrap_or_else(|| DEFAULT_RELEASE_ASSET.to_string()),
    }))
}

pub fn download_release_zip(url: &str, filename: &str) -> Result<PathBuf, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(120))
        .build();
    let dest = std::env::temp_dir().join(filename);
    let resp = agent
        .get(url)
        .set("User-Agent", "XYY_Win_Helper")
        .call()
        .map_err(|e| format!("下载更新包失败: {e}"))?;

    let mut bytes = Vec::new();
    resp.into_reader()
        .take(512 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("读取更新包失败: {e}"))?;

    if bytes.len() < 1000 {
        return Err("下载到的文件过小，可能已损坏".into());
    }
    fs::write(&dest, &bytes).map_err(|e| format!("保存更新包失败: {e}"))?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_version_greater("v0.2.0", "0.1.0"));
        assert!(is_version_greater("2.18.13", "2.18.9"));
        assert!(!is_version_greater("0.1.0", "0.1.0"));
        assert!(!is_version_greater("0.1.0", "0.2.0"));
    }
}
