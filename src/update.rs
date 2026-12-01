//! 自更新：查 GitHub Releases，下载安装包。
//!
//! 只依赖系统 curl。版本比较只看 `major.minor.patch`，标签的 `v` 前缀忽略。

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const REPO: &str = "wenchenyang874-a11y/check_your_working_hours";
pub const REPO_PAGE: &str = "https://github.com/wenchenyang874-a11y/check_your_working_hours";
/// 发布时上传的安装包文件名
pub const ASSET_NAME: &str = "cywh-install.exe";

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub size: u64,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// 解析 `1.2.3` / `v1.2.3`，缺的位按 0 补
pub fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let s = raw.trim();
    let s = s.strip_prefix('v').or_else(|| s.strip_prefix('V')).unwrap_or(s);
    let mut parts = s.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// 查最新 Release；有新版返回 Some，已是最新返回 None
pub fn fetch_latest() -> Result<Option<UpdateInfo>, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time",
        "25",
        "--http1.1",
        "--ssl-no-revoke",
        "-H",
        "Accept: application/vnd.github+json",
        "-A",
        "gongshi-updater",
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
    ])
    .stdin(Stdio::null())
    .stderr(Stdio::piped())
    .stdout(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    // GitHub 偶尔握手失败，重试三次，间隔递增
    let mut last_err = String::new();
    for attempt in 0..3 {
        let output = cmd.output().map_err(|e| format!("调用 curl 失败：{e}"))?;
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout).to_string();
            return parse_release(&text, current_version());
        }
        last_err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(800 * (attempt as u64 + 1)));
        }
    }
    Err(format!("检查更新失败：{last_err}"))
}

fn parse_release(json: &str, current: &str) -> Result<Option<UpdateInfo>, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| format!("更新信息解析失败：{e}"))?;

    if root.get("message").and_then(|v| v.as_str()).is_some() {
        return Err("版本库暂时查不到最新发布".into());
    }

    let tag = root
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if tag.is_empty() {
        return Err("没有拿到版本号".into());
    }
    if !is_newer(&tag, current) {
        return Ok(None);
    }

    let notes = root
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let assets = root
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let pick = |wanted: &str| -> Option<&Value> {
        assets.iter().find(|a| {
            a.get("name")
                .and_then(|n| n.as_str())
                .map(|n| n.eq_ignore_ascii_case(wanted))
                .unwrap_or(false)
        })
    };

    let asset = pick(ASSET_NAME).or_else(|| {
        assets.iter().find(|a| {
            a.get("name")
                .and_then(|n| n.as_str())
                .map(|n| n.ends_with(".zip"))
                .unwrap_or(false)
        })
    });

    let Some(asset) = asset else {
        return Err("这个版本没有可下载的安装包".into());
    };

    let url = asset
        .get("browser_download_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if url.is_empty() {
        return Err("安装包下载地址为空".into());
    }
    let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);

    Ok(Some(UpdateInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        notes,
        url,
        size,
    }))
}

/// 下载安装包到 dest，边下边回调已下载字节数；cancel 置位时中止并删掉半截文件
pub fn download(
    url: &str,
    dest: &Path,
    cancel: Arc<AtomicBool>,
    on_progress: impl Fn(u64),
) -> Result<(), String> {
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut cmd = Command::new("curl");
    cmd.args([
        "-sSL",
        "--fail",
        "--max-time",
        "1800",
        "--http1.1",
        "--ssl-no-revoke",
        "-A",
        "gongshi-updater",
        "-o",
        &dest.display().to_string(),
        url,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd.spawn().map_err(|e| format!("启动下载失败：{e}"))?;

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(dest);
            return Err("已取消下载".into());
        }
        if let Ok(meta) = std::fs::metadata(dest) {
            on_progress(meta.len());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    if let Ok(meta) = std::fs::metadata(dest) {
                        on_progress(meta.len());
                        if meta.len() == 0 {
                            let _ = std::fs::remove_file(dest);
                            return Err("下载到的文件是空的".into());
                        }
                    }
                    return Ok(());
                }
                let _ = std::fs::remove_file(dest);
                return Err("下载失败，请检查网络".into());
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(120)),
            Err(e) => {
                let _ = std::fs::remove_file(dest);
                return Err(format!("下载中断：{e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 版本比较() {
        assert!(is_newer("v2.1.0", "2.0.2"));
        assert!(is_newer("2.0.10", "2.0.9"));
        assert!(!is_newer("2.0.2", "2.0.2"));
        assert!(!is_newer("v1.9.9", "2.0.0"));
        assert!(is_newer("3", "2.9.9"));
    }

    #[test]
    fn 解析版本号() {
        assert_eq!(parse_version("v2.1.0"), Some((2, 1, 0)));
        assert_eq!(parse_version("2"), Some((2, 0, 0)));
        assert_eq!(parse_version(" 2.1 "), Some((2, 1, 0)));
        assert_eq!(parse_version("abc"), None);
    }

    #[test]
    fn 解析发布信息() {
        let json = r#"{
            "tag_name": "v2.9.0",
            "body": "更新说明",
            "assets": [
                {"name": "工时工具-v2.9.0.zip", "browser_download_url": "https://x/a.zip", "size": 10},
                {"name": "cywh-install.exe", "browser_download_url": "https://x/cywh-install.exe", "size": 12345}
            ]
        }"#;
        let info = parse_release(json, "2.1.0").unwrap().unwrap();
        assert_eq!(info.version, "2.9.0");
        assert_eq!(info.url, "https://x/cywh-install.exe");
        assert_eq!(info.size, 12345);
        assert_eq!(info.notes, "更新说明");
    }

    #[test]
    fn 已是最新时返回空() {
        let json = r#"{"tag_name":"v2.1.0","body":"","assets":[]}"#;
        assert!(parse_release(json, "2.1.0").unwrap().is_none());
    }

    #[test]
    fn 没有安装包时报错() {
        let json = r#"{"tag_name":"v9.0.0","body":"","assets":[]}"#;
        assert!(parse_release(json, "2.1.0").is_err());
    }
}
