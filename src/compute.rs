//! 把每月数据算成表格行和统计数字，算法和原网页版一致。

use serde_json::Map;
use serde_json::Value;

use crate::DayRow;

/// 上班到下班的有效工时：5:00–12:00、13:30–17:30、18:00–次日 5:00 三段取交集
pub fn work_hours(start_sec: f64, end_sec: f64) -> f64 {
    let mut end = end_sec;
    if end <= start_sec {
        end += 24.0 * 3600.0;
    }
    let periods = [
        (5.0 * 3600.0, 12.0 * 3600.0),
        (13.5 * 3600.0, 17.5 * 3600.0),
        (18.0 * 3600.0, 24.0 * 3600.0 + 5.0 * 3600.0),
    ];
    let mut total = 0.0;
    for (ps, pe) in periods {
        let entry = start_sec.max(ps);
        let exit = end.min(pe);
        if entry < exit {
            total += exit - entry;
        }
    }
    total / 3600.0
}

fn parse_time(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: f64 = parts[0].parse().ok()?;
    let m: f64 = parts[1].parse().ok()?;
    let sec: f64 = parts[2].parse().ok()?;
    if !(0.0..24.0).contains(&h) || !(0.0..60.0).contains(&m) || !(0.0..60.0).contains(&sec) {
        return None;
    }
    Some(h * 3600.0 + m * 60.0 + sec)
}

pub fn days_in_month(year: i32, month: i32) -> i32 {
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

/// 0=周日
pub fn weekday_index(year: i32, month: i32, day: i32) -> i32 {
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let idx = ((y + y / 4 - y / 100 + y / 400 + t[(month - 1) as usize] + day) % 7) as i32;
    if idx < 0 {
        idx + 7
    } else {
        idx
    }
}

fn weekday_name(idx: i32) -> &'static str {
    match idx {
        0 => "周日",
        1 => "周一",
        2 => "周二",
        3 => "周三",
        4 => "周四",
        5 => "周五",
        _ => "周六",
    }
}

#[derive(Default, Debug)]
pub struct Stats {
    pub monthly_avg: f64,
    pub pay_days: f64,
    pub dedication: f64,
    pub filled_days: i32,
    pub leave_days: i32,
    pub holiday_days: i32,
    pub makeup_days: i32,
}

/// 生成某月的表格行 + 统计
pub fn build_month(
    days: &Map<String, Value>,
    year: i32,
    month: i32,
    adjustment: f64,
) -> (Vec<DayRow>, Vec<DayRow>, Stats) {
    let total = days_in_month(year, month);
    let mut first = Vec::new();
    let mut second = Vec::new();
    let mut stats = Stats::default();

    let mut total_valid_hours = 0.0;
    let mut effective_work_days = 0.0;

    for day in 1..=total {
        let wd = weekday_index(year, month, day);
        let is_weekend = wd == 0 || wd == 6;

        let empty = Value::Object(Map::new());
        let entry = days.get(&day.to_string()).unwrap_or(&empty);

        let start = entry
            .get("start")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let end = entry
            .get("end")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let note = entry
            .get("note")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let holiday = entry
            .get("holiday")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let leave_str = entry
            .get("leaveHours")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let leave_hours: f64 = leave_str
            .parse::<f64>()
            .map(|v| v.min(8.0))
            .unwrap_or(0.0);

        let is_overtime = note == "加班";
        let is_leave_day = note.starts_with("请假");
        let is_trip = note == "出差";

        let start_sec = parse_time(&start);
        let end_sec = parse_time(&end);
        let punched = start_sec.is_some() && end_sec.is_some();
        let raw_hours = if let (Some(s), Some(e)) = (start_sec, end_sec) {
            work_hours(s, e)
        } else {
            0.0
        };

        // 统计
        if is_overtime {
            if punched {
                let frac = if raw_hours >= 8.0 {
                    2.0
                } else {
                    (raw_hours / 8.0) * 2.0
                };
                stats.pay_days += (frac - leave_hours / 8.0).max(0.0);
            }
        } else if is_leave_day {
            if leave_hours > 0.0 {
                stats.pay_days += 1.0 - leave_hours / 8.0;
            }
        } else if is_trip {
            // 出差：不管有没有打卡都给一天工资天数；
            // 当天的工时不参与奉献工时，也不参与月均工时
            stats.pay_days += 1.0;
        } else if punched {
            stats.pay_days += 1.0 - leave_hours / 8.0;
            stats.dedication += raw_hours - 8.0;
        }

        // 月均只算正常出勤
        if !is_overtime && !is_trip && punched {
            if is_leave_day {
                if leave_hours < 8.0 {
                    total_valid_hours += raw_hours;
                    effective_work_days += 1.0 - leave_hours / 8.0;
                }
            } else {
                total_valid_hours += raw_hours;
                effective_work_days += 1.0;
            }
        }

        // 页脚计数
        if !start.is_empty() || !leave_str.is_empty() || !note.is_empty() {
            stats.filled_days += 1;
        }
        if is_leave_day {
            stats.leave_days += 1;
        }
        if !holiday.is_empty() {
            if entry.get("makeup").and_then(|v| v.as_bool()).unwrap_or(false) {
                stats.makeup_days += 1;
            } else {
                stats.holiday_days += 1;
            }
        }

        // 显示
        let display_hours = (raw_hours * 100.0).round() / 100.0;
        let tone = if !punched {
            0
        } else if display_hours >= 9.0 {
            1
        } else if display_hours >= 8.5 {
            2
        } else if display_hours >= 8.0 {
            3
        } else {
            4
        };

        // 节假日名和备注可能重复，避免拼出「国庆·国庆」「春节·调休上班·春节」
        let note_text = if holiday.is_empty() {
            note.clone()
        } else if note.is_empty() {
            holiday.clone()
        } else if note.contains(&holiday) {
            note.clone()
        } else {
            format!("{holiday}·{note}")
        };

        let hours_text = if punched {
            format!("{display_hours:.2}")
        } else {
            "—".to_string()
        };

        let row = DayRow {
            day,
            day_text: format!("{month:02}-{day:02}").into(),
            weekday: weekday_name(wd).into(),
            start: start.clone().into(),
            end: end.clone().into(),
            note: note_text.into(),
            leave: leave_str.clone().into(),
            hours: hours_text.into(),
            tone,
            weekend: is_weekend,
        };

        if day <= 15 {
            first.push(row);
        } else {
            second.push(row);
        }
    }

    stats.monthly_avg = if effective_work_days > 0.0 {
        total_valid_hours / effective_work_days
    } else {
        0.0
    };
    stats.pay_days += adjustment;

    (first, second, stats)
}
/// 表格里没打卡时显示的占位符（`--:--` 之类）：只有短横线和冒号、没有数字。
/// 这种文本要当成"没填"，不能按格式错误处理。
pub fn is_time_placeholder(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return false;
    }
    if t.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    t.chars().all(|c| matches!(c, '-' | ':' | '－' | '：' | '—' | '–') || c.is_whitespace())
}

/// 解析用户输入的时间，尽量宽容：
/// 9 / 9:30 / 930 / 0930 / 9:30:15 / 093015 / 9.30 / 9点30 / 9点30分 / 9时30分15秒
/// 返回规范化的 HH:MM:SS；空输入返回 Some(None) 表示清空；无法解析返回 None
pub fn parse_time_input(raw: &str) -> Option<Option<String>> {
    let text: String = raw.trim().to_string();
    if text.is_empty() {
        return Some(None);
    }
    if is_time_placeholder(&text) {
        return Some(None);
    }

    // 中文分隔符统一成冒号，句点也当冒号用
    let mut cleaned = text
        .replace('：', ":")
        .replace('点', ":")
        .replace('时', ":")
        .replace('分', ":")
        .replace('秒', "")
        .replace('.', ":");

    // 去掉其它非数字冒号字符
    cleaned.retain(|c| c.is_ascii_digit() || c == ':');

    let parts: Vec<&str> = cleaned.split(':').filter(|p| !p.is_empty()).collect();

    let (h, m, s) = if parts.len() >= 2 {
        // 带分隔符：按段解析，缺的补 0
        let h: u32 = parts[0].parse().ok()?;
        let m: u32 = parts.get(1).and_then(|p| p.parse().ok()).unwrap_or(0);
        let s: u32 = parts.get(2).and_then(|p| p.parse().ok()).unwrap_or(0);
        (h, m, s)
    } else {
        // 纯数字：1-2 位是小时，3-4 位是时分，5-6 位是时分秒
        let digits = &cleaned;
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let n = digits.len();
        let num: u32 = digits.parse().ok()?;
        match n {
            1 | 2 => (num, 0, 0),
            3 => (num / 100, num % 100, 0),
            4 => (num / 100, num % 100, 0),
            5 => (num / 10000, (num / 100) % 100, num % 100),
            6 => (num / 10000, (num / 100) % 100, num % 100),
            _ => return None,
        }
    };

    if h > 23 || m > 59 || s > 59 {
        return None;
    }
    Some(Some(format!("{h:02}:{m:02}:{s:02}")))
}

/// 时间文本是否合法（空串视为未打卡）
pub fn is_valid_time_text(s: &str) -> bool {
    s.is_empty() || parse_time(s).is_some()
}
