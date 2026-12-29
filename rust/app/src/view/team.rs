use super::*;
use crate::{state::team::uid, TeamStep};
use sputnik_core::{templates, workspace as ws};
#[derive(Default)]
pub struct View {
    pub open: bool,
    pub project: String,
    pub list: String,
    pub task: String,
    pub members: bool,
    pub calendar: bool,
}
fn opt(id: &str, title: &str, hint: &str, on: bool) -> Opt {
    Opt {
        id: ss(id),
        label: ss(title),
        hint: ss(hint),
        on,
        ..Default::default()
    }
}
fn presets(doc: &Value) -> Vec<Value> {
    let mut list = a(&doc["templates"]).to_vec();
    for key in ["asset3d", "flow-code", "flow-ui", "flow-game", "work"] {
        let p = templates::template_of(&json!(key), &json!({}));
        let name = if key == "work" {
            t!("Исправление бага")
        } else {
            s(&p["name"])
        };
        let steps: Vec<_> = a(&p["cols"])
            .iter()
            .filter(|c| c["id"] != "done")
            .map(|c| {
                json!({
                    "title":c["name"],"discipline":name,"optional":false,"assignee":"","due":""
                })
            })
            .collect();
        list.push(json!({"title":name,"steps":steps}));
    }
    list
}
pub(super) fn role(key: &str) -> &'static str {
    match key {
        "owner" => t!("Владелец"),
        "admin" => t!("Администратор"),
        "editor" => t!("Редактор"),
        "viewer" => t!("Наблюдатель"),
        _ => t!("Убрать"),
    }
}
fn history(x: &Value) -> Opt {
    let verb = match s(&x["type"]) {
        "finish" => t!("Передано"),
        "return" => t!("Возврат"),
        "assign" => t!("Назначение"),
        "skip" => t!("Пропущено"),
        _ => t!("Процесс"),
    };
    let date = chrono::DateTime::from_timestamp_millis(n(&x["at"]).unwrap_or(0.) as i64)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%d.%m %H:%M")
                .to_string()
        })
        .unwrap_or_default();
    let mut parts = vec![s(&x["actor"]), s(&x["to"]), s(&x["result"]), s(&x["link"])];
    parts.retain(|p| !p.is_empty());
    opt(
        s(&x["link"]),
        &format!("{date} · {verb} · {}", s(&x["stage"])),
        &parts.join(" · "),
        false,
    )
}
fn conflict_version(doc: &Value, id: &str) -> String {
    let mut parts = vec![s(&doc["title"])];
    if !id.is_empty() {
        if let Some(task) = ws::selected(doc, id) {
            parts.push(s(&task["title"]));
            if let Some(i) = ws::active(task) {
                let step = &task["steps"][i];
                parts.extend([s(&step["title"]), s(&step["assignee"])]);
            } else if task["done"] == true {
                parts.push(t!("Готово"));
            }
        } else {
            parts.push("—");
        }
    }
    parts.retain(|v| !v.is_empty());
    if parts.is_empty() {
        "—".into()
    } else {
        parts.join(" · ")
    }
}

pub(super) fn display_account(id: &str) -> &str {
    id.strip_suffix("@sputnik.invalid").unwrap_or(id)
}

pub fn render(app: &App, u: &mut Ui, g: &S) {
    let view = &mut u.team;
    g.set_team_open(view.open);

    let state = &app.team;
    let email = state.email.as_str();
    g.set_team_email(ss(display_account(email)));
    g.set_team_busy(state.busy);
    g.set_team_status(ss(&state.status));
    if !view.open {
        return;
    }

    let queue = a(&state.data()["queue"]);
    g.set_team_pending(queue.len() as i32);
    if let (Some(error), Some(cmd)) = (&state.conflict, queue.first()) {
        let project = s(&cmd["project"]);
        let id = s(&cmd["task"]);
        let server = &error["doc"];
        let local = &state.data()["docs"][project];
        let count = queue.iter().filter(|c| c["project"] == project).count();
        g.set_team_conflict(ss(t!("Затронуто правок в этом пространстве: {}", count)));
        g.set_team_local_version(ss(conflict_version(local, id)));
        g.set_team_remote_version(ss(conflict_version(server, id)));
        let record = ws::selected(server, id).unwrap_or(&server["title"]);
        g.set_team_details(ss(format!(
            "{}\n{cmd:#}\n{}\n{record:#}",
            s(&error["error"]),
            t!("На сервере")
        )));
    } else {
        g.set_team_conflict(ss(""));
        g.set_team_details(ss(""));
        g.set_team_local_version(ss(""));
        g.set_team_remote_version(ss(""));
    }
    let docs = o(&state.data()["docs"]);
    if let Some(id) = state.focus.as_ref().filter(|id| docs.contains_key(*id)) {
        if &view.project != id {
            view.project = id.clone();
            view.list.clear();
            view.task.clear();
            view.calendar = false;
            view.members = false;
        }
    }
    if !docs.contains_key(&view.project) {
        view.project = docs.keys().next().cloned().unwrap_or_default();
        view.list.clear();
        view.task.clear();
    }
    let doc = &state.data()["docs"][&view.project];
    let my = s(&doc["people"][email]);
    g.set_team_owner(my == "owner");
    g.set_team_calendar(view.calendar);
    let mut events = a(&doc["events"]).iter().collect::<Vec<_>>();
    events.sort_by_key(|e| s(&e["date"]));
    g.set_team_events(model(
        events
            .into_iter()
            .map(|e| opt(s(&e["id"]), s(&e["title"]), s(&e["date"]), false))
            .collect(),
    ));
    let invite = state
        .invite
        .as_ref()
        .filter(|(id, _, _)| id == &view.project && my == "owner");
    g.set_team_code(ss(invite
        .map(|(_, _, code)| code.as_str())
        .unwrap_or_default()));
    g.set_team_code_role(ss(invite.map(|(_, key, _)| role(key)).unwrap_or_default()));
    g.set_team_manage(ws::manage(my));
    g.set_team_edit(ws::can_edit(my));
    g.set_team_members(view.members);
    g.set_team_spaces(model(
        docs.iter()
            .map(|(id, d)| {
                opt(
                    id,
                    s(&d["title"]),
                    role(s(&d["people"][email])),
                    *id == view.project,
                )
            })
            .collect(),
    ));
    let lists = a(&doc["lists"]);
    if !lists.iter().any(|l| l["id"] == view.list) {
        view.list = lists.first().map(|l| text(&l["id"])).unwrap_or_default()
    }
    g.set_team_lists(model(
        lists
            .iter()
            .map(|l| opt(s(&l["id"]), s(&l["title"]), "", l["id"] == view.list))
            .collect(),
    ));
    let people = o(&doc["people"]);
    g.set_team_avatars(model(people.keys().map(|id| {
        let icon = if id == email { app.setting("avatar") } else { &state.data()["avatars"][id] };
        ss(super::people::badge(s(icon), display_account(id)))
    }).collect()));
    g.set_team_people(model(
        people
            .iter()
            .map(|(id, v)| {
                opt(
                    id,
                    display_account(id),
                    role(s(v)),
                    id == email || s(v) == "owner" || my != "owner" && s(v) == "admin",
                )
            })
            .collect(),
    ));
    g.set_team_roles(model(
        ["viewer", "editor", "admin", "remove"]
            .iter()
            .filter(|k| **k != "admin" || my == "owner")
            .map(|k| opt(k, role(k), "", false))
            .collect(),
    ));
    g.set_team_assignees(model(
        people
            .iter()
            .filter(|(_, r)| ws::can_edit(s(r)))
            .map(|(id, _)| opt(id, display_account(id), "", false))
            .collect(),
    ));
    let tasks: Vec<_> = a(&doc["tasks"])
        .iter()
        .filter(|x| !x["places"][&view.list].is_null())
        .collect();
    if !tasks.iter().any(|t| t["id"] == view.task) {
        view.task = tasks.first().map(|t| text(&t["id"])).unwrap_or_default()
    }
    g.set_team_tasks(model(
        tasks
            .into_iter()
            .map(|t| {
                let hint = if t["done"] == true {
                    t!("Готово")
                } else {
                    ws::active(t)
                        .map(|i| s(&t["steps"][i]["title"]))
                        .unwrap_or("")
                };
                opt(s(&t["id"]), s(&t["title"]), hint, t["id"] == view.task)
            })
            .collect(),
    ));
    let task = ws::selected(doc, &view.task).unwrap_or(&Value::Null);
    g.set_team_task(ss(&view.task));
    g.set_team_title(ss(text(&task["title"])));
    g.set_team_done(task["done"] == true);
    let current = ws::active(task);
    g.set_team_active(current.map(|i| i as i32).unwrap_or(-1));
    g.set_team_mine(current.is_some_and(|i| task["steps"][i]["assignee"] == email));
    g.set_team_steps(model(
        a(&task["steps"])
            .iter()
            .map(|x| {
                let owner = s(&x["assignee"]);
                TeamStep {
                    title: ss(text(&x["title"])),
                    who: ss(if owner.is_empty() {
                        t!("Назначить")
                    } else {
                        display_account(owner)
                    }),
                    due: ss(text(&x["due"])),
                    done: x["finished"].is_object(),
                    optional: x["optional"] == true,
                    change: ws::can_edit(my)
                        && x["finished"].is_null()
                        && (ws::manage(my) || owner == email || owner.is_empty()),
                }
            })
            .collect(),
    ));
    g.set_team_presets(model(
        presets(doc)
            .iter()
            .enumerate()
            .map(|(i, p)| opt(&i.to_string(), s(&p["title"]), "", false))
            .collect(),
    ));
    g.set_team_history(model(
        a(&task["history"]).iter().rev().map(history).collect(),
    ));
}
pub fn wire(g: &S) {
    g.on_team(|cmd, value, extra| {
        act(|app, u| {
            let view = &mut u.team;
            let action = cmd.as_str();
            let value = value.trim();
            match action {
                "open" => {
                    view.open = true;
                    view.project = app.team.current.clone();
                    view.members = !view.project.is_empty();
                    return;
                }
                "close" => {
                    view.open = false;
                    return;
                }
                "login" => {
                    crate::cloud::stop();
                    app.team_login();
                    return;
                }
                "logout" => {
                    if app.team.saving {
                        return;
                    }
                    app.team.disconnect();
                    *view = View {
                        open: true,
                        ..Default::default()
                    };
                    return;
                }
                "sync" => {
                    app.team_sync();
                    return;
                }
                "new" => {
                    view.open = false;
                    if crate::data::d1::enabled() || (!app.team.busy && !app.team.email.is_empty()) {
                        u.menu = Some(super::menu::Menu {
                            kind: "spaces".into(),
                            sub: "new-team".into(),
                            ..Default::default()
                        });
                    }
                    return;
                }
                "invite" | "join" | "revoke" => {
                    app.team_invitation(&view.project, action, value);
                    return;
                }
                "copy-code" => {
                    if let Some((id, _, code)) = &app.team.invite {
                        if id == &view.project {
                            app.team.status = if arboard::Clipboard::new()
                                .and_then(|mut c| c.set_text(code.clone()))
                                .is_ok()
                            {
                                t!("Код скопирован").into()
                            } else {
                                t!("Не удалось скопировать код").into()
                            };
                        }
                    }
                    return;
                }
                "calendar" => {
                    view.calendar = true;
                    view.members = false;
                    return;
                }
                "space" => {
                    app.team.focus = Some(value.into());
                    app.team_sync();
                    return;
                }
                "select" => {
                    view.calendar = false;
                    view.task = value.into();
                    view.members = false;
                    return;
                }
                "pick" => {
                    view.calendar = false;
                    view.list = value.into();
                    view.task.clear();
                    view.members = false;
                    return;
                }
                "people" => {
                    view.calendar = false;
                    view.members = !view.members;
                    return;
                }
                "link" => {
                    if value.starts_with("https://") || value.starts_with("http://") {
                        let _ = open::that(value);
                    }
                    return;
                }
                _ => {}
            }
            if app.team.busy {
                return;
            }
            let doc = &app.team.data()["docs"][&view.project];
            let task = ws::selected(doc, &view.task).unwrap_or(&Value::Null);
            let mut command = json!({"type":action,"project":view.project,"task":view.task});
            match action {
                "accept" | "export" | "done" => {}
                "event" => {
                    command["date"] = json!(extra.trim());
                    command["event"] = json!(uid());
                    command["title"] = json!(value);
                }
                "removeEvent" => {
                    command["event"] = json!(value);
                }
                "list" => {
                    command["kind"] = json!(extra.as_str());
                    command["title"] = json!(value);
                    command["list"] = json!(uid());
                }
                "task" => {
                    command["title"] = json!(value);
                    command["task"] = json!(uid());
                    command["list"] = json!(view.list);
                }
                "member" => {
                    command["email"] = json!(value.to_lowercase());
                    command["role"] = json!(extra.as_str());
                }
                "process" => {
                    let Ok(i) = value.parse::<usize>() else {
                        return;
                    };
                    let Some(p) = presets(doc).get(i).cloned() else {
                        return;
                    };
                    command["steps"] = p["steps"].clone();
                    command["title"] = p["title"].clone();
                }
                "assign" => {
                    let Ok(i) = value.parse::<usize>() else {
                        return;
                    };
                    command["index"] = json!(i);
                    command["assignee"] = json!(extra.as_str());
                }
                "finish" | "return" | "skip" => {
                    let Some(i) = ws::active(task) else { return };
                    command["index"] = json!(i);
                    command["result"] = json!(value);
                    command["link"] = json!(extra.trim());
                    if action == "return" {
                        command["target"] = json!(i.saturating_sub(1))
                    }
                }
                _ => return,
            }
            app.team_save(command);
        })
    });
}
