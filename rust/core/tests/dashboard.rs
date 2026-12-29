use serde_json::json;
use sputnik_core::dashboard::*;
#[test]
fn overlapping_and_overnight() {
    assert_eq!(
        load(
            540,
            1080,
            vec![(550, 650), (530, 590), (600, 630), (900, 1200), (830, 800)]
        ),
        (290, vec![(650, 900)])
    );
    assert_eq!(load(0, 60, vec![]), (0, vec![(0, 60)]));
    assert_eq!(load(0, 60, vec![(0, 30), (30, 60)]), (60, vec![]));
}
#[test]
fn custom_order_survives_new_modules() {
    let keys = ["a", "b", "c"];
    let mut rows = layout(&json!([{"key":"b"},{"key":"b"},{"key":"old"}]), &keys);
    change(&mut rows, "a", "hidden");
    change(&mut rows, "b", "fold");
    change(&mut rows, "c", "up");
    let r = layout(&json!(rows), &keys);
    assert_eq!(r.len(), 3);
    assert_eq!(r[1]["key"], "c");
    assert_eq!(r[0]["fold"], true);
    assert_eq!(r[2]["hidden"], true);
}

#[test]
fn map_reorders_only_the_selected_column_and_keeps_preferences() {
    let keys = ["late", "lists", "active", "blocked", "due"];
    let mut rows = layout(&json!([]), &keys);
    change(&mut rows, "late", "fold");
    change(&mut rows, "blocked", "hidden");
    assert_eq!(neighbor(&rows, 0, false, true), None);
    assert_eq!(neighbor(&rows, 0, true, true), Some(3));
    assert_eq!(neighbor(&rows, 0, true, false), Some(1));
    change(&mut rows, "late", "map-down");
    change(&mut rows, "lists", "map-up");
    let restored = layout(&json!(rows), &keys);
    assert_eq!(restored[0]["key"], "blocked");
    assert_eq!(restored[0]["hidden"], true);
    assert_eq!(restored[1]["key"], "lists");
    assert_eq!(restored[2]["key"], "active");
    assert_eq!(restored[3]["key"], "late");
    assert_eq!(restored[3]["fold"], true);
    change(&mut rows, "late", "map-up");
    assert_eq!(rows[0]["key"], "late");
}

#[test]
fn today_counts_only_intervals_in_the_full_day() {
    let point = timed_span("2026-03-01T13:30:00", "", "2026-03-01").unwrap();
    assert_eq!(point, (810, 810));
    assert_eq!(timed_span("2026-03-01T13:30:00", "", "2026-03-02"), None);
    let call = (850, 880);
    let due = (1020,1020);
    assert_eq!(load(0,1440,vec![point,call,due]).0,30);
    assert_eq!(load(0,1440,vec![point,call,due,(870,900),(420,450),(1260,1320)]).0,140);
}
