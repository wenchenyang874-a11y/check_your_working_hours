//! Excel 导入导出。导出用 rust_xlsxwriter，导入用 calamine（也支持 csv）。

use std::collections::BTreeMap;
use std::path::Path;

use calamine::{open_workbook_auto, Data, Reader};
use rust_xlsxwriter::{Format, Workbook};
use serde_json::{Map, Value};

use crate::compute;
use crate::store;

/// 导出多个月份到一个工作簿，每个月一个 sheet
pub fn export_months(
    path: &Path,
    months: &[(i32, i32)],
    load: impl Fn(i32, i32) -> Map<String, Value>,
) -> Result<usize, String> {
    let mut book = Workbook::new();
    let mut written = 0usize;

    for (year, month) in months {
        let days = load(*year, *month);
        let sheet = book.add_worksheet();
        let name = format!("{year}-{month:02}");
        sheet.set_name(&name).map_err(|e| format!("{e}"))?;

        let head = Format::new().set_bold();
        for (col, title) in ["日期", "星期", "上班", "下班", "备注", "请假(小时)", "工时"]
            .iter()
            .enumerate()
        {
            sheet
                .write_string_with_format(0, col as u16, *title, &head)
                .map_err(|e| format!("{e}"))?;
        }

        let total = compute::days_in_month(*year, *month);
        let mut row = 1u32;
        for day in 1..=total {
            let empty = Map::new();
            let e = days
                .get(&day.to_string())
                .and_then(|v| v.as_object())
                .unwrap_or(&empty);
            let g = |k: &str| e.get(k).and_then(|v| v.as_str()).unwrap_or("");

            let wd = compute::weekday_index(*year, *month, day) as usize;
            let week = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][wd];

            let hours = match (parse_time(g("start")), parse_time(g("end"))) {
                (Some(s), Some(en)) => {
                    let v = compute::work_hours(s, en);
                    format!("{:.2}", (v * 100.0).round() / 100.0)
                }
                _ => String::new(),
            };

            sheet
                .write_string(row, 0, format!("{year}-{month:02}-{day:02}"))
                .map_err(|e| format!("{e}"))?;
            sheet.write_string(row, 1, week).map_err(|e| format!("{e}"))?;
            sheet.write_string(row, 2, g("start")).map_err(|e| format!("{e}"))?;
            sheet.write_string(row, 3, g("end")).map_err(|e| format!("{e}"))?;
            sheet.write_string(row, 4, g("note")).map_err(|e| format!("{e}"))?;
            sheet
                .write_string(row, 5, g("leaveHours"))
                .map_err(|e| format!("{e}"))?;
            sheet.write_string(row, 6, hours).map_err(|e| format!("{e}"))?;
            row += 1;
        }

        sheet.set_column_width(0, 12).map_err(|e| format!("{e}"))?;
        sheet.set_column_width(4, 22).map_err(|e| format!("{e}"))?;
        written += 1;
    }

    if written == 0 {
        return Err("没有可导出的月份".to_string());
    }
    book.save(path).map_err(|e| format!("保存失败：{e}"))?;
    Ok(written)
}

/// 导出某月为 xlsx（单月，保留给旧调用）
pub fn export(path: &Path, days: &Map<String, Value>, year: i32, month: i32) -> Result<(), String> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("工时").map_err(|e| format!("{e}"))?;

    let head = Format::new().set_bold();
    for (col, title) in ["日期", "星期", "上班", "下班", "备注", "请假(小时)", "工时"]
        .iter()
        .enumerate()
    {
        sheet
            .write_string_with_format(0, col as u16, *title, &head)
            .map_err(|e| format!("{e}"))?;
    }

    let total = compute::days_in_month(year, month);
    let mut row = 1u32;
    for day in 1..=total {
        let empty = Map::new();
        let e = days
            .get(&day.to_string())
            .and_then(|v| v.as_object())
            .unwrap_or(&empty);
        let g = |k: &str| e.get(k).and_then(|v| v.as_str()).unwrap_or("");

        let wd = compute::weekday_index(year, month, day) as usize;
        let week = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][wd];

        // 工时和界面保持一致
        let hours = match (parse_time(g("start")), parse_time(g("end"))) {
            (Some(s), Some(en)) => {
                let v = compute::work_hours(s, en);
                format!("{:.2}", (v * 100.0).round() / 100.0)
            }
            _ => String::new(),
        };

        sheet
            .write_string(row, 0, format!("{year}-{month:02}-{day:02}"))
            .map_err(|e| format!("{e}"))?;
        sheet.write_string(row, 1, week).map_err(|e| format!("{e}"))?;
        sheet.write_string(row, 2, g("start")).map_err(|e| format!("{e}"))?;
        sheet.write_string(row, 3, g("end")).map_err(|e| format!("{e}"))?;
        sheet.write_string(row, 4, g("note")).map_err(|e| format!("{e}"))?;
        sheet
            .write_string(row, 5, g("leaveHours"))
            .map_err(|e| format!("{e}"))?;
        sheet.write_string(row, 6, hours).map_err(|e| format!("{e}"))?;
        row += 1;
    }

    sheet.set_column_width(0, 12).map_err(|e| format!("{e}"))?;
    sheet.set_column_width(4, 22).map_err(|e| format!("{e}"))?;
    book.save(path).map_err(|e| format!("保存失败：{e}"))?;
    Ok(())
}

fn parse_time(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: f64 = parts[0].parse().ok()?;
    let m: f64 = parts[1].parse().ok()?;
    let sec: f64 = parts[2].parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// 导入结果
pub struct Imported {
    pub months: Vec<String>,
    pub rows: usize,
}

/// 导入导出的工时表：支持一个文件多个 sheet，每个 sheet 一个月
pub fn import(path: &Path, home: &Path) -> Result<Imported, String> {
    let mut book = open_workbook_auto(path).map_err(|e| format!("打不开文件：{e}"))?;
    let sheets = book.sheet_names().to_vec();
    if sheets.is_empty() {
        return Err("文件里没有工作表".to_string());
    }

    let mut by_month: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let mut count = 0usize;
    let mut used_sheets = 0usize;

    for name in sheets {
        let Ok(range) = book.worksheet_range(&name) else {
            continue;
        };
        let mut rows = range.rows();

        // 表头：只认导出格式的列
        let header: Vec<String> = match rows.next() {
            Some(r) => r.iter().map(cell_text).collect(),
            None => continue,
        };
        let find = |want: &str| -> Option<usize> {
            header.iter().position(|h| h.trim() == want)
        };

        let Some(i_date) = find("日期") else {
            // 不是我们的格式，跳过这个 sheet
            continue;
        };
        let i_start = find("上班");
        let i_end = find("下班");
        let i_note = find("备注");
        let i_leave = find("请假(小时)").or_else(|| find("请假"));

        // sheet 名形如 2026-11 时用作缺省年月
        let sheet_ym = parse_month_key(&name);
        used_sheets += 1;

        for r in rows {
            let date_raw = r.get(i_date).map(cell_text).unwrap_or_default();
            let Some((year, month, day)) = parse_date_with_default(&date_raw, sheet_ym) else {
                continue;
            };
            let key = format!("{year}-{month:02}");
            let entry = by_month
                .entry(key)
                .or_default()
                .entry(day.to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            let Some(obj) = entry.as_object_mut() else {
                continue;
            };

            if let Some(i) = i_start {
                let v = r.get(i).map(cell_text).unwrap_or_default();
                if !v.trim().is_empty() {
                    obj.insert("start".into(), Value::String(normalize_time(&v)));
                }
            }
            if let Some(i) = i_end {
                let v = r.get(i).map(cell_text).unwrap_or_default();
                if !v.trim().is_empty() {
                    obj.insert("end".into(), Value::String(normalize_time(&v)));
                }
            }
            if let Some(i) = i_note {
                let v = r.get(i).map(cell_text).unwrap_or_default();
                if !v.trim().is_empty() {
                    obj.insert("note".into(), Value::String(v.trim().to_string()));
                }
            }
            if let Some(i) = i_leave {
                let v = r.get(i).map(cell_text).unwrap_or_default();
                let v = v.trim();
                if !v.is_empty() {
                    obj.insert("leaveHours".into(), Value::String(v.to_string()));
                }
            }
            count += 1;
        }
    }

    if used_sheets == 0 {
        return Err("没有找到符合格式的工作表（需要「日期」列）".to_string());
    }

    let mut months = Vec::new();
    for (key, imported) in by_month {
        let (year, month) = split_key(&key).ok_or_else(|| format!("月份解析失败：{key}"))?;
        let mut days = store::load_month(home, year as u32, month as u32);
        for (d, v) in imported {
            let entry = days.entry(d).or_insert_with(|| Value::Object(Map::new()));
            if let (Some(dst), Some(src)) = (entry.as_object_mut(), v.as_object()) {
                for (k, val) in src {
                    dst.insert(k.clone(), val.clone());
                }
            }
        }
        store::save_month(home, year as u32, month as u32, &days);
        months.push(key);
    }

    store::log(
        home,
        &format!("导入 {} 行，涉及 {} 个月", count, months.len()),
    );
    Ok(Imported { months, rows: count })
}

/// sheet 名 "2026-11" 或 "2026年11月" -> (2026, 11)
fn parse_month_key(name: &str) -> Option<(i32, i32)> {
    let cleaned = name.replace('年', "-").replace('月', "");
    let (y, m) = cleaned.split_once('-')?;
    Some((y.trim().parse().ok()?, m.trim().parse().ok()?))
}
fn split_key(key: &str) -> Option<(i32, u32)> {
    let (y, m) = key.split_once('-')?;
    Some((y.parse().ok()?, m.parse().ok()?))
}

fn cell_text(c: &Data) -> String {
    match c {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Float(f) => {
            if (f.fract()).abs() < 1e-9 {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        _ => String::new(),
    }
}

/// 带缺省年月的解析：sheet 名给了年月时优先用它补齐
fn parse_date_with_default(s: &str, default_ym: Option<(i32, i32)>) -> Option<(i32, u32, u32)> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let sep = if t.contains('/') {
        '/'
    } else if t.contains('-') {
        '-'
    } else if t.contains('.') {
        '.'
    } else {
        return None;
    };
    let parts: Vec<&str> = t.split(sep).collect();
    match parts.len() {
        3 => Some((
            parts[0].parse().ok()?,
            parts[1].parse().ok()?,
            parts[2].parse().ok()?,
        )),
        2 => {
            let (y, _m) = default_ym.unwrap_or_else(crate::current_ym);
            Some((y, parts[0].parse().ok()?, parts[1].parse().ok()?))
        }
        _ => None,
    }
}

/// 支持 "2026-11-02"、"2026/11/02"、"11-02"（缺年用时补齐）
#[allow(dead_code)]
fn parse_date(s: &str) -> Option<(i32, u32, u32)> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let sep = if t.contains('/') {
        '/'
    } else if t.contains('-') {
        '-'
    } else if t.contains('.') {
        '.'
    } else {
        return None.into();
    };
    let parts: Vec<&str> = t.split(sep).collect();
    match parts.len() {
        3 => {
            let y: i32 = parts[0].parse().ok()?;
            let m: u32 = parts[1].parse().ok()?;
            let d: u32 = parts[2].parse().ok()?;
            Some((y, m, d))
        }
        2 => {
            let (ty, _tm) = crate::current_ym();
            let m: u32 = parts[0].parse().ok()?;
            let d: u32 = parts[1].parse().ok()?;
            Some((ty, m, d))
        }
        _ => None,
    }
}

/// "9:5" -> "09:05:00"
fn normalize_time(s: &str) -> String {
    let t = s.trim();
    let parts: Vec<&str> = t.split(':').collect();
    let num = |i: usize| -> u32 { parts.get(i).and_then(|v| v.trim().parse().ok()).unwrap_or(0) };
    match parts.len() {
        3 => format!("{:02}:{:02}:{:02}", num(0), num(1), num(2)),
        2 => format!("{:02}:{:02}:00", num(0), num(1)),
        1 if !t.is_empty() => t.to_string(),
        _ => String::new(),
    }
}