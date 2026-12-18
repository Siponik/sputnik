use super::*;
use crate::DashRow;
use sputnik_core::{calendar as cal, dashboard as dash, sharedcore};
use std::collections::{HashMap, HashSet};
type Sections = HashMap<&'static str, Vec<DashRow>>;

fn row(kind: &str, key: &str, title: &str, hint: &str) -> DashRow {
    DashRow {
        kind: ss(kind),
        key: ss(key),
        title: ss(title),
        hint: ss(hint),
        percent: -1,
        ..Default::default()
    }
}
fn meter(mut r: DashRow, n: usize, d: usize) -> DashRow {
    if d > 0 {
        r.percent = (100 * n / d).min(100) as i32;
    }
    r
}
fn task(l: &str, x: &Value, hint: &str) -> DashRow {
    row(
        "task",
        &json!([l, x["id"]]).to_string(),
        s(&x["title"]),
        hint,
    )
}
fn catalog(today: bool) -> Vec<(&'static str, &'static str)> {
    if today {
        vec![
            ("load", t!("Загрузка дня")),
            ("free", t!("Свободные интервалы")),
            ("picks", t!("Три главные задачи")),
            ("mine", t!("Ждут моего участия")),
            ("groups", t!("По сферам")),
            ("week", t!("Обзор недели")),
        ]
    } else {
        vec![
            ("progress", t!("Прогресс проекта")),
            ("events", t!("Ближайшие события")),
            ("late", t!("Просрочено")),
            ("blocked", t!("Заблокировано")),
            ("review", t!("На проверку")),
            ("due", t!("Ближайшие сроки")),
            ("active", t!("Активные задачи")),
            ("lists", t!("Доски и конвейеры")),
            ("activity", t!("Последняя активность")),
        ]
    }
}
fn config(app: &App, u: &Ui) -> (String, Vec<Value>) {
    let id = if u.tab == 0 {
        "today".to_owned()
    } else {
        format!("space/{}", u.sph.as_deref().unwrap_or_default())
    };
    let keys = catalog(u.tab == 0)
        .into_iter()
        .map(|x| x.0)
        .collect::<Vec<_>>();
    let rows = dash::layout(&app.layer["dashboards"][&id]["layout"], &keys);
    (id, rows)
}
fn project(app: &App, sp: &str) -> Sections {
    let mut out = Sections::new();
    let mut seen = HashSet::new();
    let mut done = 0;
    let today = today_s();
    let mut activity = vec![];
    let shared = sharedcore::cal_of_sphere(sp).and_then(|id| app.shared.stores.get(id));
    for list in app
        .browsable_lists()
        .filter(|l| app.list_sphere(l).as_deref() == Some(sp))
    {
        let l = s(&list["id"]);
        let board = app.board(l);
        let cols = a(&board["cols"]);
        let mut count = 0;
        let mut closed = 0;
        let mut stages = 0;
        for x in app.tasks_of(l).iter().filter(|x| App::top(x)) {
            let id = s(&x["id"]);
            if !seen.insert(id) {
                continue;
            }
            count += 1;
            let index = app.stage_index(l, l, x, cols);
            stages += index;
            if let Some(store) = shared {
                let rec = &store["recs"][id];
                let by = s(&rec["f"]["by"]);
                if !by.is_empty() {
                    let at = sharedcore::last_time(rec) as i64;
                    let stamp = chrono::DateTime::from_timestamp_millis(at)
                        .map(|d| {
                            d.with_timezone(&chrono::Local)
                                .format("%d.%m %H:%M")
                                .to_string()
                        })
                        .unwrap_or_default();
                    activity.push((
                        at,
                        task(
                            l,
                            x,
                            &format!("{} · {}", sharedcore::name_of(&rec["f"]["by"]), stamp),
                        ),
                    ));
                }
            }
            if App::is_done(x) {
                closed += 1;
                done += 1;
                continue;
            }
            let current = cols.get(index).unwrap_or(&Value::Null);
            let name = s(&current["name"]);
            let due = day10(&x["due"]);
            if !due.is_empty() {
                out.entry(if due < today { "late" } else { "due" })
                    .or_default()
                    .push(task(l, x, &due));
            }
            let status = name.to_lowercase();
            let cat = if app.blocked(l, id) {
                "blocked"
            } else if current["id"] == "review"
                || ["проверк", "ревью", "согласован", "review", "approval"]
                    .iter()
                    .any(|q| status.contains(q))
                || a(&app.lt(id)["labels"]).iter().any(|v| v == "review")
            {
                "review"
            } else {
                "active"
            };
            out.entry(cat).or_default().push(task(l, x, name));
        }
        let pipe = board["view"] == "pipe";
        let info = if pipe {
            t!("Конвейер · {} из {}", closed, count)
        } else {
            format!("{closed} / {count}")
        };
        let r = row("list", l, s(&list["title"]), &info);
        out.entry("lists")
            .or_default()
            .push(if pipe && cols.len() > 1 {
                meter(r, stages, count * (cols.len() - 1))
            } else {
                meter(r, closed, count)
            });
    }
    if !seen.is_empty() {
        out.entry("progress").or_default().push(meter(
            row(
                "boards",
                "",
                t!("Завершено"),
                &format!("{done} / {}", seen.len()),
            ),
            done,
            seen.len(),
        ));
    }
    for k in ["late", "due"] {
        if let Some(v) = out.get_mut(k) {
            v.sort_by(|x, y| x.hint.as_str().cmp(y.hint.as_str()))
        }
    }
    activity.sort_by_key(|x| std::cmp::Reverse(x.0));
    out.insert(
        "activity",
        activity.into_iter().take(6).map(|x| x.1).collect(),
    );
    let now = chrono::Local::now().naive_local();
    let mut upcoming = vec![];
    for e in app
        .events
        .iter()
        .filter(|e| relations::sphere(app, e) == sp && e["status"] != "cancelled")
    {
        let start = cal::local_dt(s(&e["start"]["dateTime"]));
        let end = cal::local_dt(s(&e["end"]["dateTime"]));
        if end.or(start).is_some_and(|d| d < now)
            || (start.is_none() && s(&e["end"]["date"]) <= today.as_str())
        {
            continue;
        }
        let when = start
            .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| text(&e["start"]["date"]));
        let key = relations::key(e);
        let (n, d) = relations::progress(app, &app.layer["eventLinks"][&key]);
        let caption = if d > 0 {
            format!("{when} · {n}/{d}")
        } else {
            when
        };
        upcoming.push(meter(row("event", &key, s(&e["summary"]), &caption), n, d));
    }
    upcoming.sort_by(|a, b| a.hint.as_str().cmp(b.hint.as_str()));
    upcoming.truncate(5);
    out.insert("events", upcoming);
    out
}
pub fn render(app: &App, u: &Ui, g: &S) {
    g.set_dash_today(u.day_plan);
    g.set_dash_edit(u.dash_edit);
    if !(u.tab == 0 && u.day_plan
        || u.tab == 2
            && u.sph.as_ref().is_some_and(|s| !s.is_empty())
            && g.get_sph_page() == 0
            && !g.get_sph_edit().is_empty())
    {
        return;
    }
    let mut data = if u.tab == 0 {
        day(app)
    } else {
        project(app, u.sph.as_deref().unwrap_or_default())
    };
    let names = catalog(u.tab == 0);
    let mut rows = vec![];
    let layout = config(app, u).1;
    // Keep the summary independent of folding and respect hidden sections.
    let mut summary = vec![];
    for key in ["load", "free", "mine"] {
        if !layout.iter().any(|item| item["key"] == key && item["hidden"] != true) {
            continue;
        }
        let values = data.get(key).map(Vec::as_slice).unwrap_or_default();
        let title = names.iter().find(|x| x.0 == key).unwrap().1;
        let mut metric = row("metric", key, title, &values.len().to_string());
        if key == "load" {
            metric.percent = values.first().map_or(-1, |r| r.percent);
            metric.hint = ss(if metric.percent < 0 {
                "—".to_owned()
            } else {
                format!("{}%", metric.percent)
            });
        }
        summary.push(metric);
    }
    let mut blocks = vec![];
    let mut left_port = 0;
    for item in layout {
        let k = s(&item["key"]);
        let mut values = data.remove(k).unwrap_or_default();
        let hidden = item["hidden"] == true;
        // The socket on the right aligns with the matching counter, including
        // when a section is empty, collapsed or moved by the user.
        let lane = match k {
            "lists" | "events" | "activity" => 0,
            "progress" | "active" => 1,
            _ => 2,
        };
        let title = names.iter().find(|x| x.0 == k).unwrap().1;
        let port = if lane == 2 { summary.len() as i32 } else { left_port };
        if u.tab != 0 && !u.dash_edit && !hidden && lane == 2 {
            summary.push(row("metric", k, title, &values.len().to_string()));
        }
        if !u.dash_edit && (hidden || values.is_empty()) {
            continue;
        }
        let mut head = row("head", k, title, "");
        head.hidden = hidden;
        head.fold = item["fold"] == true;
        for value in &mut values {
            value.section = ss(k);
        }
        if values.len() > 1 {
            head.hint = ss(values.len().to_string())
        }
        let show = !head.fold && !u.dash_edit;
        if u.tab != 0 && !u.dash_edit {
            if lane == 0 {
                left_port += 1;
            }
            blocks.push(crate::DashBlock {
                heading: head,
                entries: model(if show { values } else { Vec::new() }),
                lane,
                port,
            });
            continue;
        }
        rows.push(head);
        if show {
            rows.append(&mut values)
        }
    }
    g.set_dash_summary(model(summary));
    g.set_dash_blocks(model(blocks));
    g.set_dash_rows(model(rows));
}
pub fn wire(g: &S) {
    g.on_dash(|action, key| {
        act(|app, u| {
            let key = key.as_str();
            match action.as_str() {
                "today" => {
                    u.day_plan = !u.day_plan;
                    u.dash_edit = false;
                    app.set_setting("dayPlan", json!(u.day_plan));
                }
                "edit" => u.dash_edit = !u.dash_edit,
                "up" | "down" | "hidden" | "fold" | "reset" => {
                    let (scope, mut layout) = config(app, u);
                    if action == "reset" {
                        layout.clear()
                    } else {
                        dash::change(&mut layout, key, &action)
                    }
                    app.touch("dashboards", &scope, json!({"layout":layout}));
                }
                "task" => {
                    if let Ok(pair) = serde_json::from_str::<Value>(key) {
                        u.task = Some((text(&pair[0]), text(&pair[1])))
                    }
                }
                "cloud" => {
                    if let Ok([project, list, task]) = serde_json::from_str::<[String; 3]>(key) {
                        app.team.focus = None;
                        u.team = team::View {
                            open: true,
                            project,
                            list,
                            task,
                            members: false,
                            calendar: false,
                        };
                    }
                }
                "event" => relations::open_event(app, u, key),
                "boards" => u.sphere_page = 1,
                "list" => {
                    u.sph = None;
                    u.board = key.into();
                    u.arch = false;
                }
                "calendar" | "slot" => {
                    u.tab = 1;
                    u.cal_sphere.clear();
                    u.cal_sel = if action == "slot" {
                        today_s()
                    } else {
                        key.to_string()
                    };
                    u.cal_draft = None;
                    u.add_minutes = None;
                    u.add_time = if action == "slot" {
                        let (time, duration) = key.split_once('/').unwrap_or((key, "60"));
                        u.add_minutes = duration.parse().ok();
                        time.into()
                    } else {
                        String::new()
                    };
                }
                _ => {}
            }
        })
    });
}
fn day(app: &App) -> Sections {
    let mut out = Sections::new();
    let today = today_s();
    let now = chrono::Local::now();
    let monday = cal::start_of_week(now.date_naive());
    let state = Ui::default();
    for offset in 0..7 {
        let date = (monday + chrono::Duration::days(offset)).to_string();
        let items = calendar::day_items(app, &state, &date);
        let slots = items
            .iter()
            .filter(|x| {
                x.chip.kind != 2
                    && (x.chip.kind != 1 || !s(&app.lt(x.chip.id.as_str())["slot"]["e"]).is_empty())
            })
            .filter_map(|x| x.s.map(|(a, b)| (a as i64, b as i64)))
            .collect();
        let (busy, free) = dash::load(540, 1080, slots);
        let due = items
            .iter()
            .filter(|x| x.chip.kind == 1 && !x.chip.done)
            .count();
        let hint = t!("{} мин · задач {}", busy, due);
        out.entry("week").or_default().push(meter(
            row("calendar", &date, &calendar::short_up(&date), &hint),
            busy as usize,
            540,
        ));
        if date != today {
            continue;
        }
        out.entry("load").or_default().push(meter(
            row("calendar", &date, t!("Занято · 09:00–18:00"), &hint),
            busy as usize,
            540,
        ));
        for (start, end) in free {
            let start = start.max(((cal::now_min() + 14) / 15) * 15);
            if end - start < 15 {
                continue;
            }
            let label = format!("{}–{}", cal::from_min(start), cal::from_min(end));
            out.entry("free").or_default().push(row(
                "slot",
                &format!("{}/{}", cal::from_min(start), (end - start).min(60)),
                &label,
                &t!("{} мин", end - start),
            ));
        }
    }
    let picks = today::day_picks(app, &today);
    let spaces = app.space_spheres();
    let mut groups = std::collections::BTreeMap::new();
    let mut done = 0;
    for (l, x) in app.today_items() {
        let id = s(&x["id"]);
        if picks.iter().any(|k| k == id) {
            done += usize::from(App::is_done(&x));
            out.entry("picks").or_default().push(task(
                &l,
                &x,
                &if App::is_done(&x) {
                    t!("Готово").into()
                } else {
                    app.list_name(&l)
                },
            ));
        }
        if App::is_done(&x) {
            continue;
        }
        let sid = app.sphere_of(&l).unwrap_or_default();
        groups
            .entry(sid)
            .or_insert_with(Vec::new)
            .push(task(&l, &x, &day10(&x["due"])));
    }
    if let Some(rows) = out.get_mut("picks") {
        rows.insert(
            0,
            meter(
                row(
                    "calendar",
                    &today,
                    t!("Завершено"),
                    &format!("{done} / {}", rows.len()),
                ),
                done,
                rows.len(),
            ),
        );
    }
    for (id, mut tasks) in groups {
        let name = spaces
            .iter()
            .find(|x| x["id"] == id)
            .map(|x| s(&x["name"]))
            .unwrap_or(t!("Без сферы"));
        let rows = out.entry("groups").or_default();
        rows.push(row("group", &id, name, &tasks.len().to_string()));
        rows.append(&mut tasks);
    }
    if !app.shared.me.is_empty() {
        for l in app.space_boards() {
            let id = s(&l["id"]);
            for x in app.tasks_of(id).iter().filter(|x| {
                App::top(x)
                    && !App::is_done(x)
                    && app.lt(s(&x["id"]))["who"] == app.shared.me.as_str()
            }) {
                out.entry("mine")
                    .or_default()
                    .push(task(id, x, s(&l["title"])));
            }
        }
    }
    if app.active_space.is_empty() && !app.team.email.is_empty() {
        for (project, doc) in o(&app.team.data()["docs"]) {
            for task in a(&doc["tasks"]) {
                let Some(i) = sputnik_core::workspace::active(task) else {
                    continue;
                };
                let step = &task["steps"][i];
                if step["assignee"] == app.team.email.as_str() {
                    out.entry("mine").or_default().push(row(
                        "cloud",
                        &json!([project, task["source"], task["id"]]).to_string(),
                        s(&task["title"]),
                        &format!("{} · {}", s(&doc["title"]), s(&step["title"])),
                    ));
                }
            }
        }
    }
    out
}
