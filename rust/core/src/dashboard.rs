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
pub fn change(rows: &mut [Value], key: &str, action: &str) {
    let Some(i) = rows.iter().position(|v| v["key"] == key) else {
        return;
    };
    match action {
        "up" if i > 0 => rows.swap(i, i - 1),
        "down" if i + 1 < rows.len() => rows.swap(i, i + 1),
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
