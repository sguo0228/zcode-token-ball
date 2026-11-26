//! 只读读取 ZCode 的本地 SQLite，口径与插件 usage_core.py 保持一致。
//!
//! - input_tokens 已包含 cache_read_input_tokens
//! - 总 token = input + output
//! - 汇总只统计 status='completed'

use std::path::PathBuf;

use chrono::{Local, TimeZone, Timelike};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

pub const DAY_MS: i64 = 86_400_000;

pub fn db_path() -> PathBuf {
    if let Ok(path) = std::env::var("ZCODE_DB") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".zcode")
        .join("cli")
        .join("db")
        .join("db.sqlite")
}

fn open_db() -> Result<Connection, String> {
    let path = db_path();
    if !path.is_file() {
        return Err(format!("数据库不存在：{}", path.display()));
    }
    Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("打开数据库失败：{e}"))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn today_start_ms() -> i64 {
    let now = Local::now();
    let midnight = now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .expect("midnight");
    match Local.from_local_datetime(&midnight).single() {
        Some(dt) => dt.timestamp_millis(),
        None => now.timestamp_millis() - (now.time().num_seconds_from_midnight() as i64) * 1000,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Period {
    Today,
    D7,
    D30,
    All,
}

pub fn parse_period(raw: &str) -> Period {
    match raw {
        "7d" => Period::D7,
        "30d" => Period::D30,
        "all" => Period::All,
        _ => Period::Today,
    }
}

impl Period {
    fn label(self) -> &'static str {
        match self {
            Period::Today => "今日",
            Period::D7 => "近 7 天",
            Period::D30 => "近 30 天",
            Period::All => "全部时间",
        }
    }
}

struct Bounds {
    start: i64,
    end: i64,
    prev_start: Option<i64>,
    prev_end: Option<i64>,
}

fn period_bounds(period: Period, now: i64) -> Bounds {
    let today0 = today_start_ms();
    match period {
        Period::Today => Bounds {
            start: today0,
            end: now,
            prev_start: Some(today0 - DAY_MS),
            prev_end: Some(today0 - DAY_MS + (now - today0)),
        },
        Period::D7 => Bounds {
            start: today0 - 6 * DAY_MS,
            end: now,
            prev_start: Some(today0 - 13 * DAY_MS),
            prev_end: Some(today0 - 6 * DAY_MS),
        },
        Period::D30 => Bounds {
            start: today0 - 29 * DAY_MS,
            end: now,
            prev_start: Some(today0 - 59 * DAY_MS),
            prev_end: Some(today0 - 29 * DAY_MS),
        },
        Period::All => Bounds {
            start: 0,
            end: now,
            prev_start: None,
            prev_end: None,
        },
    }
}

fn pct(mut values: Vec<f64>, p: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let k = (values.len() - 1) as f64 * p;
    let lo = k.floor() as usize;
    let hi = (lo + 1).min(values.len() - 1);
    Some(values[lo] + (values[hi] - values[lo]) * (k - lo as f64))
}

fn project_name(directory: &str) -> String {
    let trimmed = directory.trim_end_matches(['\\', '/']);
    let name = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_string();
    if name.is_empty() {
        "—".to_string()
    } else {
        name
    }
}

fn summary_between(con: &Connection, start: i64, end: i64) -> Result<Value, String> {
    let mut stmt = con
        .prepare(
            "SELECT COUNT(*) calls,
                    COUNT(DISTINCT session_id) sessions,
                    COALESCE(SUM(input_tokens), 0) input,
                    COALESCE(SUM(output_tokens), 0) output,
                    COALESCE(SUM(cache_read_input_tokens), 0) cache_read,
                    COALESCE(SUM(cache_creation_input_tokens), 0) cache_write,
                    COALESCE(SUM(reasoning_tokens), 0) reasoning,
                    COALESCE(SUM(tool_call_count), 0) tools,
                    COALESCE(AVG(duration_ms), 0) avg_duration
             FROM model_usage
             WHERE status = 'completed' AND started_at >= ?1 AND started_at < ?2",
        )
        .map_err(|e| e.to_string())?;
    let (calls, sessions, input, output, cache_read, cache_write, reasoning, tools, avg_duration) =
        stmt.query_row((start, end), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, f64>(8)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let total = input + output;
    Ok(json!({
        "calls": calls,
        "sessions": sessions,
        "input": input,
        "output": output,
        "cacheRead": cache_read,
        "cacheWrite": cache_write,
        "freshInput": (input - cache_read).max(0),
        "reasoning": reasoning,
        "tools": tools,
        "total": total,
        "cacheHitRate": if input > 0 { cache_read as f64 / input as f64 } else { 0.0 },
        "outputShare": if total > 0 { output as f64 / total as f64 } else { 0.0 },
        "avgDurationMs": avg_duration,
    }))
}

/// 是否正在生成：最新一条 assistant 消息还没有 time.completed。
/// 这是数据库里唯一可靠的“运行中”信号（model_usage 不写 running 行）。
fn active_generation(con: &Connection, now: i64) -> Result<bool, String> {
    let mut stmt = con
        .prepare(
            "SELECT data, time_created, time_updated FROM message
             WHERE data LIKE '%\"role\":\"assistant\"%'
             ORDER BY time_created DESC LIMIT 8",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    for row in rows.flatten() {
        let (data, created, updated) = row;
        if created < now - 600_000 {
            break; // 更旧的不用看了；留下 10 分钟窗口防止历史脏数据
        }
        if let Ok(value) = serde_json::from_str::<Value>(&data) {
            if value.get("role").and_then(|v| v.as_str()) != Some("assistant") {
                continue;
            }
            let completed = value
                .get("time")
                .and_then(|t| t.get("completed"))
                .is_some();
            return Ok(!completed && updated >= now - 600_000);
        }
    }
    Ok(false)
}

fn live(con: &Connection, window_sec: i64) -> Result<Value, String> {
    let window_sec = window_sec.clamp(10, 3600);
    let now = now_ms();
    let mut stmt = con
        .prepare(
            "SELECT COUNT(*) calls, COALESCE(SUM(output_tokens), 0) output,
                    COALESCE(SUM(input_tokens), 0) input
             FROM model_usage WHERE status = 'completed' AND completed_at >= ?1",
        )
        .map_err(|e| e.to_string())?;
    let (calls, output, input): (i64, i64, i64) = stmt
        .query_row([now - window_sec * 1000], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|e| e.to_string())?;

    let mut stmt5 = con
        .prepare(
            "SELECT COUNT(*) calls, COALESCE(SUM(output_tokens), 0) output
             FROM model_usage WHERE status = 'completed' AND completed_at >= ?1",
        )
        .map_err(|e| e.to_string())?;
    let (calls5m, output5m): (i64, i64) = stmt5
        .query_row([now - 300_000], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?;

    let mut stmt_run = con
        .prepare(
            "SELECT m.session_id, m.model_id, m.provider_id, m.started_at,
                    s.title, s.directory
             FROM model_usage m
             LEFT JOIN session s ON s.id = m.session_id
             WHERE m.status = 'running'
             ORDER BY m.started_at DESC LIMIT 20",
        )
        .map_err(|e| e.to_string())?;
    let running: Vec<Value> = stmt_run
        .query_map(rusqlite::params![], |r| {
            let started: i64 = r.get(3)?;
            let title: Option<String> = r.get(4)?;
            let directory: Option<String> = r.get(5)?;
            Ok(json!({
                "sessionId": r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                "model": r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                "provider": r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                "startedAt": started,
                "elapsedMs": (now - started).max(0),
                "title": title.unwrap_or_else(|| "(未命名会话)".to_string()),
                "directory": directory.unwrap_or_default(),
            }))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|row| row.ok())
        .collect();

    let active = active_generation(con, now)?;
    let raw_rate = output as f64 / window_sec as f64;

    Ok(json!({
        "windowSec": window_sec,
        "outTokPerSec": if active { raw_rate } else { 0.0 },
        "outTokPerSecRaw": raw_rate,
        "active": active,
        "outTokens": output,
        "inTokens": input,
        "calls": calls,
        "outTokPerSec5m": output5m as f64 / 300.0,
        "calls5m": calls5m,
        "runningCount": running.len(),
        "running": running,
    }))
}

fn by_model(con: &Connection, start: i64, end: i64) -> Result<Vec<Value>, String> {
    let mut stmt = con
        .prepare(
            "SELECT provider_id, model_id, COUNT(*) calls,
                    COALESCE(SUM(input_tokens), 0) input,
                    COALESCE(SUM(output_tokens), 0) output,
                    COALESCE(SUM(cache_read_input_tokens), 0) cache_read,
                    COALESCE(SUM(tool_call_count), 0) tools,
                    COALESCE(AVG(duration_ms), 0) avg_duration,
                    COALESCE(AVG(time_to_first_token_ms), 0) avg_ttft
             FROM model_usage
             WHERE status = 'completed' AND started_at >= ?1 AND started_at < ?2
             GROUP BY provider_id, model_id
             ORDER BY SUM(input_tokens + output_tokens) DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map((start, end), |r| {
            let input: i64 = r.get(3)?;
            let output: i64 = r.get(4)?;
            let cache_read: i64 = r.get(5)?;
            let provider: String = r.get::<_, Option<String>>(0)?.unwrap_or_default();
            let model: String = r.get::<_, Option<String>>(1)?.unwrap_or_default();
            Ok(json!({
                "key": format!("{provider}:{model}"),
                "provider": provider,
                "model": model,
                "calls": r.get::<_, i64>(2)?,
                "input": input,
                "output": output,
                "cacheRead": cache_read,
                "total": input + output,
                "cacheHitRate": if input > 0 { cache_read as f64 / input as f64 } else { 0.0 },
                "tools": r.get::<_, i64>(6)?,
                "avgDurationMs": r.get::<_, f64>(7)?,
                "avgTtftMs": r.get::<_, f64>(8)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|row| row.ok()).collect())
}

fn by_project(con: &Connection, start: i64, end: i64, limit: i64) -> Result<Vec<Value>, String> {
    let mut stmt = con
        .prepare(
            "SELECT COALESCE(s.directory, '') directory,
                    COUNT(DISTINCT m.session_id) sessions,
                    COUNT(*) calls,
                    COALESCE(SUM(m.input_tokens), 0) input,
                    COALESCE(SUM(m.output_tokens), 0) output,
                    COALESCE(SUM(m.cache_read_input_tokens), 0) cache_read,
                    COALESCE(SUM(m.input_tokens + m.output_tokens), 0) total
             FROM model_usage m
             LEFT JOIN session s ON s.id = m.session_id
             WHERE m.status = 'completed' AND m.started_at >= ?1 AND m.started_at < ?2
             GROUP BY directory
             ORDER BY total DESC LIMIT ?3",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map((start, end, limit), |r| {
            let dir: String = r.get(0)?;
            Ok(json!({
                "directory": dir,
                "name": if dir.is_empty() { "(未知项目)".to_string() } else { project_name(&dir) },
                "sessions": r.get::<_, i64>(1)?,
                "calls": r.get::<_, i64>(2)?,
                "input": r.get::<_, i64>(3)?,
                "output": r.get::<_, i64>(4)?,
                "cacheRead": r.get::<_, i64>(5)?,
                "total": r.get::<_, i64>(6)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|row| row.ok()).collect())
}

fn sessions(con: &Connection, start: i64, end: i64, limit: i64) -> Result<Vec<Value>, String> {
    let mut stmt = con
        .prepare(
            "SELECT m.session_id, s.title, s.directory,
                    COUNT(*) attempts,
                    SUM(CASE WHEN m.status = 'completed' THEN 1 ELSE 0 END) calls,
                    COALESCE(SUM(CASE WHEN m.status = 'completed' THEN m.input_tokens ELSE 0 END), 0) input,
                    COALESCE(SUM(CASE WHEN m.status = 'completed' THEN m.output_tokens ELSE 0 END), 0) output,
                    COALESCE(SUM(CASE WHEN m.status = 'completed' THEN m.tool_call_count ELSE 0 END), 0) tools,
                    SUM(CASE WHEN m.status = 'error' THEN 1 ELSE 0 END) errors,
                    SUM(CASE WHEN m.status = 'cancelled' THEN 1 ELSE 0 END) cancelled,
                    COALESCE(AVG(CASE WHEN m.status = 'completed' THEN m.duration_ms END), 0) avg_duration,
                    MIN(m.started_at) first_at,
                    MAX(COALESCE(m.completed_at, m.started_at)) last_at
             FROM model_usage m
             LEFT JOIN session s ON s.id = m.session_id
             WHERE m.started_at >= ?1 AND m.started_at < ?2
             GROUP BY m.session_id
             ORDER BY SUM(CASE WHEN m.status = 'completed' THEN m.input_tokens + m.output_tokens ELSE 0 END) DESC
             LIMIT ?3",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map((start, end, limit), |r| {
            let dir: String = r.get::<_, Option<String>>(2)?.unwrap_or_default();
            let input: i64 = r.get(5)?;
            let output: i64 = r.get(6)?;
            Ok(json!({
                "sessionId": r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                "title": r.get::<_, Option<String>>(1)?.filter(|s| !s.is_empty()).unwrap_or_else(|| "(未命名会话)".to_string()),
                "directory": dir,
                "project": if dir.is_empty() { "—".to_string() } else { project_name(&dir) },
                "attempts": r.get::<_, i64>(3)?,
                "calls": r.get::<_, i64>(4)?,
                "input": input,
                "output": output,
                "total": input + output,
                "tools": r.get::<_, i64>(7)?,
                "errors": r.get::<_, i64>(8)?,
                "cancelled": r.get::<_, i64>(9)?,
                "avgDurationMs": r.get::<_, f64>(10)?,
                "firstAt": r.get::<_, i64>(11)?,
                "lastAt": r.get::<_, i64>(12)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|row| row.ok()).collect())
}

fn tool_stats(con: &Connection, start: i64, end: i64, limit: i64) -> Result<Vec<Value>, String> {
    let mut stmt = con
        .prepare(
            "SELECT tool_name, COUNT(*) calls,
                    SUM(CASE WHEN status = 'error' THEN 1 ELSE 0 END) errors,
                    COALESCE(AVG(duration_ms), 0) avg_ms,
                    COALESCE(SUM(output_bytes), 0) bytes
             FROM tool_usage
             WHERE status != 'running' AND started_at >= ?1 AND started_at < ?2
             GROUP BY tool_name ORDER BY calls DESC LIMIT ?3",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map((start, end, limit), |r| {
            let calls: i64 = r.get(1)?;
            let errors: i64 = r.get(2)?;
            Ok(json!({
                "name": r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                "calls": calls,
                "errors": errors,
                "errorRate": if calls > 0 { errors as f64 / calls as f64 } else { 0.0 },
                "avgMs": r.get::<_, f64>(3)?,
                "bytes": r.get::<_, i64>(4)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|row| row.ok()).collect())
}

fn reliability(con: &Connection, start: i64, end: i64) -> Result<Value, String> {
    let mut stmt = con
        .prepare(
            "SELECT status, COUNT(*) n FROM model_usage
             WHERE started_at >= ?1 AND started_at < ?2 GROUP BY status",
        )
        .map_err(|e| e.to_string())?;
    let mut completed = 0i64;
    let mut errors = 0i64;
    let mut cancelled = 0i64;
    let rows = stmt
        .query_map((start, end), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    for row in rows.flatten() {
        match row.0.as_str() {
            "completed" => completed = row.1,
            "error" => errors = row.1,
            "cancelled" => cancelled = row.1,
            _ => {}
        }
    }
    let attempts = completed + errors + cancelled;
    Ok(json!({
        "attempts": attempts,
        "completed": completed,
        "errors": errors,
        "cancelled": cancelled,
        "errorRate": if attempts > 0 { errors as f64 / attempts as f64 } else { 0.0 },
        "cancelRate": if attempts > 0 { cancelled as f64 / attempts as f64 } else { 0.0 },
        "failedRate": if attempts > 0 { (errors + cancelled) as f64 / attempts as f64 } else { 0.0 },
    }))
}

fn speed_stats(con: &Connection, start: i64, end: i64) -> Result<Value, String> {
    let mut stmt = con
        .prepare(
            "SELECT output_tokens, duration_ms, time_to_first_token_ms
             FROM model_usage
             WHERE status = 'completed' AND started_at >= ?1 AND started_at < ?2
               AND output_tokens >= 20 AND duration_ms >= 300",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map((start, end), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<i64>>(2)?.unwrap_or(0),
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut rates = Vec::new();
    let mut ttfts = Vec::new();
    for row in rows.flatten() {
        let (output, duration, ttft) = row;
        let gen = if ttft > 0 && ttft < duration - 100 {
            duration - ttft
        } else {
            duration
        };
        if gen > 0 {
            rates.push(output as f64 * 1000.0 / gen as f64);
        }
        if ttft > 0 {
            ttfts.push(ttft as f64);
        }
    }
    Ok(json!({
        "p50": pct(rates.clone(), 0.50),
        "p90": pct(rates.clone(), 0.90),
        "max": rates.iter().cloned().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v)))),
        "ttftP50": pct(ttfts, 0.50),
        "samples": rates.len(),
    }))
}

fn hourly(con: &Connection, start: i64, end: i64) -> Result<Vec<Value>, String> {
    let mut stmt = con
        .prepare(
            "SELECT CAST(strftime('%H', started_at / 1000, 'unixepoch', 'localtime') AS INTEGER) h,
                    COUNT(*) calls,
                    COALESCE(SUM(output_tokens), 0) output,
                    COALESCE(SUM(input_tokens + output_tokens), 0) total
             FROM model_usage
             WHERE status = 'completed' AND started_at >= ?1 AND started_at < ?2
             GROUP BY h",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map((start, end), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut found = std::collections::HashMap::new();
    for row in rows.flatten() {
        found.insert(row.0, (row.1, row.2, row.3));
    }
    let mut out = Vec::with_capacity(24);
    for hour in 0..24 {
        let (calls, output, total) = found.get(&hour).copied().unwrap_or((0, 0, 0));
        out.push(json!({"hour": hour, "calls": calls, "output": output, "total": total}));
    }
    Ok(out)
}

fn daily(con: &Connection, days: i64) -> Result<Vec<Value>, String> {
    let days = days.clamp(1, 365);
    let end = now_ms();
    let start = today_start_ms() - (days - 1) * DAY_MS;
    let mut stmt = con
        .prepare(
            "SELECT date(started_at / 1000, 'unixepoch', 'localtime') d,
                    COUNT(*) calls,
                    COALESCE(SUM(output_tokens), 0) output,
                    COALESCE(SUM(input_tokens + output_tokens), 0) total
             FROM model_usage
             WHERE status = 'completed' AND started_at >= ?1 AND started_at < ?2
             GROUP BY d",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map((start, end), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut found = std::collections::HashMap::new();
    for row in rows.flatten() {
        found.insert(row.0, (row.1, row.2, row.3));
    }
    let mut out = Vec::new();
    let today = Local::now().date_naive();
    for i in (0..days).rev() {
        let date = today - chrono::Duration::days(i);
        let key = date.format("%Y-%m-%d").to_string();
        let (calls, output, total) = found.get(&key).copied().unwrap_or((0, 0, 0));
        out.push(json!({"date": key, "calls": calls, "output": output, "total": total}));
    }
    Ok(out)
}

fn live_series(con: &Connection) -> Result<Vec<Value>, String> {
    let now = now_ms();
    let window_ms = 600_000i64;
    let bucket_ms = 10_000i64;
    let start = now - window_ms;
    let mut stmt = con
        .prepare(
            "SELECT (completed_at / ?1) * ?1 AS bucket,
                    COALESCE(SUM(output_tokens), 0) output
             FROM model_usage
             WHERE status = 'completed' AND completed_at >= ?2
             GROUP BY bucket",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map((bucket_ms, start), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut found = std::collections::HashMap::new();
    for row in rows.flatten() {
        found.insert(row.0, row.1);
    }
    let mut out = Vec::new();
    let mut b = (start / bucket_ms) * bucket_ms;
    while b <= now {
        out.push(json!({"t": b, "output": found.get(&b).copied().unwrap_or(0)}));
        b += bucket_ms;
    }
    Ok(out)
}

fn recent_requests(con: &Connection, start: i64, end: i64, limit: i64) -> Result<Vec<Value>, String> {
    let mut stmt = con
        .prepare(
            "SELECT m.started_at, m.provider_id, m.model_id, m.status,
                    m.input_tokens, m.output_tokens, m.cache_read_input_tokens,
                    m.duration_ms, m.time_to_first_token_ms, m.tool_call_count,
                    s.title, s.directory
             FROM model_usage m
             LEFT JOIN session s ON s.id = m.session_id
             WHERE m.started_at >= ?1 AND m.started_at < ?2
             ORDER BY m.started_at DESC LIMIT ?3",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map((start, end, limit), |r| {
            let dir: String = r.get::<_, Option<String>>(11)?.unwrap_or_default();
            Ok(json!({
                "startedAt": r.get::<_, i64>(0)?,
                "provider": r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                "model": r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                "status": r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                "input": r.get::<_, i64>(4)?,
                "output": r.get::<_, i64>(5)?,
                "cacheRead": r.get::<_, i64>(6)?,
                "durationMs": r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                "ttftMs": r.get::<_, Option<i64>>(8)?.unwrap_or(0),
                "tools": r.get::<_, Option<i64>>(9)?.unwrap_or(0),
                "title": r.get::<_, Option<String>>(10)?.filter(|s| !s.is_empty()).unwrap_or_else(|| "(未命名会话)".to_string()),
                "directory": dir,
                "project": if dir.is_empty() { "—".to_string() } else { project_name(&dir) },
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|row| row.ok()).collect())
}

/// 悬浮球使用的轻量快照。
pub fn ball(window_sec: i64) -> Result<Value, String> {
    let con = open_db()?;
    let now = now_ms();
    let today = summary_between(&con, today_start_ms(), now)?;
    let live = live(&con, window_sec)?;
    Ok(json!({
        "generatedAt": now,
        "today": {
            "total": today["total"],
            "output": today["output"],
            "calls": today["calls"],
            "cacheHitRate": today["cacheHitRate"],
        },
        "live": {
            "windowSec": live["windowSec"],
            "outTokPerSec": live["outTokPerSec"],
            "outTokPerSec5m": live["outTokPerSec5m"],
            "calls": live["calls"],
            "active": live["active"],
        },
        "runningCount": live["runningCount"],
    }))
}

/// 卡片式面板的数据；一次请求返回所有模块与详情列表。
pub fn panel(period_raw: &str) -> Result<Value, String> {
    let period = parse_period(period_raw);
    let now = now_ms();
    let b = period_bounds(period, now);
    let con = open_db()?;

    let summary = summary_between(&con, b.start, b.end)?;
    let previous = match (b.prev_start, b.prev_end) {
        (Some(ps), Some(pe)) => summary_between(&con, ps, pe)?,
        _ => Value::Null,
    };
    let live = live(&con, 60)?;
    let models = by_model(&con, b.start, b.end)?;
    let projects = by_project(&con, b.start, b.end, 8)?;
    let sessions = sessions(&con, b.start, b.end, 12)?;
    let tools = tool_stats(&con, b.start, b.end, 8)?;
    let speed = speed_stats(&con, b.start, b.end)?;
    let reliability = reliability(&con, b.start, b.end)?;
    let hourly = hourly(&con, b.start, b.end)?;
    let days = match period {
        Period::D7 => 7,
        Period::D30 => 30,
        _ => 14,
    };
    let daily = daily(&con, days)?;
    let series = live_series(&con)?;
    let recent = recent_requests(&con, b.start, b.end, 12)?;

    Ok(json!({
        "generatedAt": now,
        "period": period_raw,
        "label": period.label(),
        "range": {"start": b.start, "end": b.end},
        "summary": summary,
        "previous": previous,
        "live": live,
        "models": models,
        "projects": projects,
        "sessions": sessions,
        "tools": tools,
        "speed": speed,
        "reliability": reliability,
        "hourly": hourly,
        "daily": daily,
        "liveSeries": series,
        "recent": recent,
    }))
}
