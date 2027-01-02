//! Offline projection of Worker commands. The server validates every change and owns revisions.
use crate::{j::*, t};
pub fn active(t: &Value) -> Option<usize> {
    a(&t["steps"]).iter().position(|v| v["finished"].is_null())
}
pub fn selected<'a>(doc: &'a Value, id: &str) -> Option<&'a Value> {
    a(&doc["tasks"]).iter().find(|x| x["id"] == id)
}
pub fn can_edit(role: &str) -> bool {
    matches!(role, "owner" | "admin" | "editor")
}
pub fn manage(role: &str) -> bool {
    matches!(role, "owner" | "admin")
}
pub fn prepare(
    old: &Value,
    mut cmd: Value,
    user: &str,
    now: i64,
) -> Result<(Value, Value), String> {
    let fail = || t!("Проверь поля и права доступа").to_string();
    let mut doc = old.clone();
    let rev = old["rev"].as_u64().unwrap_or_default();
    cmd["rev"] = json!(rev);
    let kind = s(&cmd["type"]);
    let project = s(&cmd["project"]);
    if user.is_empty() || project.is_empty() || s(&cmd["request"]).is_empty() {
        return Err(fail());
    }
    let role = s(&old["people"][user]);
    if kind != "create" && (old["id"] != project || !can_edit(role)) {
        return Err(fail());
    }
    let title = s(&cmd["title"]).trim();
    if matches!(kind, "create" | "task" | "list" | "process" | "event")
        && (title.is_empty() || title.encode_utf16().count() > 160)
    {
        return Err(fail());
    }
    match kind {
        "renameSpace" if role == "owner" && !title.is_empty()
            && title.chars().count() <= 40 && !title.chars().any(char::is_control) => {
            doc["title"] = json!(title);
        }
        "create" if old.is_null() => {
            doc = json!({"id":project,"title":title,"people":{(user):"owner"},"templates":[],"tasks":[],"inviteOnly":cmd["inviteOnly"],"icon":cmd["icon"],"lists":[{"id":project,"title":"Основная доска","kind":"board"}]})
        }
        "surface" if cmd["surface"]["lists"].is_array() && cmd["surface"]["tasks"].is_object() => {
            doc["surface"] = cmd["surface"].clone();
        }
        "event" => {
            let date = s(&cmd["date"]);
            if date.len() != 10 || chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .map(|d| d.to_string()).as_deref() != Ok(date)
                || a(&old["events"]).iter().any(|e| e["id"] == cmd["event"]) {
                return Err(t!("Укажи дату в формате ГГГГ-ММ-ДД").into());
            }
            if doc["events"].is_null() { doc["events"] = json!([]); }
            doc["events"].as_array_mut().ok_or_else(fail)?
                .push(json!({"id":cmd["event"],"date":date,"title":title}));
        }
        "removeEvent" => {
            let events = doc["events"].as_array_mut().ok_or_else(fail)?;
            let index = events.iter().position(|e|e["id"]==cmd["event"]).ok_or_else(fail)?;
            events.remove(index);
        }
        "member" => {
            let email = s(&cmd["email"]);
            let next = s(&cmd["role"]);
            if !manage(role)
                || email == user
                || !email.contains('@')
                || email.contains(char::is_whitespace)
                || email.len() > 254
                || email.is_empty()
                || old["people"][email] == "owner"
                || role != "owner" && (next == "admin" || old["people"][email] == "admin")
            {
                return Err(fail());
            }
            let people = doc["people"].as_object_mut().ok_or_else(fail)?;
            if next == "remove" {
                people.remove(email);
            } else if matches!(next, "viewer" | "editor" | "admin") {
                people.insert(email.into(), json!(next));
            } else {
                return Err(fail());
            }
            if people.len() > 10 {
                return Err(t!("В сфере может быть до 10 участников").into());
            }
            if matches!(next, "remove" | "viewer") {
                for section in ["tasks", "templates"] {
                    for x in doc[section].as_array_mut().ok_or_else(fail)? {
                        for step in x["steps"].as_array_mut().ok_or_else(fail)? {
                            if step["assignee"] == email && step["finished"].is_null() {
                                step["assignee"] = json!("")
                            }
                        }
                    }
                }
            }
        }
        "list" if matches!(s(&cmd["kind"]), "board" | "stickers" | "pipeline") => {
            doc["lists"]
                .as_array_mut()
                .ok_or_else(fail)?
                .push(json!({"id":cmd["list"],"title":title,"kind":cmd["kind"]}));
        }
        "task"
            if a(&old["lists"]).iter().any(|l| l["id"] == cmd["list"])
                && selected(old, s(&cmd["task"])).is_none() =>
        {
            doc["tasks"]
                .as_array_mut()
                .ok_or_else(fail)?
                .push(json!({"id":cmd["task"],"source":cmd["list"],"title":title,
            "places":{(s(&cmd["list"])):0},"steps":[],"history":[],"done":false}));
        }
        _ => {
            let task = doc["tasks"]
                .as_array_mut()
                .ok_or_else(fail)?
                .iter_mut()
                .find(|x| x["id"] == cmd["task"])
                .ok_or_else(fail)?;
            let i = cmd["index"].as_u64().unwrap_or(0) as usize;
            let assignee = s(&cmd["assignee"]);
            let steps = a(&task["steps"]);
            let current = active(task);
            let stage = steps.get(i).cloned().unwrap_or_default();
            match kind {
                "done" if steps.is_empty() => task["done"] = json!(task["done"] != true),
                "process" if steps.is_empty() && task["done"] != true => {
                    let incoming = a(&cmd["steps"]);
                    if !(1..=32).contains(&incoming.len())
                        || title.encode_utf16().count() > 80
                        || incoming.iter().any(|v| {
                            v["finished"].is_object()
                                || s(&v["title"]).trim().is_empty()
                                || s(&v["discipline"]).is_empty()
                                || !s(&v["assignee"]).is_empty()
                                    && !can_edit(s(&old["people"][s(&v["assignee"])]))
                        })
                    {
                        return Err(fail());
                    }
                    task["steps"] = cmd["steps"].clone();
                    task["process"] = json!(title);
                }
                "assign"
                    if stage.is_object()
                        && stage["finished"].is_null()
                        && can_edit(s(&old["people"][assignee]))
                        && (manage(role)
                            || stage["assignee"] == user
                            || stage["assignee"] == "" && assignee == user) =>
                {
                    task["steps"][i]["assignee"] = json!(assignee);
                }
                "finish" | "return" | "skip" if current == Some(i) && stage["assignee"] == user => {
                    let link = s(&cmd["link"]);
                    if !link.is_empty()
                        && !(link.starts_with("https://") || link.starts_with("http://"))
                        || link.encode_utf16().count() > 1000
                        || s(&cmd["result"]).encode_utf16().count() > 2000
                    {
                        return Err(fail());
                    }
                    if kind == "return" {
                        let target = cmd["target"].as_u64().ok_or_else(fail)? as usize;
                        if target >= i || s(&cmd["result"]).trim().is_empty() {
                            return Err(t!("Укажи причину возврата").into());
                        }
                        for n in target..i {
                            task["steps"][n]
                                .as_object_mut()
                                .ok_or_else(fail)?
                                .remove("finished");
                        }
                    } else {
                        if kind == "skip" && stage["optional"] != true {
                            return Err(fail());
                        }
                        task["steps"][i]["finished"] =
                            json!({"by":user,"at":now,"skipped":kind=="skip"});
                        task["done"] = json!(active(task).is_none());
                    }
                }
                _ => return Err(fail()),
            }
            if kind != "done" {
                let next = active(task)
                    .map(|k| text(&task["steps"][k]["assignee"]))
                    .unwrap_or_default();
                let entry = json!({"type":kind,"stage":task["steps"][i]["title"],"actor":user,"to":next,"at":now,
                "result":text(&cmd["result"]),"link":text(&cmd["link"]),"request":cmd["request"]});
                task["history"].as_array_mut().ok_or_else(fail)?.push(entry);
            }
        }
    }
    doc["rev"] = json!(rev + 1);
    if doc.to_string().len() >= 1_500_000 || cmd.to_string().len() >= if cmd["type"]=="surface" {1_500_000} else {64000} {
        return Err(t!("Превышен размер данных пространства").into());
    }
    Ok((doc, cmd))
}

pub fn enqueue(data: &mut Value, cmd: Value, user: &str, now: i64) -> Result<(), String> {
    let key = text(&cmd["project"]);
    let (doc, cmd) = prepare(&data["docs"][&key], cmd, user, now)?;
    data["queue"]
        .as_array_mut()
        .ok_or_else(|| t!("Ошибка очереди").to_string())?
        .push(cmd);
    data["docs"][key] = doc;
    Ok(())
}
pub fn acknowledge(data: &mut Value, server: &Value) -> bool {
    let queue = a(&data["queue"]);
    let Some(cmd) = queue.first() else {
        return false;
    };
    let project = text(&cmd["project"]);
    if server["id"] != project
        || server["rev"].as_u64().unwrap_or(0) <= cmd["rev"].as_u64().unwrap_or(0)
    {
        return false;
    }
    if !queue[1..].iter().any(|x| x["project"] == project) {
        data["docs"][&project] = server.clone();
    }
    data["queue"].as_array_mut().unwrap().remove(0);
    true
}

/// Move only the first sendable command to the front of a working copy.
/// Acknowledging it leaves the relative order of every remaining command intact.
pub fn select_pending(data: &mut Value, blocked: impl Fn(&str) -> bool) -> bool {
    let Some(queue) = data["queue"].as_array_mut() else {
        return false;
    };
    let Some(i) = queue.iter().position(|cmd| !blocked(s(&cmd["project"]))) else {
        return false;
    };
    queue[..=i].rotate_right(1);
    true
}

/// Adapt the original workspace document lazily. Reading a board never migrates it.
pub fn surface(doc: &Value) -> Value {
    let mut surface = raw_surface(doc);
    crate::taskcodes::team(&mut surface, s(&doc["id"]), s(&doc["title"]));
    surface
}

fn raw_surface(doc: &Value) -> Value {
    if doc["surface"].is_object() {
        return doc["surface"].clone();
    }
    let mut layer = crate::layer::empty_layer();
    let mut lists = vec![];
    let mut tasks = json!({});
    for list in a(&doc["lists"]) {
        let id = crate::sharedcore::list_id(s(&list["id"]));
        let template = match s(&list["kind"]) {
            "pipeline" => "asset3d",
            "stickers" => "personal",
            "list" => "study",
            _ => "work",
        };
        lists.push(json!({"id":id,"title":list["title"]}));
        layer["lists"][&id] = json!({"template":template});
        tasks[&id] = json!([]);
    }
    for task in a(&doc["tasks"]) {
        let source = crate::sharedcore::list_id(s(&task["source"]));
        let id = s(&task["id"]);
        let mut row = json!({"id":id,"title":task["title"],"status":if task["done"]==true {"completed"} else {"needsAction"}});
        let mut meta = json!({"placements":{}});
        for (key,col) in o(&task["places"]) {
            let board = crate::sharedcore::list_id(key);
            let shape = crate::templates::board_of(&board,&layer);
            let status = &shape["cols"][col.as_u64().unwrap_or(0) as usize]["id"];
            if board == source { meta["status"] = status.clone(); }
            else { meta["placements"][board] = json!({"pin":true,"status":status}); }
        }
        if let Some(i) = active(task) {
            let step = &task["steps"][i];
            meta["who"] = step["assignee"].clone();
            if !s(&step["due"]).is_empty() { row["due"] = json!(crate::dates::ymd_to_due(s(&step["due"]))); }
        }
        if !a(&task["steps"]).is_empty() {
            row["notes"] = json!(a(&task["steps"]).iter().map(|step|
                format!("{} {}", if step["finished"].is_null() {"☐"} else {"✓"}, s(&step["title"])))
                .collect::<Vec<_>>().join("\n"));
        }
        if let Some(rows) = tasks[&source].as_array_mut() { rows.push(row); }
        layer["tasks"][id] = meta;
    }
    let events: Vec<_> = a(&doc["events"]).iter().filter_map(|e| {
        let day = crate::dates::parse_ymd(s(&e["date"]))?;
        let end = crate::dates::ymd(crate::dates::add_days(day,1));
        Some(json!({"id":e["id"],"calId":doc["id"],"summary":e["title"],"start":{"date":e["date"]},"end":{"date":end}}))
    }).collect();
    json!({"lists":lists,"tasks":tasks,"events":events,"layer":board_layer(&layer)})
}

/// Explicitly exclude account settings, private notes, habits and credentials.
pub fn board_layer(layer: &Value) -> Value {
    let mut out = json!({});
    for section in ["lists","tasks","spheres","templates","templatesEdit","cals","eventLinks"] {
        if layer[section].is_object() {
            out[section] = layer[section].clone();
        }
    }
    out
}

#[test]
fn shared_surface_has_only_object_sections_and_preserves_links() {
    let mut layer = crate::layer::empty_layer();
    let empty = board_layer(&layer);
    assert!(o(&empty).values().all(Value::is_object));
    assert!(!o(&empty).contains_key("eventLinks"));
    layer["eventLinks"] = json!({"meeting":{"sphere":"work"}});
    assert_eq!(board_layer(&layer)["eventLinks"], layer["eventLinks"]);
}

#[test]
fn rename_is_owner_only_and_preserves_the_board() {
    let old = json!({"id":"p","rev":4,"title":"Before","people":{"a":"owner","b":"admin"},
                     "surface":{"tasks":{"list":[]}}});
    let cmd = json!({"type":"renameSpace","project":"p","request":"r","title":" After "});
    assert!(prepare(&old,cmd.clone(),"b",0).is_err());
    let (new,queued) = prepare(&old,cmd,"a",0).unwrap();
    assert_eq!(new["title"],"After");
    assert_eq!(new["surface"],old["surface"]);
    assert_eq!(queued["rev"],4);
    assert_eq!(new["rev"],5);
}
