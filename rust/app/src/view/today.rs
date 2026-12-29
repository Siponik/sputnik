//! Модели «Сегодня».
use super::*;
use crate::{Chip, HabitChip, InboxRow, SrcNode, SrcRow, TaskRow, Wire};
use sputnik_core::{habits as hb, route, t, today as td};

pub fn row(app: &App, list: &str, t: &Value) -> TaskRow {
    let l = app.lt(s(&t["id"]));
    let (when, late) = due_text(t, &l["slot"]);
    let subs = app.subtasks(list, s(&t["id"]));
    let sub = if subs.is_empty() { String::new() } else { format!("{}/{}", subs.iter().filter(|x| App::is_done(x)).count(), subs.len()) };
    let when = if when.is_empty() {
        let start = s(&l["planTime"]);
        if l["planDay"] == today_s() && !start.is_empty() { t!("Начать в {}", start) }
        else { t!("План").to_string() }
    } else {
        t!("До {}", when.replace(t!("сегодня, "), "").replace(&t!("просрочено · {}", ""), ""))
    };
    let when = if l["planDay"] == today_s() && !s(&l["planTime"]).is_empty() && !day10(&t["due"]).is_empty() {
        format!("{}   ·   {}", t!("Начать в {}", s(&l["planTime"])), when)
    } else { when };
    TaskRow {
        featured: false,
        list_id: ss(list),
        id: ss(s(&t["id"])),
        title: ss(text(&t["title"])),
        list: ss(app.list_name(list)),
        hue: list_hue(app, list),
        when: ss(when),
        overdue: late && !App::is_done(t),
        done: App::is_done(t),
        prio: n(&l["priority"]).unwrap_or(2.0) as i32,
        sub: ss(sub),
    }
}

pub(super) fn day_picks(app:&App,day:&str)->Vec<String>{
    let saved=app.setting("dayPicks");
    if saved["date"]!=day{return Vec::new()}
    a(&saved["tasks"]).iter().map(text).take(3).collect()
}

pub fn toggle_pick(app:&mut App,key:&str){
    let day=today_s();
    let open=app.today_items().into_iter().filter(|(_,t)|!App::is_done(t)).map(|(_,t)|text(&t["id"])).collect::<Vec<_>>();
    if !open.iter().any(|k|k==key){return}
    if key.starts_with("tmp-"){app.say(t!("Сначала дождитесь синхронизации задачи"));return}
    let mut ids=day_picks(app,&day);
    ids.retain(|id|open.contains(id));
    if ids.iter().any(|id|id==key){ids.retain(|id|id!=key);}
    else if ids.len()>=3 {app.say(t!("Уже выбраны три задачи. Снимите одну звезду."));return}
    else {ids.push(key.to_string()); app.react("*_*");}
    app.set_setting("dayPicks",json!({"date":day,"tasks":ids}));
}

pub fn render(app: &App, u: &Ui, g: &S) {
    let tdy = today_s();
    let items = app.today_items();
    orbit(app,g,&tdy,&items);
    g.set_day_expanded(u.orbit_day == tdy);
    let featured = day_picks(app,&tdy);
    let (mut over, mut now) = (vec![], vec![]);
    for (l, t) in &items {
        let mut r = row(app, l, t);
        r.featured = !r.done && featured.iter().any(|key|key==r.id.as_str());
        if r.overdue { over.push(r) } else { now.push(r) }
    }
    let done = items.iter().filter(|x| App::is_done(&x.1)).count();
    g.set_done_count(done as i32);
    g.set_total_count(items.len() as i32);
    g.set_today_count((items.len() - done) as i32);
    let all_rows: Vec<TaskRow> = over.iter().chain(now.iter()).cloned().collect();
    // п.39: много задач или списков — видно не больше 6 открытых, остальные под «Ещё N», сделанные — в «Сделано · N»
    let _lists_n = { let mut v: Vec<&String> = items.iter().map(|x| &x.0).collect(); v.sort(); v.dedup(); v.len() };
    let mut open_rows: Vec<TaskRow> = all_rows.iter().filter(|r| !r.done).cloned().collect();
    open_rows.sort_by_key(|r|featured.iter().position(|k|k==r.id.as_str()).unwrap_or(usize::MAX));
    let done_rows: Vec<TaskRow> = all_rows.iter().filter(|r| r.done).cloned().collect();
    // новый вид «Сегодня» (G_TodayMany) — всегда; свёртки появляются, только когда есть что прятать
    let many = true;
    g.set_today_many(many);
    let (rows, more_n, fold_n, k_open) = if !many { (all_rows.clone(), 0, 0, all_rows.len()) } else {
        let k = if u.today_more { open_rows.len() } else { open_rows.len().min(6) };
        let mut v: Vec<TaskRow> = open_rows[..k].to_vec();
        if u.today_done { v.extend(done_rows.iter().cloned()); }
        (v, open_rows.len() - k, done_rows.len(), k)
    };
    summary(app,g,&now,&tdy);
    g.set_overdue(model(over));
    g.set_today(model(now));
    let d = sputnik_core::dates::parse_ymd(&tdy).unwrap();
    g.set_today_label(ss(format!("{} {}", sputnik_core::i18n::wd(chrono::Datelike::weekday(&d).num_days_from_monday() as usize).to_uppercase(), d.format("%d.%m"))));
    let _ = d;

    // схема дня по макету G_Today: холст 1220 px, источники слева → строки в середине; координаты холста
    // считаются здесь (окно только рисует). Строка 40 + 6, строка «Дальше» выше на 46.
    const TOP: f32 = 20.0;
    let rows_top = 90.0 + if u.quick.trim().is_empty() { 0.0 } else { 24.0 };
    let open0: Vec<Value> = items.iter().filter(|x| !App::is_done(&x.1)).map(|x| json!({"task": x.1, "list": x.0})).collect();
    let nx0 = rows.first().filter(|r|r.featured).and_then(|r|open0.iter().find(|v|v["task"]["id"]==r.id.as_str())).cloned()
        .unwrap_or_else(||sputnik_core::small::pick_next(&open0, &app.layer["tasks"], &tdy));
    let next_at = rows.iter().position(|r| nx0.is_object() && r.id.as_str() == text(&nx0["task"]["id"]));
    // место каждой строки: строка 40 + 6, «Дальше» выше на 46, свёртки по 41 (G_TodayMany)
    let mut ys: Vec<f32> = vec![];
    let mut yy = rows_top;
    let (mut more_y, mut fold_y) = (-1.0f32, -1.0f32);
    for i in 0..rows.len() {
        if many && i == k_open {
            if more_n > 0 || (u.today_more && open_rows.len() > 6) { more_y = yy; yy += 41.0; }
            if fold_n > 0 { fold_y = yy; yy += 41.0; }
        }
        ys.push(yy);
        yy += if Some(i) == next_at { 92.0 } else { 46.0 };
    }
    if many && k_open >= rows.len() {
        if more_n > 0 || (u.today_more && open_rows.len() > 6) { more_y = yy; yy += 41.0; }
        if fold_n > 0 { fold_y = yy; yy += 41.0; }
    }
    let row_y = |i: usize| ys[i] + 20.0;
    let rows_end = if rows.is_empty() && more_y < 0.0 && fold_y < 0.0 { rows_top + 160.0 } else { yy };
    g.set_row_ys(model(ys.clone()));
    g.set_more_y(more_y);
    g.set_more_n(if u.today_more { 0 } else { more_n as i32 });
    g.set_fold_y(fold_y);
    g.set_fold_n(fold_n as i32);
    g.set_fold_open(u.today_done);
    let node_h = |n: usize| 30.0 + n as f32 * 28.0 + 2.0;
    let mut src: Vec<SrcNode> = vec![];
    let mut wires: Vec<Wire> = vec![];
    let mut y = TOP;
    let mut order: Vec<String> = vec![];
    for (l, _) in &items {
        if !order.contains(l) { order.push(l.clone()) }
    }
    // п.39: много — одна нода «СПИСКИ»: строка на список «осталось / всего», все провода в один вход (hub)
    const HUB: f32 = 48.0;
    g.set_hub_y(HUB);
    if many {
        let mut srows: Vec<SrcRow> = vec![];
        for (j, l) in order.iter().enumerate() {
            let its: Vec<&(String, Value)> = items.iter().filter(|x| &x.0 == l).collect();
            let left = its.iter().filter(|x| !App::is_done(&x.1)).count();
            srows.push(SrcRow { title: ss(app.list_name(l)), right: ss(format!("{left} / {}", its.len())), done: false, accent: false, fold: false, hue: list_hue(app, l) });
            wires.push(Wire { y1: y + 42.0 + j as f32 * 28.0, y2: 20.0 + HUB, hue: list_hue(app, l), dashed: false });
        }
        let empty = app.space_boards().iter().filter(|l| !order.iter().any(|o| o == s(&l["id"]))).count();
        if empty > 0 {
            srows.push(SrcRow { title: ss(t!("Ещё {} · сегодня пусто", super::spheres::plural(empty, "список", "списка", "списков"))), right: ss(""), done: false, accent: false, fold: true, hue: Color::default() });
        }
        let h = node_h(srows.len());
        src.push(SrcNode { title: ss(t!("СПИСКИ")), label: ss(t!("ОСТАЛОСЬ / ВСЕГО")), hue: color(""), y, h, rows: model(srows), dashed: false });
        y += h + 20.0;
    }
    for l in order.iter().filter(|_| !many) {
        let idx: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| r.list_id.as_str() == l).map(|(i, _)| i).collect();
        let hue = list_hue(app, l);
        let label = match board::view_of(app, l).as_str() { "pipe" => t!("КОНВЕЙЕР"), "stickers" => t!("СТИКЕРЫ"), "list" => t!("СПИСОК"), _ => t!("КАНБАН") };
        let srows: Vec<SrcRow> = idx.iter().map(|&i| {
            let r = &rows[i];
            SrcRow { title: r.title.clone(), right: if r.when.is_empty() { ss(t!("ДЕНЬ")) } else { r.when.clone() }, done: r.done, accent: Some(i) == next_at, fold: false, hue: Color::default() }
        }).collect();
        for (j, &i) in idx.iter().enumerate() {
            wires.push(Wire { y1: y + 42.0 + j as f32 * 28.0, y2: 20.0 + row_y(i), hue: if rows[i].done { color("#7C7E88") } else { hue }, dashed: Some(i) == next_at });
        }
        let h = node_h(srows.len());
        src.push(SrcNode { title: ss(app.list_name(l).to_uppercase()), label: ss(label), hue, y, h, rows: model(srows), dashed: false });
        y += h + 28.0;
    }
    let ib = app.inbox_items();
    let claude_y = rows_end + 2.0 + 19.0;
    if !ib.is_empty() {
        let srows: Vec<SrcRow> = if many { vec![SrcRow { title: ss(t!("{} без дня", super::spheres::plural(ib.len(), "задача", "задачи", "задач"))), right: ss(""), done: false, accent: false, fold: false, hue: Color::default() }] } else { ib.iter().take(4).map(|x| SrcRow { title: ss(text(&x["task"]["title"])), right: ss(t!("→ {}", short(&app.list_name(&text(&x["listId"])), 8).to_uppercase())), done: false, accent: false, fold: false, hue: Color::default() }).collect() };
        for j in 0..srows.len() {
            wires.push(Wire { y1: y + 42.0 + j as f32 * 28.0, y2: 20.0 + claude_y, hue: color("#A3A5AE"), dashed: true });
        }
        let h = node_h(srows.len());
        src.push(SrcNode { title: ss(t!("ОТ CLAUDE")), label: ss(if many { t!("ЖДУТ {}", ib.len()) } else { t!("ЖДУТ").into() }), hue: color("#A3A5AE"), y, h, rows: model(srows), dashed: true });
        y += h + if many { 20.0 } else { 28.0 };
    }
    let log0 = app.habit_log();
    let hs0: Vec<Value> = app.space_habits().iter().filter(|h| hb::scheduled_on(h, log0, &tdy)).cloned().collect();
    let habits_top = if ib.is_empty() { rows_end + 6.0 } else { rows_end + 52.0 };
    let habits_y = habits_top + 38.0;
    if !hs0.is_empty() {
        let hd = hs0.iter().filter(|h| hb::is_done(log0, &h["id"], &tdy)).count();
        let srows: Vec<SrcRow> = if many { vec![SrcRow { title: ss(hs0.iter().map(|h| text(&h["name"])).collect::<Vec<_>>().join(", ")), right: ss(""), done: false, accent: false, fold: false, hue: Color::default() }] } else { hs0.iter().map(|h| {
            let c = habit_chip(h, log0, &tdy);
            SrcRow { title: c.name.clone(), right: ss(if c.goal > 1 { format!("{}/{}", c.count, c.goal) } else if c.done { "✓".into() } else { String::new() }), done: false, accent: c.done, fold: false, hue: Color::default() }
        }).collect() };
        for j in 0..srows.len() {
            wires.push(Wire { y1: y + 42.0 + j as f32 * 28.0, y2: 20.0 + habits_y, hue: color("gold"), dashed: false });
        }
        let h = node_h(srows.len());
        src.push(SrcNode { title: ss(t!("ПРИВЫЧКИ")), label: ss(if many { format!("{hd} / {}", hs0.len()) } else { t!("СЕГОДНЯ").into() }), hue: color("gold"), y, h, rows: model(srows), dashed: false });
    }
    g.set_center_h(habits_top + if hs0.is_empty() { 0.0 } else { 92.0 } + 16.0);
    let src_end = src.iter().map(|n| n.y + n.h).fold(0.0f32, f32::max);
    g.set_source_height(src_end + 20.0);
    g.set_habits_top(habits_top);
    // загрузка дня по часам 09–21: цвет списка, где в этот час задача со временем
    let mut cells = vec![Color::from_argb_u8(0, 0, 0, 0); 12];
    for r in &rows {
        if let Some(h) = r.when.get(0..2).and_then(|x| x.parse::<usize>().ok()).filter(|_| r.when.len() == 5) {
            if (9..21).contains(&h) { cells[h - 9] = r.hue; }
        }
    }
    g.set_hour_cells(model(cells));
    g.set_today_src(model(src));
    g.set_today_wires(model(wires));
    g.set_rows_top(rows_top);
    g.set_claude_y(claude_y);
    g.set_habits_y(habits_y);
    g.set_habits_done(hs0.iter().filter(|h| hb::is_done(log0, &h["id"], &tdy)).count() as i32);

    // «Дальше»
    let nx = nx0;
    let at = next_at;
    g.set_next_at(at.map(|x| x as i32).unwrap_or(-1));
    if let Some(i) = at {
        g.set_next_time(rows[i].when.clone());
        g.set_next_meta(ss(format!("{} · {}", rows[i].when, rows[i].list.to_uppercase())));
    }
    g.set_day_rows(model(rows.clone()));
    if nx.is_object() {
        g.set_next_title(ss(text(&nx["task"]["title"])));
        let why = sputnik_core::small::next_reason(&nx["task"], &app.layer["tasks"], &tdy, |due| {
            sputnik_core::when::when_text(&due[..10.min(due.len())], None, d).0.to_lowercase()
        });
        g.set_next_why(ss(if rows.first().is_some_and(|r|r.featured) {t!("Главная задача дня").into()} else {why}));
    } else {
        g.set_next_title("".into());
        g.set_next_why("".into());
    }

    // встречи
    let mut evs: Vec<Chip> = app.events_on(&tdy).iter().filter(|e|super::relations::in_space(app,e)).map(|e| event_chip(app,e)).collect();
    for (list,t) in app.tasks_on(&tdy) {
        for b in sputnik_core::planning::sessions(app.lt(s(&t["id"]))).iter().filter(|b| b["day"] == tdy) {
            evs.push(Chip { title:ss(format!("{} · {}",s(&b["e"]),s(&t["title"]))), time:ss(text(&b["s"])),
                id:ss(text(&t["id"])), list_id:ss(list.clone()), kind:1, hue:list_hue(app,&list), done:App::is_done(&t) });
        }
    }
    evs.sort_by(|a,b| a.time.as_str().cmp(b.time.as_str()));
    let tomorrow = (d + chrono::Duration::days(1)).to_string();
    let mut deadlines = vec![];
    for day in [&tdy,&tomorrow] {
        for (list,t) in app.tasks_on(day) {
            if day10(&t["due"]) != *day || App::is_done(&t) || app.ll(&list)["quiet"] == true || (list.starts_with("sh:") && !app.mine(&t)) { continue; }
            let l = app.lt(s(&t["id"]));
            let time = s(&l["slot"]["s"]);
            let blocks = sputnik_core::planning::sessions(l);
            let note = if blocks.is_empty() { t!(" · нет сессий") }
                else if blocks.iter().any(|b| sputnik_core::planning::after_due(b,day,time)) { t!(" · после срока") } else { "" };
            let mut r = row(app,&list,&t);
            r.when = ss(format!("{} {time}{note}",if day == &tdy { t!("Сегодня") } else { t!("Завтра") }));
            deadlines.push(r);
        }
    }
    g.set_deadlines(model(deadlines));
    g.set_today_events(model(evs));

    // привычки
    let log = app.habit_log();
    let hs: Vec<HabitChip> = app.space_habits().iter().filter(|h| hb::scheduled_on(h, log, &tdy)).map(|h| habit_chip(h, log, &tdy)).collect();
    g.set_today_habits(model(hs));

    // входящие
    let inbox: Vec<InboxRow> = app.inbox_items().iter().map(|x| {
        let lid = text(&x["listId"]);
        InboxRow { list_id: ss(lid.clone()), id: ss(text(&x["task"]["id"])), title: ss(text(&x["task"]["title"])),
            list: ss(app.list_name(&lid)), when: ss(day10(&x["task"]["due"])) }
    }).collect();
    g.set_inbox(model(inbox));

    // разбор строки
    let (und, dest) = understood(app, &u.quick);
    g.set_understood(strings(und));
    g.set_dest(ss(dest));
}

pub fn understood(app: &App, line: &str) -> (Vec<String>, String) {
    if line.trim().is_empty() {
        return (vec![], String::new());
    }
    let tdy = today_s();
    let p = route::parse_line(line, hb::now().date(), &json!({}));
    let und: Vec<String> = td::understood(&p, &tdy).iter().map(|x| {
        if x["kind"] == "when" && (!p["day"].is_null() || !p["time"].is_null()) { t!("Срок · {}",text(&x["text"])) }
        else { text(&x["text"]) }
    }).collect();
    let r = route::route(line, &app.space_boards(), &app.layer, &app.tasks, None, crate::state::now_ms());
    let dest = r.first().map(|x| app.list_name(s(&x["listId"]))).unwrap_or_default();
    (und, dest)
}

pub fn event_chip(app:&App,e: &Value) -> Chip {
    let time = sputnik_core::calendar::local_dt(s(&e["start"]["dateTime"])).map(|d| d.format("%H:%M").to_string()).unwrap_or_default();
    let bd = App::is_birthday(e);
    Chip {
        title: ss(App::event_title(e)),
        hue: app.spheres().iter().find(|sp|sp["id"]==super::relations::sphere(app,e)).map(|sp|color(&sputnik_core::spheres::sphere_color(sp))).unwrap_or_else(||if bd { color("gold") } else { color("work") }),
        done: false,
        kind: if bd { 3 } else { 0 },
        list_id: ss(text(&e["calId"])),
        id: ss(format!("{}|{}", text(&e["calId"]), text(&e["id"]))),
        time: ss(if time.is_empty() { t!("весь день").to_string() } else { time }),
    }
}

pub fn habit_color(h: &Value) -> Color {
    let c = s(&h["color"]);
    if c.is_empty() { color("gold") } else { color(c) }
}

/// Значок привычки — первая буква названия в кружке цвета привычки (эмодзи в шрифтах окна нет).
pub fn habit_icon(h: &Value) -> String {
    text(&h["name"]).chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "·".into())
}

pub fn habit_chip(h: &Value, log: &Value, day: &str) -> HabitChip {
    HabitChip {
        id: ss(text(&h["id"])),
        name: ss(text(&h["name"])),
        icon: ss(habit_icon(h)),
        hue: habit_color(h),
        done: hb::is_done(log, &h["id"], day),
        count: hb::count_on(log, h, day) as i32,
        goal: hb::goal_n(h) as i32,
    }
}

use sputnik_core::calendar as orbit_cal;

fn assignment(meta: &Value, me: &str, list: &str, task: &Value, project: &str, space: &str) -> Option<crate::Assignment> {
    if me.is_empty() || App::is_done(task) { return None; }
    let watcher = meta["who"] != me && meta["watcher"] == me;
    if !watcher && meta["who"] != me { return None; }
    let mut action = "";
    for entry in a(&meta["pipeReviews"]).iter().rev() {
        let track = s(&entry["track"]);
        let state = if track == list { meta } else { &meta["placements"][track] };
        let latest = sputnik_core::production::review(meta,track,s(&state["status"]),&state["stageLog"]);
        if latest.is_object() { action = s(&latest["action"]); break; }
    }
    let other = s(&meta[if watcher {"who"} else {"watcher"}]);
    let mut context = space.to_owned();
    if !other.is_empty() {
        context.push_str(" · ");
        context.push_str(if watcher {t!("Исполнитель")} else {t!("Смотритель")});
        context.push_str(" · ");
        context.push_str(super::team::display_account(other));
    }
    let (due,_) = due_text(task,&meta["slot"]);
    if !due.is_empty() { context.push_str(&format!(" · {due}")); }
    let label = match (watcher,action) {
        (true,"request") => t!("Проверить"),
        (false,"fix"|"back") => t!("Доработать"),
        (true,_) => t!("Посмотреть"),
        (false,"request") => t!("На ревью"),
        _ => t!("Открыть"),
    };
    Some(crate::Assignment { project:ss(project), list_id:ss(list), id:ss(s(&task["id"])),
        title:ss(s(&task["title"])), context:ss(context), watcher, action:ss(label) })
}

fn summary(app:&App,g:&S,rows:&[TaskRow],day:&str) {
    let now = orbit_cal::now_min();
    let mut open: Vec<_> = rows.iter().filter(|r|!r.done).cloned().collect();
    open.sort_by_key(|r| {
        let m = app.lt(&r.id);
        let start = s(&m["planTime"]);
        let ready = m["planDay"] == day && !start.is_empty() && orbit_cal::to_min(start)<=now;
        (!ready,!r.featured)
    });
    let focus = open.first().cloned().unwrap_or_default();
    let mut team = vec![];
    let mut role = String::new();
    for list in app.space_boards() {
        let id = s(&list["id"]);
        if !id.starts_with("sh:") || app.ll(id)["quiet"]==true {continue;}
        let name = if app.native {text(&app.current_doc()["title"])} else {app.list_name(id)};
        for task in app.tasks_of(id) {
            if let Some(item) = assignment(app.lt(s(&task["id"])),&app.shared.me,id,task,&app.team.current,&name) {
                if item.id == focus.id && item.list_id == focus.list_id {
                    role = format!("{} · {}",t!("Я исполнитель"),item.context);
                } else {team.push(item);}
            }
        }
    }
    // In All spaces, use only cached documents for this signed-in account.
    if app.active_space.is_empty() && !app.native && !app.flags.need_login {
        for (project,doc) in o(&app.team.data()["docs"]) {
            let me = &app.team.email;
            if !doc["people"][me].is_string() {continue;}
            let generated;
            let surface = if doc["surface"].is_object() {&doc["surface"]} else {
                generated = sputnik_core::workspace::surface(doc);
                &generated
            };
            for (list,tasks) in o(&surface["tasks"]) {
                for task in a(tasks) {
                    let meta = &surface["layer"]["tasks"][s(&task["id"])];
                    if let Some(item) = assignment(meta,me,list,task,project,s(&doc["title"])) {team.push(item);}
                }
            }
        }
    }
    team.sort_by_key(|r| (r.action != t!("Проверить") && r.action != t!("Доработать"),r.watcher));
    open.retain(|r|r.id != focus.id && !team.iter().any(|a|a.id==r.id && a.list_id==r.list_id));
    g.set_focus_task(focus);
    g.set_focus_role(ss(role));
    g.set_assignments(model(team));
    g.set_remaining(model(open));
}

fn orbit(app:&App,g:&S,day:&str,items:&[(String,Value)]) {
    use crate::DayArc;
    let now = orbit_cal::now_min();
    g.set_orbit_minute(now as i32);
    g.set_orbit_clock(ss(orbit_cal::from_min(now)));
    let mut agenda = vec![];
    let mut slots = vec![];
    for x in calendar::day_items(app,&Ui::default(),day) {
        if x.chip.kind == 2 {continue;}
        if let Some((a,b)) = x.s {
            if b>a {
                slots.push((a as i64,b as i64,x.chip.kind,x.chip.title));
            } else if x.chip.kind == 0 {
                agenda.push(DayArc{start:a as i32,end:a as i32,kind:0,
                    label:ss(format!("{} · {}",orbit_cal::from_min(a as i64),x.chip.title))});
            }
        } else if matches!(x.chip.kind,0 | 3) {
            agenda.push(DayArc{start:-1,end:-1,kind:6,label:ss(t!("Весь день · {}",x.chip.title))});
        }
    }
    for (_,task) in items {
        if App::is_done(task) {continue;}
        let m = app.lt(s(&task["id"]));
        for (kind,date,time,caption) in [(4,s(&m["planDay"]),s(&m["planTime"]),t!("Начать")),
            (5,s(&task["due"]).get(..10).unwrap_or(""),s(&m["slot"]["s"]),t!("Сдать"))] {
            if date != day || time.is_empty() {continue;}
            let at = orbit_cal::to_min(time) as i32;
            agenda.push(DayArc{start:at,end:at,kind,label:ss(format!("{time} · {caption} · {}",s(&task["title"])))});
        }
    }
    slots.sort_by_key(|x|x.0);
    let mut next = String::new();
    let mut conflict = String::new();
    let mut until = 0;
    let mut arcs = vec![];
    let range = |a,b| format!("{}–{}",orbit_cal::from_min(a),orbit_cal::from_min(b));
    for (a,b,k,title) in &slots {
        let (a,b) = (*a,*b);
        let label = format!("{} · {}",range(a,b),title);
        if b>now && next.is_empty() {
            let hint = if a<=now {t!("Сейчас").to_string()} else {t!("через {} мин",a-now)};
            next = format!("{label} · {hint}");
        }
        let arc = DayArc{start:a as i32,end:b as i32,kind:*k,label:ss(label)};
        agenda.push(arc.clone());
        arcs.push(arc);
        if a<until {
            let label=range(a,b.min(until));
            if conflict.is_empty() {conflict=label.clone();}
            arcs.push(DayArc {start:a as i32,end:b.min(until) as i32,kind:3,label:ss(label)});
        }
        until=until.max(b);
    }
    let (busy,_)=sputnik_core::dashboard::load(0,1440,slots.iter().map(|x|(x.0,x.1)).collect());
    agenda.sort_by_key(|x|x.start);
    g.set_busy_minutes(busy as i32);
    g.set_agenda(model(agenda));
    g.set_day_arcs(model(arcs));
    g.set_orbit_next(ss(next));
    g.set_orbit_conflict(ss(conflict));
    let mut undated=vec![];
    for l in app.space_boards() {
        let id=text(&l["id"]);
        if app.ll(&id)["quiet"]==true {continue;}
        for x in app.tasks_of(&id) {
            if App::top(x) && !App::is_done(x) && day10(&x["due"]).is_empty() && !sputnik_core::planning::planned(app.lt(s(&x["id"])),day)
                && (!id.starts_with("sh:") || (app.mine(x) && s(&app.lt(s(&x["id"]))["who"]).is_empty() && app.lt(s(&x["id"]))["watcher"] != app.shared.me)) {
                undated.push(row(app,&id,x));
            }
        }
    }
    g.set_undated(model(undated));
}
