//! A task's due date and slot.s are its deadline. Only explicit sessions reserve time.
use chrono::{NaiveDate, NaiveTime};
use serde_json::{json, Value};

pub fn day(input: &str) -> Option<String> {
    let d = NaiveDate::parse_from_str(input.trim(), "%d.%m.%Y")
        .or_else(|_| NaiveDate::parse_from_str(input.trim(), "%Y-%m-%d"))
        .ok()?;
    let iso = d.to_string();
    (iso.len() == 10).then_some(iso)
}

pub fn session(date: &str, start: &str, end: &str) -> Option<Value> {
    let time = |v: &str| NaiveTime::parse_from_str(v.trim(), "%H:%M").ok();
    let (a, b) = (time(start)?, time(end)?);
    let date = day(date)?;
    (a < b).then(
        || json!({"day":date,"s":a.format("%H:%M").to_string(),"e":b.format("%H:%M").to_string()}),
    )
}

pub fn sessions(layer: &Value) -> &[Value] {
    layer["sessions"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

pub fn planned(layer: &Value, date: &str) -> bool {
    layer["planDay"] == date || sessions(layer).iter().any(|b| b["day"] == date)
}

pub fn after_due(b: &Value, due: &str, time: &str) -> bool {
    let date = b["day"].as_str().unwrap_or("");
    !due.is_empty()
        && (date > due || (date == due && !time.is_empty() && b["e"].as_str().unwrap_or("") > time))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deadline_is_not_work() {
        let l = json!({"slot":{"s":"18:00","e":"19:00"}});
        assert!(!planned(&l, "2026-06-05"));
        assert!(sessions(&l).is_empty());
    }
    #[test]
    fn independent_days() {
        let mut l = json!({"planDay":"2026-06-01","sessions":[session("3.6.2026","9:00","11:00"),session("2026-06-04","15:00","17:00")]});
        assert!(planned(&l, "2026-06-03"));
        l["sessions"][1] = session("05.06.2026", "17:00", "18:01").unwrap();
        assert!(
            planned(&l, "2026-06-01") && planned(&l, "2026-06-03") && !planned(&l, "2026-06-04")
        );
        assert!(after_due(&l["sessions"][1], "2026-06-05", "18:00"));
        assert!(!after_due(&l["sessions"][1], "2026-06-05", ""));
        assert!(session("31.06.2026", "09:00", "10:00").is_none());
        assert!(session("01.06.2026", "09:00", "08:00").is_none());
    }
}
