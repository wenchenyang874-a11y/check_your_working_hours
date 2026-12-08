//! 云创 HR 接口调用：验证码、登录、考勤、假勤。全部走 curl，不启动浏览器。

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::md5::md5_hex;
use crate::store;

const ORIGIN: &str = "https://yunchuang.talkweb.com.cn";
const SECRET: &str = "dd05f1c54d63749eda95f9fa6d49v442a";

/// 复现前端 X-Sign：参数按 key 升序序列化后拼密钥取 MD5 大写
fn sign(params: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = params.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    let mut obj = String::from("{");
    for (i, (k, v)) in sorted.iter().enumerate() {
        if i > 0 {
            obj.push(',');
        }
        obj.push_str(&json!(k).to_string());
        obj.push(':');
        obj.push_str(&json!(v).to_string());
    }
    obj.push('}');
    obj.push_str(SECRET);
    md5_hex(obj.as_bytes())
}

fn now_ts() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);

    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}{h:02}{mi:02}{s:02}")
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn quiet(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
}

fn curl_get(url: &str, timeout: u32) -> Result<String, String> {
    let mut cmd = std::process::Command::new("curl.exe");
    quiet(&mut cmd);
    let out = cmd
        .args([
            "-sS",
            "--http1.1",
            "--ssl-no-revoke",
            "--max-time",
            &timeout.to_string(),
            "-H",
            "Accept: application/json, text/plain, */*",
            url,
        ])
        .output()
        .map_err(|e| format!("调用 curl 失败：{e}"))?;
    if !out.status.success() {
        return Err(format!("curl 退出码 {:?}", out.status.code()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// 网络瞬断时重试几次再报错
fn get_with_auth(
    path: &str,
    params: &[(String, String)],
    token: &str,
    timeout: u32,
) -> Result<String, String> {
    let mut last = String::new();
    for attempt in 0..3 {
        match get_with_auth_once(path, params, token, timeout) {
            Ok(text) if !text.trim().is_empty() => return Ok(text),
            Ok(_) => last = "返回空内容".to_string(),
            // 登录态失效直接返回，重试没有意义
            Err(e) if e == "NEED_LOGIN" => return Err(e),
            Err(e) => last = e,
        }
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(700 * (attempt + 1) as u64));
        }
    }
    Err(last)
}

fn get_with_auth_once(
    path: &str,
    params: &[(String, String)],
    token: &str,
    timeout: u32,
) -> Result<String, String> {
    let signature = sign(params);

    let mut query = String::new();
    for (i, (k, v)) in params.iter().enumerate() {
        if i > 0 {
            query.push('&');
        }
        query.push_str(k);
        query.push('=');
        query.push_str(&url_encode(v));
    }

    let url = format!("{ORIGIN}{path}?{query}");
    let mut cmd = std::process::Command::new("curl.exe");
    quiet(&mut cmd);
    // 把 HTTP 状态码附在输出末尾，便于区分“过期”和“真的没数据”
    let out = cmd
        .args([
            "-sS",
            "--http1.1",
            "--ssl-no-revoke",
            "--max-time",
            &timeout.to_string(),
            "-w",
            "\n__HTTP__%{http_code}",
            "-H",
            &format!("Authorization: Bearer {token}"),
            "-H",
            &format!("X-Sign: {signature}"),
            "-H",
            &format!("X-TIMESTAMP: {}", now_ts()),
            "-H",
            "Accept: application/json",
            "-H",
            "tenant-id: 0",
            &url,
        ])
        .output()
        .map_err(|e| format!("调用 curl 失败：{e}"))?;
    if !out.status.success() {
        return Err(format!("curl 退出码 {:?}", out.status.code()));
    }
    let raw = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = match raw.rsplit_once("__HTTP__") {
        Some((b, c)) => (b.trim_end_matches('\n').to_string(), c.trim().to_string()),
        None => (raw, String::new()),
    };
    // 登录态失效：服务端返回 401/403，或干脆给了空响应
    if code == "401" || code == "403" || body.trim().is_empty() {
        return Err("NEED_LOGIN".to_string());
    }
    Ok(body)
}


/// TLS 握手等瞬时网络失败时重试；请求体每次原样使用，密码不做任何处理。
fn curl_post_json(url: &str, body: &str, timeout: u32) -> Result<String, String> {
    let mut last_err = String::new();
    for attempt in 0..3 {
        match curl_post_json_once(url, body, timeout) {
            Ok(text) => return Ok(text),
            Err(e) => last_err = e,
        }
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(700 * (attempt + 1) as u64));
        }
    }
    Err(last_err)
}

fn curl_post_json_once(url: &str, body: &str, timeout: u32) -> Result<String, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!(
        "gongshi-login-{}-{stamp}.json",
        std::process::id()
    ));
    std::fs::write(&tmp, body).map_err(|e| format!("写临时请求体失败：{e}"))?;

    let mut cmd = std::process::Command::new("curl.exe");
    quiet(&mut cmd);
    let out = cmd
        .args([
            "-sS",
            "--http1.1",
            "--ssl-no-revoke",
            "--max-time",
            &timeout.to_string(),
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "-H",
            "Accept: application/json, text/plain, */*",
            "--data-binary",
            &format!("@{}", tmp.display()),
            url,
        ])
        .output();
    let _ = std::fs::remove_file(&tmp);

    let out = out.map_err(|e| format!("调用 curl 失败：{e}"))?;
    if !out.status.success() {
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if detail.is_empty() {
            return Err(format!("curl 退出码 {:?}", out.status.code()));
        }
        return Err(format!("curl 退出码 {:?}：{detail}", out.status.code()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

// ==================== 验证码 / 登录 ====================

pub struct Captcha {
    pub check_key: String,
    pub image_bytes: Vec<u8>,
}

/// 取一张验证码。返回 checkKey 和 JPEG 原始字节，界面直接解码显示。
pub fn new_captcha() -> Result<Captcha, String> {
    let mut last_err = String::new();

    for _ in 0..3 {
        let key = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
            .to_string();
        let url = format!("{ORIGIN}/auth/sys/randomImage/{key}?_t={key}");

        match curl_get(&url, 15) {
            Ok(text) => {
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if let Some(data_url) = v.get("result").and_then(|r| r.as_str()) {
                        if let Some(bytes) = decode_data_url(data_url) {
                            return Ok(Captcha {
                                check_key: key,
                                image_bytes: bytes,
                            });
                        }
                    }
                }
                last_err = format!("返回内容异常（{} 字节）", text.len());
            }
            Err(e) => last_err = e,
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Err(format!("验证码获取失败：{last_err}"))
}

/// "data:image/jpg;base64,xxxx" -> 原始字节
fn decode_data_url(s: &str) -> Option<Vec<u8>> {
    let idx = s.find("base64,")?;
    base64_decode(&s[idx + 7..])
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits = 0;

    for &c in input.as_bytes() {
        if c == b'=' || c == b'\n' || c == b'\r' {
            continue;
        }
        let v = val(c)?;
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

/// 登录请求体。密码原样写进 JSON，交给 serde_json 转义，不做任何字符处理。
pub fn login_body(username: &str, password: &str, captcha: &str, check_key: &str) -> String {
    let body = json!({
        "username": username,
        "password": password,
        "captcha": captcha,
        "checkKey": check_key,
        "remember_me": true
    });
    serde_json::to_string(&body).unwrap_or_default()
}
/// 登录，成功后保存令牌并返回工号姓名
pub fn login(
    home: &Path,
    username: &str,
    password: &str,
    captcha: &str,
    check_key: &str,
) -> Result<Value, String> {

    let body_str = login_body(username, password, captcha, check_key);

    let text = curl_post_json(&format!("{ORIGIN}/auth/sys/login"), &body_str, 25)?;
    let payload: Value = serde_json::from_str(&text)
        .map_err(|e| format!("登录返回解析失败：{e}（{} 字节）", text.len()))?;

    if payload.get("success").and_then(|v| v.as_bool()) != Some(true) {
        let msg = payload
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("登录失败")
            .to_string();
        return Ok(json!({"ok": false, "error": msg}));
    }

    let token = payload
        .pointer("/result/token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_start_matches("Bearer ")
        .to_string();
    if token.is_empty() {
        return Ok(json!({"ok": false, "error": "登录成功但没拿到令牌"}));
    }

    let user_info = payload.pointer("/result/userInfo").cloned().unwrap_or(Value::Null);
    let job = pick_str(
        &user_info,
        &["jobNum", "jobnum", "workNo", "username", "account", "userName"],
    );
    let job = if job.is_empty() { username.to_string() } else { job };
    let name = pick_str(&user_info, &["realname", "realName", "name", "nickName", "nickname"]);

    store::save_session(home, &token, &job, &name);
    Ok(json!({"ok": true, "jobNum": job, "name": name}))
}

fn pick_str(obj: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
            let s = s.trim();
            if !s.is_empty() {
                return s.to_string();
            }
        }
    }
    String::new()
}

// ==================== 考勤 ====================

/// 一天的原始考勤
#[derive(Clone, Default, Debug)]
pub struct RawDay {
    pub start: String,
    pub end: String,
    pub kind: String,        // 工作日 / 休息日 / 计薪日
    pub leave_hours: f64,    // 请假小时
    pub note: String,        // 假种备注
}

fn time_part(s: &str) -> String {
    match s.split_whitespace().nth(1) {
        Some(t) if t.len() >= 8 => t[..8].to_string(),
        _ => String::new(),
    }
}

fn is_midnight(t: &str) -> bool {
    t.is_empty() || t == "00:00:00"
}

/// 拉一个月的考勤
pub fn fetch_month(home: &Path, year: u32, month: u32) -> Result<Map<String, Value>, String> {
    let session = store::load_session(home).ok_or_else(|| "NEED_LOGIN".to_string())?;
    let last = days_in_month(year, month);

    let params = vec![
        ("name".to_string(), session.job_num.clone()),
        ("beganTime".to_string(), format!("{year}-{month:02}-01")),
        ("endTime".to_string(), format!("{year}-{month:02}-{last:02}")),
        ("pageNo".to_string(), "1".to_string()),
        ("pageSize".to_string(), "100".to_string()),
        ("column".to_string(), "createTime".to_string()),
        ("order".to_string(), "desc".to_string()),
    ];

    let text = get_with_auth(
        "/attendance/human/rzAttendanceinfo/list",
        &params,
        &session.token,
        20,
    )?;
    if text.trim().is_empty() {
        return Err("NEED_LOGIN".to_string());
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("返回解析失败：{e}"))?;
    if v.get("success").and_then(|x| x.as_bool()) != Some(true) {
        let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("接口报错");
        if msg.contains("Token") || msg.contains("登录") || msg.contains("401") {
            return Err("NEED_LOGIN".to_string());
        }
        return Err(msg.to_string());
    }

    let target = format!("{year}-{month:02}");
    let mut days = Map::new();

    for rec in v
        .pointer("/result/records")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default()
    {
        let date = rec.get("attendanceDate").and_then(|x| x.as_str()).unwrap_or("");
        if date.len() < 10 || &date[..7] != target {
            continue;
        }
        let Ok(day) = date[8..10].parse::<u32>() else {
            continue;
        };

        let start = time_part(rec.get("workingTime").and_then(|x| x.as_str()).unwrap_or(""));
        let end = time_part(rec.get("offworkTime").and_then(|x| x.as_str()).unwrap_or(""));
        let kind = rec
            .get("dayType_dictText")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let leave_minutes = rec.get("holidayHours").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let leave_hours = (leave_minutes / 60.0 * 100.0).round() / 100.0;

        if is_midnight(&start) && is_midnight(&end) && leave_hours <= 0.0 {
            continue;
        }

        let mut entry = Map::new();
        if !is_midnight(&start) {
            entry.insert("start".into(), Value::String(start));
        }
        if !is_midnight(&end) {
            entry.insert("end".into(), Value::String(end));
        }
        if !kind.is_empty() {
            entry.insert("type".into(), Value::String(kind));
        }
        if leave_hours > 0.0 {
            let rounded = if leave_hours.fract() == 0.0 {
                format!("{}", leave_hours as i64)
            } else {
                format!("{leave_hours}")
            };
            entry.insert("leaveHours".into(), Value::String(rounded));
            entry.insert("note".into(), Value::String("请假".into()));
        }
        days.insert(day.to_string(), Value::Object(entry));
    }

    Ok(days)
}

/// 拉全部假勤申请，返回 月份 -> 日 -> (备注, 小时)
pub fn fetch_leave_index(
    home: &Path,
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<u32, (String, String)>> {
    let mut out = std::collections::BTreeMap::new();
    let Some(session) = store::load_session(home) else {
        return out;
    };

    let params = vec![
        ("name".to_string(), session.job_num.clone()),
        ("beganTime".to_string(), "2015-01-01".to_string()),
        ("endTime".to_string(), "2035-12-31".to_string()),
        ("pageNo".to_string(), "1".to_string()),
        ("pageSize".to_string(), "500".to_string()),
        ("column".to_string(), "createTime".to_string()),
        ("order".to_string(), "desc".to_string()),
    ];

    let Ok(text) = get_with_auth("/attendance/vacation/info/list", &params, &session.token, 25)
    else {
        return out;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return out;
    };

    for rec in v
        .pointer("/result/records")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default()
    {
        let status = rec
            .get("approveStatus_dictText")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        if !status.is_empty() && !status.contains("通过") {
            continue;
        }

        let kind = rec.get("vacType_dictText").and_then(|x| x.as_str()).unwrap_or("");
        if kind.contains("加班") {
            continue;
        }
        let sub = rec.get("leaveType_dictText").and_then(|x| x.as_str()).unwrap_or("");

        let note = if kind.contains("调休") || sub.contains("调休") {
            "调休".to_string()
        } else if kind.contains("出差") {
            "出差".to_string()
        } else if sub.is_empty() {
            "请假".to_string()
        } else {
            format!("请假（{sub}）")
        };

        let begin = rec.get("beginTime").and_then(|x| x.as_str()).unwrap_or("");
        let end = rec.get("endTime").and_then(|x| x.as_str()).unwrap_or("");
        let hours = parse_vac_hours(rec.get("vacHours").and_then(|x| x.as_str()).unwrap_or(""));

        let (Some(b), Some(e)) = (parse_date(begin), parse_date(end)) else {
            continue;
        };
        let span = date_span(b, e);
        if span.is_empty() {
            continue;
        }
        let per_day = if span.len() > 1 && hours > 0.0 {
            (hours / span.len() as f64 * 100.0).round() / 100.0
        } else {
            hours
        };

        for (y, m, d) in span {
            let key = format!("{y}-{m:02}");
            let hours_str = if kind.contains("出差") || note == "出差" {
                String::new()
            } else if per_day.fract() == 0.0 {
                format!("{}", per_day as i64)
            } else {
                format!("{per_day}")
            };
            out.entry(key)
                .or_insert_with(std::collections::BTreeMap::new)
                .insert(d, (note.clone(), hours_str));
        }
    }

    out
}

fn parse_date(s: &str) -> Option<(u32, u32, u32)> {
    if s.len() < 10 {
        return None;
    }
    Some((
        s[0..4].parse().ok()?,
        s[5..7].parse().ok()?,
        s[8..10].parse().ok()?,
    ))
}

fn date_span(start: (u32, u32, u32), end: (u32, u32, u32)) -> Vec<(u32, u32, u32)> {
    let mut out = Vec::new();
    let (mut y, mut m, mut d) = start;
    for _ in 0..60 {
        out.push((y, m, d));
        if (y, m, d) >= end {
            break;
        }
        d += 1;
        if d > days_in_month(y, m) {
            d = 1;
            m += 1;
            if m > 12 {
                m = 1;
                y += 1;
            }
        }
    }
    out
}

fn parse_vac_hours(text: &str) -> f64 {
    if let Some(open) = text.find('(') {
        if let Some(rel) = text[open..].find('小') {
            if let Ok(v) = text[open + 1..open + rel].trim().parse::<f64>() {
                return v;
            }
        }
    }
    if let Some(pos) = text.find('天') {
        if let Ok(v) = text[..pos].trim().parse::<f64>() {
            return (v * 8.0 * 100.0).round() / 100.0;
        }
    }
    0.0
}

pub fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// 登录态是否有效：发一次最小请求试探
pub fn session_alive(home: &Path) -> bool {
    let Some(session) = store::load_session(home) else {
        return false;
    };
    let params = vec![
        ("name".to_string(), session.job_num),
        ("beganTime".to_string(), "2026-01-01".to_string()),
        ("endTime".to_string(), "2026-01-31".to_string()),
        ("pageNo".to_string(), "1".to_string()),
        ("pageSize".to_string(), "1".to_string()),
    ];
    match get_with_auth(
        "/attendance/human/rzAttendanceinfo/list",
        &params,
        &session.token,
        12,
    ) {
        Ok(text) => {
            if text.trim().is_empty() {
                return false;
            }
            serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("success").and_then(|x| x.as_bool()))
                .unwrap_or(false)
        }
        Err(_) => false,
    }
}
