//! 节假日：从 holiday-cn 取国务院放假安排，按年缓存，标到当月每一天。

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};

use crate::store;

/// 一天的节假日标记：(日期, 节日名, 是否放假)
pub type Cal = Vec<(String, String, bool)>;

/// 取某一年的日历，7 天内用本地缓存
pub fn year_calendar(home: &Path, year: i32) -> Cal {
    let cache = home.join("data").join(format!("holidays-{year}.json"));

    if let Ok(meta) = std::fs::metadata(&cache) {
        if let Ok(modified) = meta.modified() {
            if modified.elapsed().map(|d| d.as_secs() < 7 * 86400).unwrap_or(false) {
                if let Ok(text) = std::fs::read_to_string(&cache) {
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        return parse(&v);
                    }
                }
            }
        }
    }

    for url in [
        format!("https://cdn.jsdelivr.net/gh/NateScarlet/holiday-cn@master/{year}.json"),
        format!("https://raw.githubusercontent.com/NateScarlet/holiday-cn/master/{year}.json"),
    ] {
        let mut cmd = std::process::Command::new("curl.exe");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let Ok(out) = cmd
            .args(["-sL", "--max-time", "20", "-H", "Accept: application/json", &url])
            .output()
        else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        if !text.contains("\"days\"") {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            let days = parse(&v);
            if !days.is_empty() {
                let _ = std::fs::write(&cache, serde_json::to_string_pretty(&v).unwrap_or_default());
                store::log(home, &format!("{year} 节假日：取到 {} 天", days.len()));
                return days;
            }
        }
    }

    if let Ok(text) = std::fs::read_to_string(&cache) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            store::log(home, &format!("{year} 节假日：联网失败，用本地缓存"));
            return parse(&v);
        }
    }
    store::log(home, &format!("{year} 节假日：没取到"));
    Vec::new()
}

fn parse(v: &Value) -> Cal {
    let mut out = Vec::new();
    if let Some(days) = v.get("days").and_then(|d| d.as_array()) {
        for d in days {
            let date = d.get("date").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let name = d.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let off = d.get("isOffDay").and_then(|x| x.as_bool()).unwrap_or(false);
            if date.len() == 10 {
                out.push((date, name, off));
            }
        }
    }
    out
}

/// "国庆节、中秋节" -> "国庆·中秋"
fn short_name(name: &str) -> String {
    let parts: Vec<String> = name
        .split('、')
        .map(|p| {
            let p = p.trim();
            let n = p.chars().count();
            if n > 2 && p.ends_with('节') {
                p.chars().take(n - 1).collect()
            } else {
                p.to_string()
            }
        })
        .filter(|p| !p.is_empty())
        .collect();
    parts.join("·")
}

/// 把节假日标到当月数据上：放假写节日名，调休上班写「调休上班·节日」
pub fn apply_month(days: &mut Map<String, Value>, year: i32, month: i32, cal: &[(String, String, bool)]) {
    let target = format!("{year}-{month:02}");
    for (date, name, off) in cal {
        if &date[..7] != target {
            continue;
        }
        let Ok(day) = date[8..10].parse::<u32>() else {
            continue;
        };
        let short = short_name(name);
        let entry = days
            .entry(day.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let Some(obj) = entry.as_object_mut() else {
            continue;
        };
        // 放假的日子：有打卡就保留「休息日上班」的说明，否则写节日名
        if *off {
            obj.insert("holiday".into(), Value::String(short.clone()));
            if obj.get("note").is_none() {
                obj.insert("note".into(), Value::String(short));
            }
        } else {
            obj.insert("makeup".into(), Value::Bool(true));
            obj.insert("holiday".into(), Value::String(short.clone()));
            obj.insert(
                "note".into(),
                Value::String(format!("调休上班·{short}")),
            );
        }
    }
}

/// 节假日缓存地图，避免一次范围同步里重复读文件
pub struct CalendarCache {
    years: BTreeMap<i32, Cal>,
}

impl CalendarCache {
    pub fn new() -> Self {
        Self {
            years: BTreeMap::new(),
        }
    }

    pub fn get(&mut self, home: &Path, year: i32) -> &Cal {
        self.years
            .entry(year)
            .or_insert_with(|| year_calendar(home, year))
    }
}