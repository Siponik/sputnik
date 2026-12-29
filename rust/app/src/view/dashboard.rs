use super::*;
use crate::{DashRow, DeadlineDay, ProgressSlice};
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
            ("progress", t!("Открытые задачи")),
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
fn slice_path(start: usize, count: usize, total: usize) -> String {
    if count == 0 {
        return String::new();
    }
    // A single SVG arc with coincident endpoints draws nothing.
    if count == total {
        return "M 50 8 A 42 42 0 0 1 50 92 A 42 42 0 0 1 50 8".into();
    }
    let point = |index: usize| {
        let angle = std::f64::consts::TAU * index as f64 / total as f64;
        (50.0 + 42.0 * angle.sin(), 50.0 - 42.0 * angle.cos())
    };
    let (x, y) = point(start);
    let (end_x, end_y) = point(start + count);
    let large = u8::from(count > total / 2);
    format!("M {x:.5} {y:.5} A 42 42 0 {large} 1 {end_x:.5} {end_y:.5}")
}

fn progress_slices(sections: &Sections) -> Vec<ProgressSlice> {
    // Each open task has one status. Due dates and activity overlap these groups.
    let count = |key: &str| sections.get(key).map_or(0, Vec::len);
    let groups = [
        ("active", t!("Активные задачи"), count("active")),
        ("review", t!("На проверку"), count("review")),
        ("blocked", t!("Заблокировано"), count("blocked")),
    ];
    let total: usize = groups.iter().map(|g| g.2).sum();
    if total == 0 {
        return Vec::new();
    }
    let mut start = 0;
    groups.into_iter().map(|(key, title, count)| {
        let path = slice_path(start, count, total);
        start += count;
        ProgressSlice { key: ss(key), title: ss(title), count: count as i32, path: ss(path) }
    }).collect()
}

fn deadline_week(today: chrono::NaiveDate, due: &[DashRow]) -> Vec<DeadlineDay> {
    use sputnik_core::{dates, i18n};
    let mut week: Vec<_> = (0..7)
        .map(|offset| {
            let day = dates::add_days(today, offset);
            let date = dates::ymd(day);
            let count = due.iter().filter(|r| r.hint.as_str() == date).count();
            DeadlineDay {
                date: ss(date),
                label: ss(i18n::wd(dates::dow_mon(day) as usize)),
                count: count as i32,
                peak: 0,
            }
        })
        .collect();
    let peak = week.iter().map(|day| day.count).max().unwrap_or_default();
    for day in &mut week {
        day.peak = peak;
    }
    week
}

fn day_tasks(due: &[DashRow], selected: &str) -> Vec<DashRow> {
    due.iter().filter(|r| r.hint.as_str() == selected).cloned().collect()
}

fn project(app: &App, sp: &str, today: &str) -> Sections {
    let mut out = Sections::new();
    let mut seen = HashSet::new();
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
                continue;
            }
            let current = cols.get(index).unwrap_or(&Value::Null);
            let name = s(&current["name"]);
            let due = day10(&x["due"]);
            if !due.is_empty() {
                out.entry(if due.as_str() < today { "late" } else { "due" })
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
    for e in app.calendar_events()
        .filter(|e| relations::sphere(app, e) == sp && e["status"] != "cancelled")
    {
        let start = cal::local_dt(s(&e["start"]["dateTime"]));
        let end = cal::local_dt(s(&e["end"]["dateTime"]));
        if end.or(start).is_some_and(|d| d < now)
            || (start.is_none() && s(&e["end"]["date"]) <= today)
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
        upcoming.push(meter(row("event", &key, &App::event_title(&e), &caption), n, d));
    }
    upcoming.sort_by(|a, b| a.hint.as_str().cmp(b.hint.as_str()));
    upcoming.truncate(5);
    out.insert("events", upcoming);
    out
}

#[test]
fn progress_uses_statuses_once_even_with_overlapping_dates() {
    let mut sections = Sections::new();
    assert!(progress_slices(&sections).is_empty());
    sections.insert("active", vec![DashRow::default(); 3]);
    sections.insert("review", vec![DashRow::default()]);
    sections.insert("late", vec![DashRow::default(); 2]);
    sections.insert("due", vec![DashRow::default()]);
    let slices = progress_slices(&sections);
    assert_eq!(slices.iter().map(|s| s.count).collect::<Vec<_>>(), [3, 1, 0]);
    assert!(slices[0].path.as_str().contains("A 42 42 0 1 1"));
    assert!(slices[2].path.is_empty());
    assert_eq!(slice_path(0, 1, 4), "M 50.00000 8.00000 A 42 42 0 0 1 92.00000 50.00000");
    assert_eq!(slice_path(0, 4, 4).matches('A').count(), 2);
}

#[test]
fn deadlines_include_today_and_six_days_even_across_years() {
    let today = sputnik_core::dates::parse_ymd("2026-12-30").unwrap();
    let due = ["2026-12-30", "2026-12-30", "2027-01-05", "2027-01-06"]
        .map(|day| row("task", "", "", day));
    let week = deadline_week(today, &due);
    assert_eq!(week.len(), 7);
    assert_eq!(week[0].count, 2);
    assert_eq!(week[6].date.as_str(), "2027-01-05");
    assert_eq!(week[6].count, 1);
    assert!(week.iter().all(|day| day.peak == 2));
    assert_eq!(day_tasks(&due, week[0].date.as_str()).len(), 2);
    assert!(day_tasks(&due, week[1].date.as_str()).is_empty());
    assert!(deadline_week(today, &[]).iter().all(|day| day.peak == 0));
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
        let today = sputnik_core::habits::now().date();
        let mut data = project(app, u.sph.as_deref().unwrap_or_default(), &today.to_string());
        let slices = progress_slices(&data);
        let open: i32 = slices.iter().map(|s| s.count).sum();
        let due = data.get("due").map(Vec::as_slice).unwrap_or_default();
        let dated = due.len() + data.get("late").map_or(0, Vec::len);
        let week = deadline_week(today, due);
        let selected = week.iter()
            .find(|day| day.date.as_str() == u.dash_deadline)
            .map_or("", |day| day.date.as_str());
        g.set_dash_day_tasks(model(day_tasks(due, selected)));
        g.set_dash_deadline(ss(selected));
        g.set_dash_week(model(week));
        g.set_dash_undated(open - dated as i32);
        g.set_dash_open_count(open);
        g.set_dash_slices(model(slices));
        if open > 0 {
            data.insert("progress", vec![row("progress", "", t!("Открытые задачи"), &open.to_string())]);
        }
        data
    };
    let names = catalog(u.tab == 0);
    let mut rows = vec![];
    let (scope, layout) = config(app, u);
    g.set_dash_list(app.layer["dashboards"][&scope]["list"] == true);
    g.set_dash_all_hidden(layout.iter().all(|item| item["hidden"] == true));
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
    for (i, item) in layout.iter().enumerate() {
        let k = s(&item["key"]);
        let mut values = data.remove(k).unwrap_or_default();
        let hidden = item["hidden"] == true;
        // The socket on the right aligns with the matching counter, including
        // when a section is empty, collapsed or moved by the user.
        let lane = dash::lane(k);
        let title = names.iter().find(|x| x.0 == k).unwrap().1;
        let port = if lane == 2 { summary.len() as i32 } else { left_port };
        if u.tab != 0 && !hidden && lane == 2 {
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
        if u.dash_edit && k == "progress" {
            if let Some(chart) = values.first() {
                head.hint = chart.hint.clone();
            }
        } else if values.len() > 1 || (u.tab != 0 && u.dash_edit && !values.is_empty()) {
            head.hint = ss(values.len().to_string())
        }
        let show = !head.fold && !u.dash_edit;
        if u.tab != 0 {
            if lane == 0 {
                left_port += 1;
            }
            blocks.push(crate::DashBlock {
                heading: head,
                entries: model(if show { values } else { Vec::new() }),
                lane,
                port,
                map_up: dash::neighbor(&layout, i, false, true).is_some(),
                map_down: dash::neighbor(&layout, i, true, true).is_some(),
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
fn reserve(app: &mut App, task: &Value, day: &str, mut block: Value) {
    let id = s(&task["id"]);
    let mut sessions = sputnik_core::planning::sessions(app.lt(id)).to_vec();
    block["day"] = json!(day);
    sessions.push(block);
    app.set_task(id,json!({"sessions":sessions}));
}

pub fn wire(g: &S) {
    g.on_orbit_action(|action,list,id,minutes| act(|app,u| {
        let (l,id)=(list.as_str(),id.as_str());
        let today=today_s();
        let now=cal::now_min();
        let duration=i64::from(minutes.clamp(15,120));
        if action.as_str()=="date" {
            u.task=Some((l.to_string(),id.to_string()));
            return;
        }
        let slots=today::day_slots(app,&today);
        let busy=slots.iter().map(|x|(x.0,x.1)).collect();
        if action.as_str()=="now" {
            let Some(task)=app.task(l,id).cloned() else {return};
            if now+duration>1439 || slots.iter().any(|x|x.0<now+duration && x.1>now) {
                app.say(t!("Выбранное время занято. Выбери другое окно.").to_string());
                u.task=Some((l.to_string(),id.to_string()));
                return;
            }
            reserve(app,&task,&today,json!({"s":cal::from_min(now),"e":cal::from_min(now+duration)}));
            app.react("B)");
            return;
        }
        let (_,free)=dash::load(540,1080,busy);
        let Some((a,_))=free.into_iter().map(|(a,b)|(a.max((now+14)/15*15),b))
            .filter(|(a,b)|b-a>=duration).max_by_key(|(a,b)|(b-a,-a)) else {
            app.say(t!("Нет подходящего окна").to_string());
            return;
        };
        if !id.is_empty() {
            if let Some(task)=app.task(l,id).cloned() {
                reserve(app,&task,&today,json!({"s":cal::from_min(a),"e":cal::from_min(a+duration)}));
            }
        } else {
            u.tab=1;
            u.cal_sphere.clear();
            u.cal_sel=today;
            u.cal_draft=None;
            u.add_minutes=Some(duration);
            u.add_time=cal::from_min(a);
        }
    }));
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
                "deadline" if u.tab == 2 => {
                    if u.dash_deadline == key {
                        u.dash_deadline.clear();
                    } else {
                        u.dash_deadline = key.to_owned();
                    }
                }
                "view" => {
                    let (scope, _) = config(app, u);
                    app.touch("dashboards", &scope, json!({"list":key == "list"}));
                }
                "up" | "down" | "map-up" | "map-down" | "hidden" | "fold" | "reset" => {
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
                    if let Ok([project, _, _]) = serde_json::from_str::<[String; 3]>(key) {
                        app.team.focus = Some(project);
                    }
                }
                "event" => relations::open_event(app, u, key),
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
    if !app.native && app.active_space.is_empty() && !app.team.email.is_empty() {
        for (project, doc) in o(&app.team.data()["docs"]) {
            if doc["surface"].is_object() { continue; }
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
