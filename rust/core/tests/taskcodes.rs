use serde_json::{json, Value};
use sputnik_core::{
    layer,
    taskcodes::{self, get, Pending, BOOK},
    workspace,
};

fn issue(book: &mut Value, scope: &str, name: &str, id: &str, at: i64) {
    let mut batch = Pending::default();
    batch.board(book, &json!([{"id":id,"title":"Test"}]), scope, name);
    batch.assign(book, at);
}

#[test]
fn series_survives_rename_move_delete_and_reload() {
    let mut book = json!({});
    issue(&mut book, "s:1", "Робот", "one", 1);
    issue(&mut book, "s:1", "Новое имя", "two", 2);
    issue(&mut book, "s:2", "Кино", "one", 3);
    issue(&mut book, "s:2", "Кино", "three", 4);
    assert_eq!(get(&book, "one"), "ROB-00001");
    assert_eq!(get(&book, "two"), "ROB-00002");
    assert_eq!(get(&book, "three"), "KIN-00001");
    let mut restored: Value = serde_json::from_str(&book.to_string()).unwrap();
    // В списке осталась только новая задача. Предыдущий номер не переиспользуется.
    issue(&mut restored, "s:1", "Новое имя", "four", 5);
    assert_eq!(get(&restored, "four"), "ROB-00003");
}

#[test]
fn rollout_uses_creation_order_across_boards_and_skips_placeholders() {
    let mut book = json!({});
    let mut batch = Pending::default();
    batch.board(
        &book,
        &json!([
            {"id":"a","created":"2025-02-02","title":"Later"},
            {"id":"tmp-local","title":"Offline"},
            {"id":"x","parent":"a","title":"Sub"},
            {"id":"deleted","title":"Trash","deleted":true}
        ]),
        "s:1",
        "Робот",
    );
    batch.board(
        &book,
        &json!([{"id":"z","created":"2025-01-01","title":"First"}]),
        "s:1",
        "Робот",
    );
    batch.assign(&mut book, 100);
    assert_eq!(book.as_object().unwrap().len(), 2);
    assert_eq!(get(&book, "z"), "ROB-00001");
    assert_eq!(get(&book, "a"), "ROB-00002");
}

#[test]
fn minimum_width_is_not_a_limit() {
    let mut book = json!({"old":{"scope":"s:1","code":"ROB-00999","t":2}});
    issue(&mut book, "s:1", "Name", "new", 3);
    assert_eq!(get(&book, "new"), "ROB-01000");
    book["old"]["code"] = json!("ROB-99999");
    issue(&mut book, "s:1", "Name", "more", 4);
    assert_eq!(get(&book, "more"), "ROB-100000");
    assert_eq!(taskcodes::normalize(" rob-100000 ").unwrap(), "ROB-100000");
    assert_eq!(taskcodes::normalize("rob-7").unwrap(), "ROB-00007");
    assert!(taskcodes::normalize("rob-0").is_none());
}

#[test]
fn separate_scopes_with_the_same_name_get_distinct_prefixes() {
    let mut book = json!({});
    issue(&mut book, "s:1", "Роботы", "a", 1);
    issue(&mut book, "p:1", "Роботы", "b", 2);
    issue(&mut book, "p:1", "Роботы", "c", 3);
    assert_ne!(get(&book, "a"), get(&book, "b"));
    assert_eq!(&get(&book, "b")[..3], &get(&book, "c")[..3]);
    assert!(get(&book, "b").ends_with("-00001"));
    assert!(get(&book, "c").ends_with("-00002"));
}

#[test]
fn offline_merge_is_symmetric_preserves_earlier_assignments_and_converges() {
    let mut left = layer::empty_layer();
    let mut right = left.clone();
    issue(&mut left[BOOK], "s:1", "Робот", "a", 10);
    issue(&mut right[BOOK], "s:1", "Робот", "b", 11);
    issue(&mut left[BOOK], "s:1", "Робот", "c", 12);
    let joined = layer::merge(&left, &right).merged;
    let other = layer::merge(&right, &left).merged;
    for id in ["a", "b", "c"] {
        assert_eq!(get(&joined[BOOK], id), get(&other[BOOK], id));
    }
    assert_eq!(get(&joined[BOOK], "a"), "ROB-00001");
    assert_eq!(get(&joined[BOOK], "c"), "ROB-00002");
    assert_eq!(get(&joined[BOOK], "b"), "ROB-00003");
    assert_eq!(layer::merge(&joined, &right).merged, joined);
    assert_eq!(layer::merge(&joined, &left).merged, joined);
    assert!(!layer::merge(&joined, &joined).local_changed);
}

#[test]
fn team_surface_uses_sphere_or_falls_back_to_project() {
    let mut doc = json!({"id":"p","title":"Спутник","surface":{
        "lists":[{"id":"a"},{"id":"b"},{"id":"c"},{"id":"d"}],
        "layer":{"spheres":{"s":{"name":"Робот"}},"lists":{"a":{"sphere":"s"},"b":{"sphere":"s"}}},
        "tasks":{"a":[{"id":"1","title":"A"}],"b":[{"id":"2","title":"B"}],
                 "c":[{"id":"3","title":"C"}],"d":[{"id":"4","title":"D"}]}
    }});
    doc["surface"] = workspace::surface(&doc);
    let book = &doc["surface"]["layer"]["cals"]["p"][BOOK];
    assert_eq!(get(book, "1"), "ROB-00001");
    assert_eq!(get(book, "2"), "ROB-00002");
    assert_eq!(get(book, "3"), "SPU-00001");
    assert_eq!(get(book, "4"), "SPU-00002");
    doc["title"] = json!("Renamed");
    doc["surface"]["tasks"]["d"] = json!([{"id":"5","title":"Next"}]);
    let updated = workspace::surface(&doc);
    assert_eq!(get(&updated["layer"]["cals"]["p"][BOOK], "5"), "SPU-00003");
}

#[test]
fn older_code_wins_after_a_second_device_indexes_the_same_task() {
    let mut left = layer::empty_layer();
    let mut right = left.clone();
    issue(&mut left[BOOK], "s:1", "Robot", "known", 10);
    issue(&mut right[BOOK], "s:1", "Renamed", "known", 11);
    let joined = layer::merge(&left, &right).merged;
    assert_eq!(get(&joined[BOOK], "known"), "ROB-00001");
    assert_eq!(layer::merge(&right, &joined).merged, joined);
}

#[test]
fn offline_prefix_conflict_keeps_separate_counters() {
    let mut left = layer::empty_layer();
    let mut right = left.clone();
    issue(&mut left[BOOK], "s:1", "Robot", "one", 10);
    issue(&mut right[BOOK], "s:2", "Robot", "two", 11);
    let joined = layer::merge(&left, &right).merged;
    assert_ne!(get(&joined[BOOK], "one"), get(&joined[BOOK], "two"));
    assert!(get(&joined[BOOK], "two").ends_with("-00001"));
    assert_eq!(layer::merge(&right, &joined).merged, joined);
}
