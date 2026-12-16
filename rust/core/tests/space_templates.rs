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
