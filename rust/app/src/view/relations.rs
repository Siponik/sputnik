//! References stay in the user's Drive layer. Calendar and Markdown remain authoritative.
use super::*;

pub fn key(event: &Value) -> String {
    App::event_key(event)
}

pub fn sphere<'a>(app: &'a App, e: &'a Value) -> &'a str {
    app.layer["eventLinks"][key(e)]["sphere"]
        .as_str()
        .or_else(|| e["extendedProperties"]["private"]["sputnikSphere"].as_str())
        .unwrap_or_default()
}

pub fn progress(app: &App, record: &Value) -> (usize, usize) {
    let mut total = 0;
    let mut done = 0;
    for pair in a(&record["tasks"]) {
        let l = s(&pair[0]);
        if app.sphere_of(l).as_deref() != Some(s(&record["sphere"])) {
            continue;
        }
        if let Some(task) = app.task(l, s(&pair[1])).filter(|t| App::top(t)) {
            total += 1;
            done += usize::from(App::is_done(task));
        }
    }
    (done, total)
}

pub fn open_event(app: &App, u: &mut Ui, id: &str) {
    if let Some(e) = app.calendar_events().find(|e| key(e) == id) {
        if App::is_birthday(e) && e["start"]["date"].is_string() {
            let pv = &e["extendedProperties"]["private"];
            let mut c = super::dialogs::Create {
                kind: 3, birthday: Some(e.clone()), text: App::event_title(e),
                notes: text(&e["description"]), year: text(&pv["sputnikYear"]),
                gift: Some(s(&pv["sputnikGift"]).parse().unwrap_or(0)),
                cal: Some(text(&e["calId"])),
                remind: pv["sputnikRemind"].as_str().map(|r| r.split(',').filter_map(|m| m.parse().ok()).collect()),
                ..Default::default()
            };
            c.m.when = Some(sputnik_core::compose::Picked { day: Some(text(&e["start"]["date"])), slot: None });
            u.create = Some(c);
            return;
        }
        let pv = &e["extendedProperties"]["private"];
        let Some((day,last,slot,dur)) = sputnik_core::planning::event_fields(e) else {return};
        let mut c = super::dialogs::Create {
            kind:1, event:Some(e.clone()), text:App::event_title(e), dur,
            notes:text(&e["description"]), place:text(&e["location"]),
            dest:pv["sputnikLabelList"].as_str().map(str::to_string),
            labels:serde_json::from_str(s(&pv["sputnikLabels"])).unwrap_or_default(),
            remind:Some(s(&pv["sputnikRemind"]).split(',').filter_map(|m|m.parse().ok()).collect()),
            ..Default::default()
        };
        c.m.repeat = Some(e["sputnikRepeat"].clone());
        if last != day { c.end_day = sputnik_core::dates::parse_ymd(&last).unwrap().format("%d.%m.%Y").to_string(); }
        c.m.when = Some(sputnik_core::compose::Picked {day:Some(day),slot});
        u.create = Some(c);
    }
}

pub fn options(app: &App, selected: &str) -> Vec<Opt> {
    let mut rows = vec![Opt {
        label: ss(t!("Без сферы")),
        on: selected.is_empty(),
        ..Default::default()
    }];
    rows.extend(
        app.spheres()
            .iter()
            .filter(|x| x["lost"] != true)
            .map(|x| Opt {
                id: ss(text(&x["id"])),
                label: ss(text(&x["name"])),
                hue: color(&sputnik_core::spheres::sphere_color(x)),
                on: x["id"] == selected,
                ..Default::default()
            }),
    );
    rows
}

pub fn render(app: &App, u: &Ui, g: &S) {
    let Some((section, id, sp)) = &u.relation else {
        g.set_rel_open(false);
        return;
    };
    let rec = &app.layer[section][id];
    let event = app.calendar_events().find(|e| key(e) == *id);
    let title = event
        .map(|e| App::event_title(&e))
        .unwrap_or_else(|| id.clone());
    g.set_rel_title(ss(title));
    g.set_rel_event(section == "eventLinks");
    let cal = sputnik_core::sharedcore::cal_of_sphere(sp);
    let file = app.notes_sync.ids.get(id);
    g.set_rel_drive(file.is_some());
    g.set_rel_team(cal.is_some());
    g.set_rel_published(
        cal.and_then(|c| app.shared.sphere_rec(c))
            .is_some_and(|r| file.is_some_and(|f| r["f"][format!("doc-{f}")] == true)),
    );
    g.set_rel_spaces(model(options(app, sp)));
    let mut tasks = vec![];
    if !sp.is_empty()
        && app
            .spheres()
            .iter()
            .any(|x| x["id"] == sp.as_str() && x["lost"] != true)
    {
        for list in app
            .browsable_lists()
            .filter(|l| app.list_sphere(l).as_ref() == Some(sp))
        {
            let l = s(&list["id"]);
            for task in app.tasks_of(l).iter().filter(|t| App::top(t)) {
                let pair = json!([l, task["id"]]);
                let name = text(&task["title"]);
                if !name.to_lowercase().contains(&u.relation_q) {
                    continue;
                }
                tasks.push(Opt {
                    id: ss(pair.to_string()),
                    label: ss(name),
                    hint: ss(if App::is_done(task) {
                        format!("{} · {}", s(&list["title"]), t!("Готово"))
                    } else {
                        text(&list["title"])
                    }),
                    on: a(&rec["tasks"]).contains(&pair),
                    hue: if App::is_done(task) {
                        color("green")
                    } else {
                        color("clay")
                    },
                });
            }
        }
    }
    tasks.sort_by_key(|x| !x.on);
    g.set_rel_tasks(model(tasks));
    let (done, total) = progress(app, rec);
    g.set_rel_summary(ss(if total > 0 {
        t!("Готово {} из {}", done, total)
    } else {
        t!("Связанные задачи").into()
    }));
    g.set_rel_open(true);
}

pub fn wire(g: &S) {
    g.on_open_event(|id| act(|app, u| {
        if let Some(day) = id.strip_prefix("holiday:") {
            u.cal_sel = day.to_owned();
            if let Some(title) = super::calendar::regional_day(u, day) { app.say(title); }
        } else {
            open_event(app, u, &id);
        }
    }));
    g.on_event_links(|| act(|app,u| {
        if let Some(e) = u.create.as_ref().and_then(|c|c.event.as_ref()) {
            u.relation = Some(("eventLinks".into(),key(e),sphere(app,e).into()));
            u.relation_q.clear();
        }
    }));
    g.on_event_remove(|| act(|_,u| {
        if let Some(e) = u.create.as_ref().and_then(|c|c.event.clone()) {
            super::wire::ask(u,t!("Удалить событие из Спутника?"),t!("Удалить"),move |app,u| {
                app.remove_event(&e);
                u.create = None;
            });
        }
    }));
    g.on_rel_search(|q| act(|_, u| u.relation_q = q.trim().to_lowercase()));
    g.on_rel_action(|cmd, value| {
        act(|app, u| {
            let Some((section, id, sp)) = &mut u.relation else {
                return;
            };
            let rec = &app.layer[section.as_str()][id.as_str()];
            match cmd.as_str() {
                "close" => u.relation = None,
                "sphere" => {
                    let next = value.to_string();
                    if next == *sp || !options(app, &next).iter().any(|x| x.on) {
                        return;
                    }
                    *sp = next;
                    app.touch(section, id, json!({"sphere":sp}));
                }
                "task" | "open" => {
                    let Ok(pair) = serde_json::from_str::<Value>(&value) else {
                        return;
                    };
                    let (l, t) = (s(&pair[0]), s(&pair[1]));
                    if sp.is_empty()
                        || app.sphere_of(l).as_ref() != Some(sp)
                        || app.task(l, t).is_none()
                    {
                        return;
                    }
                    if cmd == "open" {
                        u.create = None;
                        u.task = Some((l.into(), t.into()));
                        u.relation = None;
                        return;
                    }
                    let mut tasks = a(&rec["tasks"]).to_vec();
                    if tasks.contains(&pair) {
                        tasks.retain(|p| p != &pair)
                    } else {
                        tasks.push(pair)
                    }
                    app.touch(section, id, json!({"sphere":sp,"tasks":tasks}));
                }
                _ => {}
            }
        })
    });
}

pub fn in_space(app:&App,event:&Value)->bool {
    let sp=sphere(app,event);
    if sp.is_empty(){app.in_space(&format!("c:{}",s(&event["calId"])))}
    else {app.in_space(&format!("s:{sp}"))}
}
