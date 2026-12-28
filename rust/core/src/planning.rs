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

/// All-day events store an exclusive end. The editor displays the last included date.
pub fn event_fields(e: &Value) -> Option<(String, String, Option<(String, String)>, i64)> {
    if let Some(start) = e["start"]["date"].as_str() {
        let first = day(start)?;
        let last = e["end"]["date"]
            .as_str()
            .and_then(crate::dates::parse_ymd)
            .and_then(|d| d.pred_opt())
            .map(|d| d.to_string())
            .unwrap_or_else(|| first.clone());
        return Some((first.clone(), last.max(first), None, -1));
    }
    let dt = |field: &str| crate::calendar::local_dt(e[field]["dateTime"].as_str()?);
    let (a, b) = (dt("start")?, dt("end")?);
    Some((
        a.date().to_string(),
        b.date().to_string(),
        Some((a.format("%H:%M").to_string(), b.format("%H:%M").to_string())),
        (b - a).num_minutes(),
    ))
}

#[test]
fn existing_events_keep_dates_and_times() {
    let e = json!({"start":{"date":"2026-06-02"},"end":{"date":"2026-06-05"}});
    assert_eq!(
        event_fields(&e).unwrap(),
        ("2026-06-02".into(), "2026-06-04".into(), None, -1)
    );
    let e = json!({"start":{"dateTime":"2026-06-02T23:15:00Z"},"end":{"dateTime":"2026-06-03T00:45:00Z"}});
    let (_, _, slot, dur) = event_fields(&e).unwrap();
    assert!(slot.is_some());
    assert_eq!(dur, 90);
}

/// Records received from calendar imports are never mutated. An edit or tombstone
/// with the same stable key shadows the imported copy, even after another sync.
pub fn event_key(e: &Value) -> String {
    format!("{}|{}", crate::j::s(&e["calId"]), crate::j::s(&e["id"]))
}

pub fn calendar_events<'a>(
    imported: &'a [Value],
    local: &'a Value,
) -> impl Iterator<Item = &'a Value> {
    imported
        .iter()
        .filter(move |e| !local[event_key(e)].is_object())
        .chain(
            crate::j::o(local)
                .values()
                .filter(|v| v["gone"] != true)
                .map(|v| &v["event"]),
        )
        .filter(|e| e.is_object() && e["status"] != "cancelled")
}

#[test]
fn edits_and_deletes_survive_sync() {
    use crate::layer;
    let first = json!({"calId":"a","id":"1","summary":"Old"});
    let second = json!({"calId":"b","id":"1","summary":"Other"});
    let imported = [first.clone(), second];
    let mut store = layer::empty_layer();
    let mut edited = first.clone();
    edited["summary"] = json!("New");
    let key = event_key(&first);
    layer::touch(
        &mut store,
        "calendarEvents",
        &key,
        &json!({"event":edited}),
        1.,
    );
    let snapshot = store.clone();
    let titles = |v: &Value| {
        calendar_events(&imported, &v["calendarEvents"])
            .map(|e| e["summary"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(&store), vec![json!("Other"), json!("New")]);
    layer::touch(
        &mut store,
        "calendarEvents",
        &key,
        &json!({"gone":true,"event":null}),
        2.,
    );
    assert_eq!(
        titles(&layer::merge(&store, &snapshot).merged),
        vec![json!("Other")]
    );
    assert_eq!(imported[0]["summary"], "Old");
}

/// Resolve a Sputnik series in local time. Its editor always opens the source event.
// Calendar imports already contain individual occurrences. Only project Sputnik series.
pub fn next_birthday(event: &Value, today: &str) -> Value {
    use chrono::Datelike;
    if event["sputnikRepeat"]["every"] == "year"
        && event["extendedProperties"]["private"]["sputnik"] == "birthday" {
        if let (Some(now), Some(first)) = (crate::dates::parse_ymd(today),
            event["start"]["date"].as_str().and_then(crate::dates::parse_ymd)) {
            for year in now.year()..=now.year()+1 {
                let date = first.with_year(year).or_else(|| NaiveDate::from_ymd_opt(year,2,28));
                if let Some(d) = date.filter(|d| *d >= now) {
                    if let Some(item) = occurrence(event, &d.to_string()) { return item; }
                }
            }
        }
    }
    event.clone()
}

pub fn occurrence(e: &Value, date: &str) -> Option<Value> {
    use chrono::Datelike;
    let (a, b, slot, _) = event_fields(e)?;
    let start = crate::dates::parse_ymd(&a)?;
    let span = crate::dates::parse_ymd(&b)? - start;
    let day = crate::dates::parse_ymd(date)?;
    if day < start {
        return None;
    }
    let every = e["sputnikRepeat"]["every"].as_str()?;
    let mut at = day;
    while at >= start && day - at <= span {
        let matches = match every {
            "day" => true,
            "weekdays" => at.weekday().num_days_from_monday() < 5,
            "week" => at.weekday() == start.weekday(),
            "month" => at.day() == start.day(),
            "year" => at.month() == start.month() && (at.day() == start.day()
                || (start.month() == 2 && start.day() == 29 && at.day() == 28
                    && start.with_year(at.year()).is_none()
                    && e["extendedProperties"]["private"]["sputnik"] == "birthday")),
            _ => false,
        };
        if matches || at == start {
            let mut item = e.clone();
            if let Some((s, t)) = slot {
                let timestamp = |d: NaiveDate, time: &str| {
                    let dt = d.and_time(NaiveTime::parse_from_str(time, "%H:%M").ok()?);
                    Some(crate::reminders::iso(crate::reminders::local(dt)))
                };
                item["start"]["dateTime"] = json!(timestamp(at, &s)?);
                item["end"]["dateTime"] = json!(timestamp(at + span, &t)?);
            } else {
                item["start"]["date"] = json!(at.to_string());
                item["end"]["date"] = json!((at + span).succ_opt()?.to_string());
            }
            return Some(item);
        }
        at = at.pred_opt()?;
    }
    None
}

#[test]
fn weekly_event_keeps_identity_and_span() {
    let v = json!({"id":"one","sputnikRepeat":{"every":"week"},"start":{"date":"2026-06-02"},"end":{"date":"2026-06-04"}});
    assert!(occurrence(&v, "2026-06-08").is_none());
    let next = occurrence(&v, "2026-06-10").unwrap();
    assert_eq!(next["id"], "one");
    assert_eq!(next["start"]["date"], "2026-06-09");
    assert_eq!(next["end"]["date"], "2026-06-11");
}

#[test]
fn birthday_recurrence_preserves_series_and_observes_leap_day() {
    let v = json!({"id":"b","calId":"sputnik:personal","sputnikRepeat":{"every":"year"},
        "start":{"date":"2024-02-29"},"end":{"date":"2024-03-01"},
        "extendedProperties":{"private":{"sputnik":"birthday","sputnikGift":"7"}}});
    let next = next_birthday(&v, "2026-12-30");
    assert_eq!(next["start"]["date"], "2027-02-28");
    assert_eq!(next["end"]["date"], "2027-03-01");
    assert_eq!(event_key(&v),event_key(&next));
    assert_eq!(next_birthday(&v,"2028-02-28")["start"]["date"],"2028-02-29");
    assert_eq!(next_birthday(&v,"2028-02-29")["start"]["date"],"2028-02-29");
    assert_eq!(next["extendedProperties"]["private"]["sputnikGift"], "7");
}
