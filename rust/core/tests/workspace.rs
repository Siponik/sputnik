use serde_json::{json, Value};
use sputnik_core::workspace::*;
fn send(data: &mut Value, who: &str, mut cmd: Value) -> Result<(), String> {
    cmd["project"] = json!("p");
    cmd["request"] = json!(format!("r{}", data["queue"].as_array().unwrap().len()));
    enqueue(data, cmd, who, 123)
}
const OWNER: &str = "a@example.org";
const EDITOR: &str = "b@example.org";
fn fixture() -> Value {
    let mut d = json!({"docs":{},"queue":[]});
    send(&mut d, OWNER, json!({"type":"create","title":"Game"})).unwrap();
    send(
        &mut d,
        OWNER,
        json!({"type":"member","email":EDITOR,"role":"editor"}),
    )
    .unwrap();
    send(
        &mut d,
        OWNER,
        json!({"type":"task","title":"Mine","list":"p","task":"t"}),
    )
    .unwrap();
    d
}
#[test]
fn handoff_and_rework_are_sequential() {
    let mut d = fixture();
    send(&mut d,OWNER,json!({"type":"process","task":"t","title":"Game","steps":[{"title":"Art","discipline":"A","assignee":OWNER},{"title":"Code","discipline":"B","assignee":EDITOR}]})).unwrap();
    let finish = json!({"type":"finish","task":"t","index":0,"link":"https://example.org"});
    let before = d.clone();
    assert!(send(&mut d, EDITOR, finish.clone()).is_err());
    assert_eq!(before, d);
    send(&mut d, OWNER, finish.clone()).unwrap();
    assert!(send(&mut d, OWNER, finish).is_err());
    let history = &d["docs"]["p"]["tasks"][0]["history"];
    assert_eq!(history[1]["to"], EDITOR);
    let mut back = json!({"type":"return","task":"t","index":1,"target":0});
    assert!(send(&mut d, EDITOR, back.clone()).is_err());
    back["result"] = json!("Fix UV");
    send(&mut d, EDITOR, back).unwrap();
    assert_eq!(active(&d["docs"]["p"]["tasks"][0]), Some(0));
    assert_eq!(d["docs"]["p"]["tasks"][0]["history"][2]["result"], "Fix UV");
}
#[test]
fn receipts_keep_later_offline_edits() {
    let mut d = fixture();
    assert!(!acknowledge(&mut d, &json!({"id":"q","rev":1})));
    assert!(acknowledge(&mut d, &json!({"id":"p","rev":1})));
    assert_eq!(d["docs"]["p"]["tasks"][0]["title"], "Mine");
    assert_eq!(d["queue"][0]["rev"], 1);
    assert!(!acknowledge(&mut d, &json!({"id":"p","rev":1})));
}
#[test]
fn isolation_and_roles() {
    let mut d = fixture();
    assert!(send(
        &mut d,
        EDITOR,
        json!({"type":"member","email":OWNER,"role":"remove"})
    )
    .is_err());
    send(
        &mut d,
        OWNER,
        json!({"type":"member","email":EDITOR,"role":"viewer"}),
    )
    .unwrap();
    for who in [EDITOR, "outsider"] {
        assert!(send(&mut d, who, json!({"type":"done","task":"t"})).is_err())
    }
    assert!(send(
        &mut d,
        OWNER,
        json!({"type":"task","list":"other","task":"t2","title":"Wrong"})
    )
    .is_err());
    for i in 0..8 {
        send(
            &mut d,
            OWNER,
            json!({"type":"member","email":format!("u{i}@example.org"),"role":"viewer"}),
        )
        .unwrap();
    }
    assert!(send(
        &mut d,
        OWNER,
        json!({"type":"member","email":"extra@example.org","role":"editor"})
    )
    .is_err());
}

#[test]
fn conflicts_do_not_hold_back_other_projects() {
    let mut d = json!({"docs":{"p":{"title":"local"},"q":{"title":"later"}},"queue":[
        {"project":"p","rev":1}, {"project":"q","rev":0},
        {"project":"p","rev":2}, {"project":"r","rev":3}, {"project":"q","rev":1}
    ]});
    let blocked = |k: &str| k == "p" || k == "r";
    assert!(select_pending(&mut d, blocked));
    assert!(acknowledge(&mut d, &json!({"id":"q","rev":1})));
    assert_eq!(d["docs"]["q"]["title"], "later");
    assert!(select_pending(&mut d, blocked));
    assert!(acknowledge(&mut d, &json!({"id":"q","rev":2})));
    let before = d.clone();
    assert!(!select_pending(&mut d, blocked));
    assert_eq!(d, before);
    assert_eq!(d["docs"]["p"]["title"], "local");
    assert_eq!(d["queue"], json!([
        {"project":"p","rev":1}, {"project":"p","rev":2}, {"project":"r","rev":3}
    ]));
}

#[test]
fn existing_project_opens_in_regular_board_and_calendar() {
    let doc=json!({"id":"p","rev":1,"people":{"me":"owner"},"lists":[{"id":"l","title":"Art","kind":"pipeline"}],
        "tasks":[{"id":"t","source":"l","title":"Model","places":{"l":1},"steps":[{"title":"Stage","assignee":"me","due":"2026-12-19"}]}],
        "events":[{"id":"e","date":"2026-12-31","title":"Review"}]});
    let mut board=surface(&doc);
    assert_eq!(board["tasks"]["sh:l"][0]["title"],"Model");
    assert_eq!(board["layer"]["tasks"]["t"]["who"],"me");
    assert_eq!(board["layer"]["lists"]["sh:l"]["template"],"asset3d");
    assert_eq!(board["events"][0]["end"]["date"],"2027-01-01");
    board["layer"]["settings"]=json!({"secret":"private"});
    board["layer"]=board_layer(&board["layer"]);
    assert!(!board.to_string().contains("private"));
    let (saved,_)=prepare(&doc,json!({"type":"surface","project":"p","request":"r","surface":board}),"me",3).unwrap();
    assert_eq!(surface(&saved),board);
}
