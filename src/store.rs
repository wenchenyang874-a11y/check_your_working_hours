//! 本地数据：目录、令牌、每月缓存、节假日缓存。替代原来的浏览器 localStorage。

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

pub struct Session {
    pub token: String,
    pub job_num: String,
    pub name: String,
}

/// 正式版使用 `%LOCALAPPDATA%\工时工具`，调试版使用独立的 `工时工具-debug`。
pub fn home() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = data_home(&base, cfg!(debug_assertions));
    let _ = std::fs::create_dir_all(dir.join("data"));
    dir
}

fn data_home(base: &Path, debug: bool) -> PathBuf {
    base.join(if debug { "工时工具-debug" } else { "工时工具" })
}

pub fn log(home: &Path, msg: &str) {
    use std::io::Write;
    let path = home.join("app.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

// ==================== 登录令牌 ====================

pub fn save_session(home: &Path, token: &str, job_num: &str, name: &str) {
    let v = json!({"token": token, "jobNum": job_num, "name": name});
    let _ = std::fs::write(
        home.join("session.json"),
        serde_json::to_string_pretty(&v).unwrap_or_default(),
    );
}

pub fn load_session(home: &Path) -> Option<Session> {
    let text = std::fs::read_to_string(home.join("session.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let token = v.get("token").and_then(|x| x.as_str())?.trim().to_string();
    let job_num = v
        .get("jobNum")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if token.is_empty() {
        return None;
    }
    Some(Session {
        token: token.trim_start_matches("Bearer ").to_string(),
        job_num,
        name: v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
    })
}

pub fn clear_session(home: &Path) {
    let _ = std::fs::remove_file(home.join("session.json"));
}

// ==================== 每月数据 ====================

/// 一个月的数据：日期 -> {start,end,type,leaveHours,note,holiday,makeup}
pub fn load_month(home: &Path, year: u32, month: u32) -> Map<String, Value> {
    let path = home.join("data").join(format!("{year}-{month:02}.json"));
    let Ok(text) = std::fs::read_to_string(path) else {
        return Map::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return Map::new();
    };
    v.get("days")
        .and_then(|d| d.as_object())
        .cloned()
        .unwrap_or_default()
}

pub fn save_month(home: &Path, year: u32, month: u32, days: &Map<String, Value>) {
    let stamp = {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let rem = secs.rem_euclid(86400);
        format!(
            "上次同步 {:02}:{:02}",
            rem / 3600,
            (rem % 3600) / 60
        )
    };
    let payload = json!({
        "month": format!("{year}-{month:02}"),
        "days": days,
        "syncedAt": stamp
    });
    let path = home.join("data").join(format!("{year}-{month:02}.json"));
    let _ = std::fs::write(
        path,
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    );
}

pub fn last_sync(home: &Path, year: u32, month: u32) -> Option<String> {
    let path = home.join("data").join(format!("{year}-{month:02}.json"));
    let text = std::fs::read_to_string(path).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    v.get("syncedAt")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
}
// ==================== 上次登录的工号 ====================

/// 记住上次输入的工号，下次打开登录面板自动带出来
pub fn save_last_job(home: &Path, job: &str) {
    if job.trim().is_empty() {
        return;
    }
    let path = home.join("last-job.json");
    let _ = std::fs::write(
        path,
        serde_json::to_string_pretty(&json!({ "jobNum": job.trim() })).unwrap_or_default(),
    );
}

pub fn load_last_job(home: &Path) -> String {
    let path = home.join("last-job.json");
    if let Ok(text) = std::fs::read_to_string(path) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if let Some(j) = v.get("jobNum").and_then(|x| x.as_str()) {
                return j.to_string();
            }
        }
    }
    // 退回登录态里保存的工号
    load_session(home).map(|s| s.job_num).unwrap_or_default()
}

/// 读取日志最后 n 行，供详情弹窗展示
pub fn log_tail(home: &Path, n: usize) -> Vec<String> {
    let path = home.join("app.log");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(n);
    all[start..].iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 调试版与正式版使用不同数据目录() {
        let base = Path::new("base");
        assert_eq!(data_home(base, true), base.join("工时工具-debug"));
        assert_eq!(data_home(base, false), base.join("工时工具"));
        assert_ne!(data_home(base, true), data_home(base, false));
    }
}
