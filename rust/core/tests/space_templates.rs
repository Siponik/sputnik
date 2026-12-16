use serde_json::json;
use sputnik_core::{
    space_templates::{plan, NAMES},
    templates::board_of,
};

#[test]
fn plans_round_trip_through_existing_list_records() {
    assert!(plan(0).unwrap().selected().is_empty());
    assert!(plan(NAMES.len()).is_none());
    for i in 1..NAMES.len() {
        let p = plan(i).unwrap();
        assert!(!p.lists.is_empty());
        for list in p.selected() {
            let board = board_of("x", &json!({"lists":{"x":list.settings}}));
            for key in ["view", "cols", "labels", "fields"] {
                assert_eq!(board[key], list.settings[key], "{} {key}", list.title);
            }
            if board["view"] == "pipe" {
                assert!(!board["fields"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("subtasks")));
                assert_eq!(
                    board["cols"].as_array().unwrap().last().unwrap()["id"],
                    "done"
                );
            }
        }
    }
}

#[test]
fn game_keeps_order_and_excludes_disabled_lists() {
    let mut p = plan(1).unwrap();
    let kinds: Vec<_> = p
        .lists
        .iter()
        .map(|l| l.settings["view"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["kanban", "pipe", "pipe", "pipe", "pipe", "kanban", "stickers"]
    );
    assert_eq!(p.lists[4].settings["cols"][0]["id"], "rig");
    p.lists[4].enabled = false;
    let selected = p.selected();
    assert_eq!(selected.len(), 6);
    assert_eq!(selected[4].settings["template"], "work");
    assert_eq!(plan(1).unwrap().selected().len(), 7);
}

use sputnik_core::space_templates::create_personal_lists;
#[test]
fn failed_batch_rolls_back_only_returned_ids_and_reports_leftovers() {
    let mut removed = vec![];
    let mut count = 0;
    let err = create_personal_lists(
        sputnik_core::space_templates::plan(1).unwrap().selected(),
        |title| {
            count += 1;
            if count == 3 {
                Err("offline".into())
            } else {
                Ok(json!({"id":count.to_string(),"title":title}))
            }
        },
        |id| {
            removed.push(id.to_owned());
            id != "2"
        },
    )
    .unwrap_err();
    assert_eq!(removed, ["2", "1"]);
    assert_eq!(count, 3);
    assert!(err.contains("3D") && err.contains("offline"));
}

#[test]
fn incomplete_response_never_deletes_by_title() {
    let mut calls = 0;
    let err = create_personal_lists(
        plan(1).unwrap().selected(),
        |title| {
            calls += 1;
            Ok(json!({"title":title}))
        },
        |_| panic!("no confirmed id"),
    )
    .unwrap_err();
    assert_eq!(calls, 1);
    assert!(err.contains(&plan(1).unwrap().lists[0].title));
}

#[test]
fn successful_batch_keeps_each_selected_shape() {
    let mut p = plan(1).unwrap();
    p.lists[1].enabled = false;
    let rows = create_personal_lists(
        p.selected(),
        |title| Ok(json!({"title":title,"id":format!("id-{title}")})),
        |_| panic!("unexpected rollback"),
    )
    .unwrap();
    assert_eq!(rows.len(), 6);
    for ((row, settings), list) in rows.iter().zip(p.selected()) {
        assert_eq!(row["title"], list.title);
        assert_eq!(settings, &list.settings);
    }
}
