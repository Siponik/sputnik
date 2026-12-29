//! Per-user layout. Unknown and duplicate keys never create duplicate modules.
use crate::j::*;
pub fn layout(saved: &Value, keys: &[&str]) -> Vec<Value> {
    let mut result = vec![];
    for key in a(saved)
        .iter()
        .map(|r| s(&r["key"]))
        .chain(keys.iter().copied())
    {
        if !keys.contains(&key) || result.iter().any(|r: &Value| r["key"] == key) {
            continue;
        }
        let row = a(saved)
            .iter()
            .find(|r| r["key"] == key)
            .unwrap_or(&Value::Null);
        result.push(json!({"key":key,"hidden":row["hidden"]==true,"fold":row["fold"]==true}));
    }
    result
}
/// Column on the wide sphere map. A compact list uses the same saved order.
pub fn lane(key: &str) -> i32 {
    match key {
        "lists" | "events" | "activity" => 0,
        "progress" | "active" => 1,
        _ => 2,
    }
}

/// Adjacent block in the displayed order, skipping other columns on a wide map.
pub fn neighbor(rows: &[Value], i: usize, down: bool, map: bool) -> Option<usize> {
    let column = lane(s(&rows.get(i)?["key"]));
    let matches = |j: &usize| !map || lane(s(&rows[*j]["key"])) == column;
    if down {
        (i + 1..rows.len()).find(matches)
    } else {
        (0..i).rev().find(matches)
    }
}

pub fn change(rows: &mut [Value], key: &str, action: &str) {
    let Some(i) = rows.iter().position(|v| v["key"] == key) else {
        return;
    };
    match action {
        "up" | "down" | "map-up" | "map-down" => {
            if let Some(j) = neighbor(rows, i, action.ends_with("down"), action.starts_with("map-")) {
                rows.swap(i, j);
            }
        }
        "hidden" | "fold" => rows[i][action] = json!(rows[i][action] != true),
        _ => {}
    }
}
/// Half-open intervals, clipped to the selected window. No double-counting overlaps.
pub fn load(start: i64, end: i64, mut slots: Vec<(i64, i64)>) -> (i64, Vec<(i64, i64)>) {
    slots.sort_unstable();
    let mut at = start;
    let mut free = vec![];
    let mut busy = 0;
    for (a, b) in slots {
        let (a, b) = (a.max(at), b.min(end));
        if b <= a {
            continue;
        }
        if a > at {
            free.push((at, a))
        }
        busy += b - a;
        at = b;
    }
    if at < end {
        free.push((at, end))
    }
    (busy, free)
}

/// Portion of a local calendar event in one day. The end at midnight is exclusive.
pub fn timed_span(start: &str, end: &str, day: &str) -> Option<(i64, i64)> {
    let midnight = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .ok()?
        .and_hms_opt(0, 0, 0)?;
    let start = crate::calendar::local_dt(start)?;
    // Keep an event without an end visible as a point, never as booked time.
    let Some(end) = crate::calendar::local_dt(end).filter(|end| *end > start) else {
        let minute = (start - midnight).num_seconds();
        return (0..86400).contains(&minute).then_some((minute / 60, minute / 60));
    };
    let a = (start - midnight).num_seconds().max(0);
    let b = (end - midnight).num_seconds().min(86400);
    (a < b).then_some((a / 60, (b + 59) / 60))
}

#[test]
fn midnight_is_exclusive() {
    let span = |date| timed_span("2026-03-01T22:30:00", "2026-03-03T00:00:00", date);
    assert_eq!(span("2026-03-01"), Some((1350, 1440)));
    assert_eq!(span("2026-03-02"), Some((0, 1440)));
    assert_eq!(span("2026-03-03"), None);
}
