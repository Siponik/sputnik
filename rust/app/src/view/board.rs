//! Модели «Доски»: колонка списков по сферам, доска в одном из четырёх видов.
use super::*;
use crate::{ArchRow, Card, Column, StkItem, Opt, PipeBlock, PipeRow, PipeSeg, SideRow, Sub};
use sputnik_core::{stickers as stk, templates as tpl, t};

pub fn view_of(app: &App, list: &str) -> String {
    let b = app.board(list);
    let v = s(&b["view"]);
    if v.is_empty() { "kanban".into() } else { v.into() }
}

pub(super) fn board_filter_matches(app: &App, task: &Value, u: &Ui) -> bool {
    let meta = app.lt(s(&task["id"]));
    if !u.board_label_filters.is_empty() && !a(&meta["labels"]).iter().any(|id| u.board_label_filters.iter().any(|filter| s(id) == filter.as_str())) { return false; }
    let who = s(&meta["who"]);
    if !u.board_who_filters.is_empty() && !u.board_who_filters.iter().any(|filter| if filter == "__none__" { who.is_empty() } else { who == filter.as_str() }) { return false; }
    let prio = n(&meta["priority"]).unwrap_or(0.0) as i32;
    if !u.board_prio_filters.is_empty() && !u.board_prio_filters.iter().any(|filter| match filter.as_str() { "high" => prio == 1, "medium" => prio == 2, "low" => prio == 3, "none" => prio == 0, _ => false }) { return false; }
    let due = day10(&task["due"]);
    let range_from = filter_date(&u.board_due_from);
    let range_to = filter_date(&u.board_due_to);
    let range_active = range_from.is_some() || range_to.is_some();
    let range_match = range_active && !due.is_empty()
        && range_from.as_ref().map_or(true, |from| due.as_str() >= from.as_str())
        && range_to.as_ref().map_or(true, |to| due.as_str() <= to.as_str());
    let due_filter_match = if !u.board_due_filters.is_empty() {
        let today = today_s();
        let tomorrow = sputnik_core::dates::ymd(sputnik_core::dates::add_days(sputnik_core::dates::parse_ymd(&today).unwrap(), 1));
        let week = sputnik_core::dates::ymd(sputnik_core::dates::add_days(sputnik_core::dates::parse_ymd(&today).unwrap(), 7));
        u.board_due_filters.iter().any(|filter| match filter.as_str() {
            "overdue" => !due.is_empty() && due < today && !App::is_done(task),
            "today" => due == today,
            "tomorrow" => due == tomorrow,
            "week" => !due.is_empty() && due > today && due <= week,
            "none" => due.is_empty(),
            _ => false,
        })
    } else { false };
    if (!u.board_due_filters.is_empty() || range_active) && !(due_filter_match || range_match) { return false; }
    true
}

fn filter_date(input: &str) -> Option<String> {
    let value = input.trim();
    if sputnik_core::dates::parse_ymd(value).is_some() { return Some(value.to_string()); }
    let mut parts = value.split('.');
    let (Some(day), Some(month), Some(year), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return None };
    if day.len() != 2 || month.len() != 2 || year.len() != 4 { return None; }
    let ymd = format!("{year}-{month}-{day}");
    sputnik_core::dates::parse_ymd(&ymd).map(|_| ymd)
}

fn card(app: &App, list: &str, t: &Value, sel: &str) -> Card {
    let id = s(&t["id"]);
    let l = app.lt(id);
    let source=t["_source"].as_str().unwrap_or(list);
    let list=source;
    let definitions = app.board(list);
    let selected: Vec<&Value> = a(&l["labels"]).iter().filter_map(|id| a(&definitions["labels"]).iter().find(|x| x["id"] == *id)).collect();
    let (due, late) = due_text(t, &l["slot"]);
    let subs = app.subtasks(list, id);
    let who = if (app.flags.demo || list.starts_with("sh:")) && t_(&l["who"]) {
        let w = s(&l["who"]);
        if w == app.shared.me { t!("я").to_string() } else { sputnik_core::sharedcore::name_of(&l["who"]) }
    } else { t!("Без исполнителя").to_string() };
    let linked = if a(&l["group"]).is_empty() { vec![] } else { app.task_tracks(list,id) };
    let tracks = linked.iter().take(3).filter_map(|(board,key)| {
        let task = app.task(board,key)?;
        let shape = app.board(board);
        let cols = a(&shape["cols"]);
        let stage = cols.get(app.stage_index(board,board,task,cols))?;
        Some(Opt {
            id:ss(key), label:ss(text(&task["title"])), hint:ss(text(&stage["name"])),
            on:App::is_done(task), hue:list_hue(app,board),
        })
    }).collect();
    Card {
        has_date: !due.is_empty(), pipeline: definitions["view"] == "pipe",
        chips: model(selected.iter().map(|x| Opt { label: ss(text(&x["name"])), hue: color(&tpl::col_color(x)), ..Default::default() }).collect()),
        tracks:model(tracks), extra_tracks:linked.len().saturating_sub(3) as i32,
        list_id: ss(list),
        id: ss(id),
        title: ss(text(&t["title"])),
        hue: list_hue(app, list),
        due: ss(if due.is_empty() { t!("БЕЗ СРОКА").to_string() } else { due.replace(&t!("просрочено · {}", ""), "").replace(&t!("сегодня, {}", ""), "").to_uppercase() }),
        overdue: late && !App::is_done(t),
        prio: n(&l["priority"]).unwrap_or(0.0) as i32,
        subs: ss(if subs.is_empty() { String::new() } else { format!("{}/{}", subs.iter().filter(|x| App::is_done(x)).count(), subs.len()) }),
        note: !s(&t["notes"]).trim().is_empty(),
        done: App::is_done(t),
        who: ss(who),
        pin: t_(&l["pin"]),
        sub_done: subs.iter().filter(|x| App::is_done(x)).count() as i32,
        sub_total: subs.len() as i32,
        tag: ss(super::flow::badge(app,list,t).unwrap_or_else(|| { let p = text(&l["project"]); if p.is_empty() { text(&l["client"]) } else { p } }.to_uppercase())),
        labels: ss(selected.iter().map(|x| text(&x["name"])).collect::<Vec<_>>().join(" · ")),
        label_hue: selected.first().map(|x| color(&tpl::col_color(x))).unwrap_or(color("")),
        sel: !sel.is_empty() && sel == id,
    }
}

fn t_(v: &Value) -> bool {
    sputnik_core::j::t(v)
}

pub fn side(app: &App, cur: &str) -> Vec<SideRow> {
    let mut groups = app.space_spheres();
    let lists: Vec<_> = app.space_lists().map(|list| (list, app.list_sphere(list).unwrap_or_default())).collect();
    if lists.iter().any(|(_, sphere)| sphere.is_empty()) {
        let name = if groups.is_empty() { "" } else { t!("Без сферы") };
        groups.push(json!({"id": "", "name": name}));
    }
    let mut out = vec![];
    for gr in groups {
        let gid = text(&gr["id"]);
        if !s(&gr["name"]).is_empty() {
            out.push(SideRow { id: ss(gid.clone()), name: ss(text(&gr["name"])), count: 0, header: true,
                hue: color(&sputnik_core::spheres::sphere_color(&gr)), active: false, view: ss("") });
        }
        for (l, _) in lists.iter().filter(|(_, group)| group == &gid) {
            let id = s(&l["id"]);
            let open = app.tasks_of(id).iter().filter(|t| App::top(t) && !App::is_done(t)).count();
            out.push(SideRow { id: ss(id), name: ss(text(&l["title"])), count: open as i32, header: false, hue: list_hue(app, id), active: id == cur, view: ss(view_of(app, id)) });
        }
    }
    out
}

pub fn render(app: &App, u: &mut Ui, g: &S) {
    let started = std::time::Instant::now();
    let lists: Vec<_> = app.space_lists().collect();
    if u.board.is_empty() || !lists.iter().any(|l| l["id"] == u.board.as_str()) {
        u.board = lists.first().map(|l| text(&l["id"])).unwrap_or_default();
    }
    let id = u.board.clone();
    g.set_side_list_sphere(ss(u.sph.clone().unwrap_or_else(|| app.sphere_of(&id).unwrap_or_default())));
    g.set_side(model(side(app, &id)));
    g.set_arch_open(u.arch);
    if u.arch {
        archive(app, u, g);
    }
    super::spheres::render(app, u, g);
    if g.get_board_id().as_str() != id || u.arch || g.get_sph_open() {
        g.set_board_card_grabbed(false);
    }
    g.set_board_id(ss(id.clone()));
    if id.is_empty() {
        if u.task.is_none(){u.flow=Default::default();g.set_flow_tab(ss(""));}
        u.board_label_filters.clear(); u.board_who_filters.clear(); u.board_prio_filters.clear(); u.board_due_filters.clear();
        u.board_label_query.clear(); u.board_who_query.clear();
        g.set_board_labels(model::<Opt>(vec![])); g.set_board_assignees(model::<Opt>(vec![]));
        g.set_board_priorities(model::<Opt>(vec![])); g.set_board_dues(model::<Opt>(vec![]));
        g.set_board_filter_label_query(ss("")); g.set_board_filter_who_query(ss(""));
        g.set_board_filter_active_count(0); g.set_board_filter_result_count(0);
        g.set_board_label_selected_count(0); g.set_board_who_selected_count(0);
        g.set_board_priority_selected_count(0); g.set_board_due_selected_count(0); g.set_board_quick_mine(false);
        g.set_board_title("".into());
        return;
    }
    g.set_board_title(ss(app.list_name(&id)));
    g.set_board_hue(list_hue(app, &id));
    let b = app.board(&id);
    let linked=app.linked(&id);
    let task_rows: Vec<Value> = app.tasks_of(&id).iter().filter(|task| App::top(task)).chain(linked.iter()).cloned().collect();
    g.set_flow_count(linked.len() as i32);
    if u.task.is_none(){super::flow::render(app,u,g,&id,&task_rows);}
    let label_ids: Vec<String> = a(&b["labels"]).iter().map(|label| text(&label["id"])).collect();
    u.board_label_filters.retain(|filter| label_ids.contains(filter));
    let label_query = u.board_label_query.to_lowercase().replace('ё', "е");
    let mut label_opts: Vec<Opt> = a(&b["labels"]).iter().filter_map(|label| {
        let id = text(&label["id"]);
        let selected = u.board_label_filters.contains(&id);
        let name = text(&label["name"]);
        if !selected && !name.to_lowercase().replace('ё', "е").contains(label_query.as_str()) { return None; }
        let count = task_rows.iter().filter(|task| a(&app.lt(s(&task["id"]))["labels"]).iter().any(|tag| s(tag) == id.as_str())).count();
        Some(Opt { id: ss(id), label: ss(name), hint: ss(count.to_string()), hue: color(&tpl::col_color(label)), on: selected })
    }).collect();
    label_opts.sort_by(|x, y| y.on.cmp(&x.on).then_with(|| x.label.to_lowercase().cmp(&y.label.to_lowercase())));
    g.set_board_labels(model(label_opts));
    let mut assignees: Vec<(String, String, i32)> = task_rows.iter().map(|task| {
        let who = s(&app.lt(s(&task["id"]))["who"]).to_string();
        let name = if who.is_empty() { t!("Без исполнителя").to_string() }
            else if who == app.shared.me { t!("я").to_string() }
            else { sputnik_core::sharedcore::name_of(&json!(who)) };
        (who, name, 1)
    }).collect();
    assignees.sort_by(|x, y| x.0.cmp(&y.0));
    let mut people: Vec<(String, String, i32)> = vec![];
    for (who, name, _) in assignees {
        if let Some(person) = people.iter_mut().find(|person| person.0 == who) { person.2 += 1; }
        else { people.push((who, name, 1)); }
    }
    let valid_people: Vec<String> = people.iter().map(|person| person.0.clone()).collect();
    u.board_who_filters.retain(|filter| filter.as_str() == "__none__" || valid_people.contains(filter));
    let who_query = u.board_who_query.to_lowercase().replace('ё', "е");
    let none_count = task_rows.iter().filter(|task| s(&app.lt(s(&task["id"]))["who"]).is_empty()).count();
    let mut who_opts: Vec<Opt> = vec![Opt { id: ss("__none__"), label: ss(t!("Без исполнителя").to_string()), hint: ss(none_count.to_string()), hue: color(""), on: u.board_who_filters.iter().any(|x| x == "__none__") }];
    who_opts.extend(people.into_iter().filter(|person| !person.0.is_empty()).filter_map(|(who, name, count)| {
        let selected = u.board_who_filters.contains(&who);
        if !selected && !name.to_lowercase().replace('ё', "е").contains(who_query.as_str())
            && !who.to_lowercase().replace('ё', "е").contains(who_query.as_str()) { return None; }
        Some(Opt { id: ss(who.clone()), label: ss(name), hint: ss(count.to_string()), hue: if who == app.shared.me { color("accent") } else { color("green") }, on: selected })
    }));
    who_opts.sort_by(|x, y| y.on.cmp(&x.on).then_with(|| x.label.to_lowercase().cmp(&y.label.to_lowercase())));
    // «Без исполнителя» остаётся первым, а выбранные участники закрепляются над поисковой выдачей.
    who_opts.sort_by_key(|opt| if opt.id.as_str() == "__none__" { 0 } else if opt.on { 1 } else { 2 });
    g.set_board_assignees(model(who_opts));
    let priority_defs = [("high", "Высокий", 1), ("medium", "Средний", 2), ("low", "Низкий", 3), ("none", "Без приоритета", 0)];
    g.set_board_priorities(model(priority_defs.iter().map(|(key, label, value)| {
        let count = task_rows.iter().filter(|task| n(&app.lt(s(&task["id"]))["priority"]).unwrap_or(0.0) as i32 == *value).count();
        Opt { id: ss(*key), label: ss(sputnik_core::i18n::tr(label)), hint: ss(count.to_string()), hue: color(""), on: u.board_prio_filters.iter().any(|x| x == key) }
    }).collect()));
    let today = today_s();
    let tomorrow = sputnik_core::dates::ymd(sputnik_core::dates::add_days(sputnik_core::dates::parse_ymd(&today).unwrap(), 1));
    let week = sputnik_core::dates::ymd(sputnik_core::dates::add_days(sputnik_core::dates::parse_ymd(&today).unwrap(), 7));
    let due_defs = [("overdue", "Просрочено"), ("today", "Сегодня"), ("tomorrow", "Завтра"), ("week", "Эта неделя"), ("none", "Без срока")];
    g.set_board_dues(model(due_defs.iter().map(|(key, label)| {
        let count = task_rows.iter().filter(|task| {
            let due = day10(&task["due"]);
            match *key { "overdue" => !due.is_empty() && due < today && !App::is_done(task), "today" => due == today,
                "tomorrow" => due == tomorrow, "week" => !due.is_empty() && due > today && due <= week, "none" => due.is_empty(), _ => false }
        }).count();
        Opt { id: ss(*key), label: ss(sputnik_core::i18n::tr(label)), hint: ss(count.to_string()), hue: color(""), on: u.board_due_filters.iter().any(|x| x == key) }
    }).collect()));
    g.set_board_filter_label_query(ss(u.board_label_query.clone()));
    g.set_board_filter_who_query(ss(u.board_who_query.clone()));
    g.set_board_due_from(ss(u.board_due_from.clone()));
    g.set_board_due_to(ss(u.board_due_to.clone()));
    let range_active = filter_date(&u.board_due_from).is_some() || filter_date(&u.board_due_to).is_some();
    let delayed = view_of(app, &id) == "pipe" && u.slow_list == id;
    g.set_board_filter_active_count((usize::from(delayed) + u.board_label_filters.len() + u.board_who_filters.len() + u.board_prio_filters.len() + u.board_due_filters.len() + if range_active { 1 } else { 0 }) as i32);
    g.set_board_label_selected_count(u.board_label_filters.len() as i32);
    g.set_board_who_selected_count(u.board_who_filters.len() as i32);
    g.set_board_priority_selected_count(u.board_prio_filters.len() as i32);
    g.set_board_due_selected_count((u.board_due_filters.len() + if range_active { 1 } else { 0 }) as i32);
    g.set_board_quick_mine(id.starts_with("sh:") && !app.shared.me.is_empty());
    g.set_side_spheres(side(app, &id).iter().filter(|r| r.header).count() as i32);
    let view = view_of(app, &id);
    if view != "kanban" {
        g.set_board_card_grabbed(false);
    }
    g.set_board_view(ss(view.clone()));
    g.set_board_colw(n(&app.ll(&id)["colw"]).unwrap_or(300.0).clamp(200.0, 360.0) as f32);
    g.set_archived(app.archived(&id).len() as i32);
    let cols = app.projected_columns(&id,&linked);
    g.set_board_first_column(ss(cols.first().map(|(col, _)| s(&col["id"])).unwrap_or_default()));
    g.set_board_tip(ss(t!("Стрелка на строке переводит задачу на следующий этап.")));
    match view.as_str() {
        "list" => {
            let mut cs = stickers_by_due(app, &id, "", u);
            for c in cs.iter_mut() {
                let open: Vec<Card> = slint::Model::iter(&c.cards).filter(|x| !x.done).collect();
                c.count = open.len() as i32;
                c.cards = model(open);
            }
            cs.retain(|c| c.count > 0);
            g.set_board_open(cs.iter().map(|c| c.count).sum());
            g.set_board_tip(ss(t!("Вид «Список» удобен для учёбы: видно, сколько уроков пройдено.")));
            g.set_board_filter_result_count(cs.iter().map(|c| c.count).sum());
            g.set_columns(model(cs));
        }
        "stickers" => {
            g.set_stk_by(ss(if u.stk_by == "due" { "due" } else { "label" }));
            g.set_stk_visible_width(u.stk_width);
            let cols = if u.stk_by == "due" { stickers_by_due(app, &id, &u.board_sel, u) } else { stickers(app, &id, &u.board_sel, u) };
            stk_place(g, &cols, u);
            g.set_board_filter_result_count(cols.iter().map(|c| c.count).sum());
            g.set_columns(model(cols));
            let week = sputnik_core::dates::ymd(sputnik_core::dates::add_days(sputnik_core::dates::parse_ymd(&today_s()).unwrap(), -7));
            let mut done: Vec<Value> = app.tasks_of(&id).iter().filter(|t| App::top(t) && App::is_done(t) && day10(&t["completed"]) >= week).cloned().collect();
            done.sort_by(|a0, b0| s(&b0["completed"]).cmp(s(&a0["completed"])));
            g.set_stk_jar(done.len() as i32);
            g.set_stk_last(ss(done.first().map(|t| t!("Последнее: «{}» · {}. Сделанный стикер падает сюда.", text(&t["title"]),
                sputnik_core::when::when_text(&day10(&t["completed"]), None, sputnik_core::dates::parse_ymd(&today_s()).unwrap()).0.to_lowercase())).unwrap_or_else(|| t!("Сделанный стикер падает сюда.").into())));
            g.set_board_tip(ss(t!("Сделанное уходит в баночку сразу.")));
        }
        "pipe" => {
            let names: Vec<String> = cols.iter().map(|c| text(&c.0["name"])).collect();
            g.set_stages(strings(names.clone()));
            let today = sputnik_core::habits::now().date();
            let only_slow = u.slow_list == id;
            let mut slow_count = 0;
            let mut rows = vec![];
            let mut tracks=std::collections::HashMap::<String,Value>::new();
            for (_,ts) in &cols {
                for t in ts {
                    if !board_filter_matches(app, t, u) { continue; }
                    let source=t["_source"].as_str().unwrap_or(&id);
                    let track=if source==id {id.clone()}else{app.track(&id,source)};
                    let shape=tracks.entry(track.clone()).or_insert_with(||app.board(&track));
                    let stages=a(&shape["cols"]);
                    let ci=app.stage_index(&track,source,t,stages);
                    let Some(c)=stages.get(ci) else{continue};
                    let l = app.lt(s(&t["id"]));
                    let production=if track==source {l}else{&l["placements"][&track]};
                    let (due, late) = due_text(t, &l["slot"]);
                    if u.pipe_gallery && u.pipe_stage>0 && names.get((u.pipe_stage-1) as usize).is_some_and(|x|x!=s(&c["name"])) {continue;}
                    let days = sputnik_core::stagelog::elapsed(production,s(&c["id"]),today).unwrap_or(-1);
                    let slow = days >= sputnik_core::production::threshold(&app.ll(&id)["flow"],s(&c["id"])) && !App::is_done(t) && ci+1<stages.len();
                    if slow { slow_count += 1; }
                    if only_slow && !slow { continue; }
                    let p = if u.pipe_by=="process" {text(&shape["name"])} else if u.pipe_by=="source" {app.list_name(source)} else {text(&l["project"])};
                    let prio = n(&l["priority"]).unwrap_or(2.0) as i32;
                    let mut meta = vec![];
                    if source!=id {meta.push(format!("↗ {}",app.list_name(source)));}
                    if !p.is_empty() { meta.push(p.clone()) }
                    let due_plan=s(&l["plan"][s(&c["id"])]);
                    if !due_plan.is_empty(){meta.insert(0,due_plan.into());}
                    meta.push(if days >= 0 { t!("{} {} дн", text(&c["name"]).to_lowercase(), days) } else { text(&c["name"]).to_lowercase() });
                    if prio == 1 { meta.push("!!!".into()) }
                    let board_labels = a(&b["labels"]);
                    let task_labels: Vec<String> = a(&l["labels"]).iter().filter_map(|label_id| board_labels.iter().find(|label| label["id"] == *label_id).map(|label| text(&label["name"]))).collect();
                    meta.push(if task_labels.is_empty() { t!("Без меток").to_string() } else { task_labels.join(" · ") });
                    let assigned = s(&l["who"]);
                    meta.push(if assigned.is_empty() { t!("Без исполнителя").to_string() } else if assigned == app.shared.me { t!("я").to_string() } else { sputnik_core::sharedcore::name_of(&json!(assigned)) });
                    let preview = thumb(&l["preview"]);
                    rows.push(PipeRow { slow, route: ss(""), steps:strings(stages.iter().map(|x|text(&x["name"])).collect()),
                        list_id: ss(source), id: ss(s(&t["id"])), title: ss(text(&t["title"])), stage: ci as i32,
                        stage_name: ss(text(&c["name"])), project: ss(p), due: ss(if late { due.replace(&t!("просрочено · {}", ""), "") } else { due }), overdue: late && !App::is_done(t),
                        prio, done: App::is_done(t) || ci+1==stages.len(), meta: ss(meta.join(" · ")),
                        next_name: ss(stages.get(ci+1).map(|x|text(&x["name"])).unwrap_or_default()), group: ss(""), group_info: ss(""), first: false,
                        has_thumb: preview.is_some(), thumb: preview.unwrap_or_default(),
                        size: ss(if l["preview"]["w"].is_number() { format!("{} × {}", l["preview"]["w"], l["preview"]["h"]) } else { String::new() }),
                    });
                }
            }
            g.set_board_filter_result_count(rows.len() as i32);
            g.set_slow_count(slow_count);
            g.set_only_slow(only_slow);
            let by_stage = u.pipe_by == "stage";
            rows.sort_by(|a0, b0| a0.done.cmp(&b0.done).then(if by_stage { a0.stage.cmp(&b0.stage) } else { a0.project.cmp(&b0.project) }));
            let key = |r: &PipeRow| if r.done { t!("Готово").to_string() } else if by_stage { r.stage_name.to_string() } else if r.project.is_empty() { t!("Без проекта").to_string() } else { r.project.to_string() };
            let projects = { let mut v: Vec<String> = rows.iter().map(|r| r.project.to_string()).filter(|x| !x.is_empty()).collect(); v.sort(); v.dedup(); v.len() };
            for i in 0..rows.len() {
                let k = key(&rows[i]);
                let first = i == 0 || key(&rows[i - 1]) != k;
                rows[i].group = ss(k.clone());
                rows[i].first = first;
                if first {
                    let group = rows[i..].iter().take_while(|r| key(r) == k);
                    let cnt = group.clone().count();
                    let stages = |r: &PipeRow| slint::Model::iter(&r.steps).map(|name| name.to_string()).collect::<Vec<_>>();
                    let route = stages(&rows[i]);
                    if group.skip(1).all(|r| stages(r) == route) {
                        rows[i].route = ss(route.join(" → "));
                    }
                    rows[i].group_info = ss(format!("{cnt} {}", sputnik_core::habits::plural(cnt as i64, ["ассет", "ассета", "ассетов"])));
                }
            }
            g.set_pipe_info(ss(format!("{} {} · {} {}", rows.len(), sputnik_core::habits::plural(rows.len() as i64, ["ассет", "ассета", "ассетов"]), projects, sputnik_core::habits::plural(projects as i64, ["проект", "проекта", "проектов"]))));
            g.set_pipe_by(ss(u.pipe_by.clone()));
            g.set_pipe_open(ss(u.pipe_open.clone()));
            g.set_pipe_gallery(u.pipe_gallery);
            g.set_pipe_stage(u.pipe_stage - 1);
            if u.pipe_gallery {
                g.set_board_tip(ss(t!("Перетащи картинку на ассет, чтобы поставить превью.")));
            }
            if let Some(r)=rows.iter().find(|r|r.id.as_str()==u.pipe_open) {
                let source=r.list_id.as_str();
                let Some(t)=app.task(source,&u.pipe_open) else {return};
                let track=app.track(&id,source);
                let cols=app.columns(&track);
                let id=source.to_owned();
                let tid = s(&t["id"]).to_string();
                let l = app.lt(&tid);
                super::dialogs::task_people(app, source, l, g, true);
                g.set_pipe_folder(!s(&l["folder"]).is_empty());
                g.set_pipe_connections(model(super::flow::connections(app,source,t)));
                g.set_pipe_note(ss(text(&t["notes"])));
                super::notes::sync_task_note(g, true, &format!("{id}|{tid}"), &text(&t["notes"]));
                g.set_pipe_client(ss(text(&l["client"])));
                let d = day10(&t["due"]);
                g.set_pipe_due(ss(if d.is_empty() { t!("Без срока").to_string() } else { sputnik_core::when::when_text(&d, None, sputnik_core::habits::now().date()).0 }));
                // п.42: время и напоминания — как в окне задачи
                let (st, lab) = super::dialogs::time_of(&l["slot"]);
                g.set_pipe_time(ss(st));
                g.set_pipe_time_label(ss(lab));
                let (rv, k) = super::dialogs::reminds_of(&l["remind"]);
                g.set_pipe_reminds(model(rv));
                g.set_pipe_remind_n(k);
                g.set_pipe_prio(n(&l["priority"]).unwrap_or(2.0) as i32);
                let ci = rows.iter().find(|r| r.id.as_str() == tid).map(|r| r.stage as usize).unwrap_or(0);
                pipe_detail(app, &id, t, &cols, ci, g, &track);
                let names:Vec<_>=cols.iter().map(|c|text(&c.0["name"])).collect();
                g.set_pipe_prev(ss(if ci > 0 { t!("{} назад к {}", names[ci], names[ci - 1]) } else { String::new() }));
            }
            g.set_pipe(model(rows));
        }
        _ => {
            let last = cols.len().saturating_sub(1);
            let out: Vec<Column> = cols.iter().enumerate().map(|(i, (c, ts))| {
                let limit = n(&c["limit"]).unwrap_or(0.0) as i32;
                let done_col = i == last || c["id"] == "done";
                let filtered: Vec<&Value> = ts.iter().filter(|t| board_filter_matches(app, t, u)).collect();
                let mut cards: Vec<Card> = filtered.iter().map(|t| card(app, &id, t, &u.board_sel)).collect();
                if done_col && view == "kanban" && cards.len() > 6 {
                    let keep = cards.iter().position(|c| c.sel).map_or(6, |i| (i + 1).max(6));
                    cards.truncate(keep);
                }
                Column {
                    id: ss(text(&c["id"])), name: ss(text(&c["name"])), count: filtered.len() as i32, limit,
                    over: limit > 0 && filtered.len() as i32 > limit, done: done_col, hue: color(&tpl::col_color(c)), cards: model(cards),
                }
            }).collect();
            g.set_board_flow(ss(out.iter().map(|c| c.name.to_uppercase()).collect::<Vec<_>>().join(" → ") + &t!(" · СТРЕЛКА НА КАРТОЧКЕ — СЛЕДУЮЩИЙ ЭТАП")));
            g.set_board_tip(ss(match out.iter().find(|c| c.limit > 0) {
                Some(c) if c.count >= c.limit => t!("В «{}» уже {} из {}. Закончи одну до новой.", c.name, c.count, c.limit),
                Some(c) => t!("В «{}» {} из {}. Можно взять ещё {}.", c.name, c.count, c.limit, c.limit - c.count),
                None => t!("Стрелка на карточке переводит её на следующий этап.").into(),
            }));
            // Замена модели уничтожает TouchArea, удерживающую указатель.
            if !g.get_board_card_grabbed() {
                g.set_board_filter_result_count(out.iter().map(|c| c.count).sum());
                g.set_columns(model(out));
            }
        }
    }
    u.board_ms = started.elapsed().as_millis();
}

/// Стикеры по меткам списка; сделанные сегодня ещё видны, раньше — в «баночке» (архив).
fn stickers(app: &App, id: &str, sel: &str, u: &Ui) -> Vec<Column> {
    let labels = a(&app.board(id)["labels"]).to_vec();
    let tdy = today_s();
    let items: Vec<Value> = app.tasks_of(id).iter().chain(app.linked(id).iter()).filter(|t| App::top(t) && (!App::is_done(t) || day10(&t["completed"]) == tdy) && board_filter_matches(app, t, u)).cloned().collect();
    let ordered = stk::order(&items, &app.layer["tasks"], &tdy, s(&app.ll(id)["sort"]));
    let mut lanes: Vec<(Value, Vec<Value>)> = labels.iter().map(|label| (label.clone(), vec![])).collect();
    let mut misc = vec![];
    for t in ordered {
        let selected = a(&app.lt(s(&t["id"]))["labels"]);
        let primary = if u.board_label_filters.len() != 1 {
            selected.iter().find_map(|selected| labels.iter().find(|label| s(&label["id"]) == s(selected)).map(|label| text(&label["id"]))).unwrap_or_default()
        } else { u.board_label_filters[0].clone() };
        match lanes.iter_mut().find(|lane| s(&lane.0["id"]) == primary) {
            Some(x) => x.1.push(t),
            None => misc.push(t),
        }
    }
    let mut out: Vec<Column> = lanes.into_iter().filter(|x| !x.1.is_empty()).map(|(label, ts)| Column {
        id: ss(text(&label["id"])), name: ss(text(&label["name"])), count: ts.len() as i32, limit: 0, over: false, done: false,
        hue: color(&tpl::col_color(&label)), cards: model(ts.iter().map(|t| card(app, id, t, sel)).collect()),
    }).collect();
    out.push(Column { id: ss(""), name: ss(t!("Разное")), count: misc.len() as i32, limit: 0, over: false, done: false, hue: color(""),
        cards: model(misc.iter().map(|t| card(app, id, t, sel)).collect()) });
    // пустые метки — тоже колонкой, чтобы было куда добавить
    for label in &labels {
        if !out.iter().any(|c| c.id.as_str() == s(&label["id"])) {
            out.push(Column { id: ss(text(&label["id"])), name: ss(text(&label["name"])), count: 0, limit: 0, over: false, done: false,
                hue: color(&tpl::col_color(label)), cards: model(vec![]) });
        }
    }
    out
}

/// Стикеры по срокам: просрочено, сегодня, завтра, на неделе, позже, без срока.
fn stickers_by_due(app: &App, id: &str, sel: &str, u: &Ui) -> Vec<Column> {
    let tdy = today_s();
    let d0 = sputnik_core::dates::parse_ymd(&tdy).unwrap();
    let plus = |k| sputnik_core::dates::ymd(sputnik_core::dates::add_days(d0, k));
    let (tmr, wk) = (plus(1), plus(7));
    let items: Vec<Value> = app.tasks_of(id).iter().chain(app.linked(id).iter()).filter(|t| App::top(t) && (!App::is_done(t) || day10(&t["completed"]) == tdy) && board_filter_matches(app, t, u)).cloned().collect();
    let lanes = [("late", "Просрочено", "red"), ("today", "Сегодня", "accent"), ("tmr", "Завтра", "gold"), ("week", "На неделе", "blue"), ("later", "Позже", "violet"), ("none", "Без срока", "")];
    lanes.iter().map(|(k, name, c)| {
        let ts: Vec<&Value> = items.iter().filter(|t| {
            let d = day10(&t["due"]);
            let b = if d.is_empty() { "none" } else if d < tdy && !App::is_done(t) { "late" } else if d <= tdy { "today" } else if d == tmr { "tmr" } else if d <= wk { "week" } else { "later" };
            b == *k
        }).collect();
        Column { id: ss(*k), name: ss(sputnik_core::i18n::tr(name)), count: ts.len() as i32, limit: 0, over: false, done: false, hue: color(c), cards: model(ts.iter().map(|t| card(app, id, t, sel)).collect()) }
    }).filter(|c| c.count > 0 || c.id.as_str() == "today").collect()
}

/// Архив: выполненные больше N дней назад по всем спискам, группы «Вчера / На этой неделе / месяц».
fn archive(app: &App, u: &Ui, g: &S) {
    let tdy = today_s();
    let d0 = sputnik_core::dates::parse_ymd(&tdy).unwrap();
    let ymd = |k| sputnik_core::dates::ymd(sputnik_core::dates::add_days(d0, k));
    let (yday, week) = (ymd(-1), ymd(-(chrono::Datelike::weekday(&d0).num_days_from_monday() as i64)));
    let q = u.arch_q.to_lowercase().replace('ё', "е");
    let mut all: Vec<(String, Value)> = vec![];
    for l in app.space_boards() {
        let lid = text(&l["id"]);
        if !u.arch_sphere.is_empty() && app.sphere_of(&lid).unwrap_or_default() != u.arch_sphere { continue }
        for t in app.archived(&lid) {
            if !q.is_empty() && !text(&t["title"]).to_lowercase().replace('ё', "е").contains(&q) { continue }
            all.push((lid.clone(), t));
        }
    }
    all.sort_by(|a0, b0| s(&b0.1["completed"]).cmp(s(&a0.1["completed"])));
    let mut rows: Vec<ArchRow> = vec![];
    for (lid, t) in &all {
        let d = day10(&t["completed"]);
        let grp = if d >= yday { t!("Вчера").to_string() } else if d >= week { t!("На этой неделе").to_string() } else {
            d.get(5..7).and_then(|m| m.parse::<usize>().ok()).map(|m| sputnik_core::i18n::month((m + 11) % 12).to_string()).unwrap_or_default()
        };
        let first = rows.last().map(|r| r.group.as_str() != grp).unwrap_or(true);
        rows.push(ArchRow { list_id: ss(lid.clone()), id: ss(text(&t["id"])), title: ss(text(&t["title"])), list: ss(app.list_name(lid)), hue: list_hue(app, lid),
            date: ss(if d.len() == 10 { format!("{}.{}", &d[8..10], &d[5..7]) } else { d.clone() }), group: ss(grp), first });
    }
    let (asp, alst) = (sputnik_core::spheres::archived_spheres(&app.layer).len(), app.lists.iter().filter(|l| sputnik_core::spheres::is_archived(app.ll(s(&l["id"])))).count());
    g.set_arch_info(ss(format!("{}{}{}", super::spheres::plural(rows.len(), "ЗАДАЧА", "ЗАДАЧИ", "ЗАДАЧ"),
        if asp > 0 { format!(" · {}", super::spheres::plural(asp, "СФЕРА", "СФЕРЫ", "СФЕР")) } else { String::new() },
        if alst > 0 { format!(" · {}", super::spheres::plural(alst, "СПИСОК", "СПИСКА", "СПИСКОВ")) } else { String::new() })));
    g.set_arch_tn(rows.len() as i32);
    let mut sp = vec![Opt { id: ss(""), label: ss(t!("Все списки")), hint: ss(""), hue: color(""), on: u.arch_sphere.is_empty() }];
    sp.extend(app.space_spheres().iter().map(|x| Opt { id: ss(text(&x["id"])), label: ss(text(&x["name"])), hint: ss(""), hue: color(&sputnik_core::spheres::sphere_color(x)), on: u.arch_sphere == s(&x["id"]) }));
    g.set_arch_spheres(model(if u.arch_tab == 0 { sp } else { vec![] }));
    g.set_arch_rows(model(rows));
}

/// Раскрытая строка конвейера: подзадачи по этапам (п.32) и время по этапам (п.33).
fn pipe_detail(app: &App, list: &str, t: &Value, cols: &[(Value, Vec<Value>)], ci: usize, g: &S, track:&str) {
    use sputnik_core::stagelog as sl;
    let tid = s(&t["id"]);
    let now = crate::state::now_ms();
    let log = if list==track {&app.lt(tid)["stageLog"]}else{&app.lt(tid)["placements"][track]["stageLog"]};
    let spans = sl::spans(log, now);
    let ids: Vec<String> = cols.iter().map(|c| text(&c.0["id"])).collect();
    let name_of = |id: &str| cols.iter().find(|c| s(&c.0["id"]) == id).map(|c| text(&c.0["name"])).unwrap_or_else(|| id.to_string());
    g.set_pipe_history(model(a(log).iter().rev().map(|event| {
        let stamp = n(&event["at"]).and_then(|ms| chrono::DateTime::from_timestamp_millis(ms as i64))
            .map(|dt| dt.with_timezone(&chrono::Local).format("%d.%m %H:%M").to_string())
            .unwrap_or_default();
        Opt { label: ss(name_of(s(&event["stage"]))), hint: ss(stamp), ..Default::default() }
    }).collect()));
    let dm = |d: &str| if d.len() >= 10 { format!("{}.{}", &d[8..10], &d[5..7]) } else { String::new() };
    let mut blocks = vec![];
    for (i, sid) in ids.iter().enumerate() {
        // Критерии проверки прошлого, текущего и следующего этапов.
        if i + 1 == ids.len() || (i + 1 < ci) || i > ci + 1 { continue; }
        let state = if i < ci { 0 } else if i == ci { 1 } else { 2 };
        let mine: Vec<Sub> = a(&app.lt(tid)["quality"][sid.as_str()]).iter().map(|x| Sub {id:ss(""),title:ss(text(&x["title"])),done:x["done"]==true}).collect();
        let done_n = mine.iter().filter(|x| x.done).count() as i32;
        let total = mine.len() as i32;
        let sp: Vec<&Value> = spans.iter().filter(|x| s(&x["stage"]) == sid.as_str()).collect();
        let days: i64 = sp.iter().map(|x| x["days"].as_i64().unwrap_or(0)).sum();
        let info = match state {
            0 if total == 0 => t!("{} дн", days),
            1 if total == 0 => t!("Сейчас").to_string(),
            2 if total == 0 => String::new(),
            0 => {
                let mut v = vec![t!("{} из {}", done_n, total)];
                if days > 0 { v.push(t!("{} дн", days)); }
                if let (Some(a0), Some(b0)) = (sp.first(), sp.last()) { v.push(format!("{}–{}", dm(s(&a0["from"])), dm(s(&b0["to"])))); }
                v.join(" · ")
            }
            1 => t!("СЕЙЧАС · {} ИЗ {}", done_n, total),
            _ => if total > 0 { t!("заготовлено {}", total) } else { t!("можно накидать заранее").into() },
        };
        blocks.push(PipeBlock { stage_id: ss(sid.clone()), name: ss(name_of(sid)), state, info: ss(info), done_n, total, subs: model(mine) });
    }
    blocks.sort_by_key(|b| b.state != 1);
    g.set_pipe_blocks(model(blocks));
    // полоска времени
    let total = sl::total_days(log, now);
    let left = sputnik_core::dates::parse_ymd(&day10(&t["due"])).zip(sputnik_core::dates::parse_ymd(&today_s())).map(|(d, n0)| (d - n0).num_days()).filter(|x| *x > 0).unwrap_or(0);
    let full = (total + left).max(1) as f32;
    let mut segs = vec![];
    let mut cap = vec![];
    for x in &spans {
        let cur = x["cur"] == true;
        let d = x["days"].as_i64().unwrap_or(0);
        let nm = name_of(s(&x["stage"]));
        segs.push(PipeSeg { w: d as f32 / full, kind: if cur { 1 } else { 0 }, tip: ss(t!("{} · {} ДН · {} → {}", nm.to_uppercase(), d, dm(s(&x["from"])), dm(s(&x["to"])))) });
        cap.push(format!("{} {}{}", nm.to_uppercase(), d, if cur { t!(" ИДЁТ") } else { "" }));
    }
    if left > 0 {
        segs.push(PipeSeg { w: left as f32 / full, kind: 2, tip: ss(t!("ДО СРОКА {} ДН", left)) });
        cap.push(t!("ДО СРОКА {}", left));
    }
    g.set_pipe_segs(model(segs));
    g.set_pipe_total(ss(if total > 0 { t!("{} дн всего", total) } else { String::new() }));
    g.set_pipe_caption(ss(cap.join(" · ")));
    // подсказки на чипах этапов: пройденный — «СКЕТЧ · 2 ДН · 10.11 → 12.11»
    g.set_pipe_tips(strings(ids.iter().map(|sid| {
        let sp: Vec<&Value> = spans.iter().filter(|x| s(&x["stage"]) == sid.as_str()).collect();
        let days: i64 = sp.iter().map(|x| x["days"].as_i64().unwrap_or(0)).sum();
        match (sp.first(), sp.last()) {
            (Some(a0), Some(b0)) => t!("{} · {} ДН · {} → {}", name_of(sid).to_uppercase(), days, dm(s(&a0["from"])), dm(s(&b0["to"]))),
            _ => String::new(),
        }
    }).collect()));
}

// Раскладка стикеров одним списком (по id): при смене «по темам / по срокам» или переносе строки
// модели не пересоздаются, а меняют x/y — Slint плавно ведёт стикер на новое место.
thread_local! {
    static STK: std::rc::Rc<slint::VecModel<StkItem>> = std::rc::Rc::new(slint::VecModel::default());
}

/// Ширина колонки стикеров и зазор (как в board.slint).
const STK_W: f32 = 236.0;
const STK_GAP: f32 = 22.0;
/// Верх первого стикера: шапка метки 22 + 12, поле «+ Стикер» 46 + 12.
const STK_TOP: f32 = 92.0;

/// Высота стикера по длине названия (строки ~22 знака при 14.5 px).
pub fn stk_height(title: &str) -> f32 {
    let lines = (title.chars().count() as f32 / 22.0).ceil().max(1.0);
    (lines * 20.0 + 104.0).max(142.0)
}

fn sticker_slots(counts: &[usize], width: f32) -> Vec<usize> {
    let mut slots = vec![1; counts.len()];
    let capacity = ((width.max(0.0) + STK_GAP) / (STK_W + STK_GAP)).floor() as usize;
    for _ in counts.len()..capacity {
        let Some(i) = (0..counts.len()).filter(|&i| counts[i] > slots[i])
            .max_by(|&a, &b| (counts[a] as f32 / slots[a] as f32).total_cmp(&(counts[b] as f32 / slots[b] as f32))) else { break };
        slots[i] += 1;
    }
    slots
}

fn stk_place(g: &S, cols: &[Column], u: &mut Ui) {
    use slint::Model;
    let mut items: Vec<StkItem> = vec![];
    let mut bottom: f32 = STK_TOP;
    let slots = sticker_slots(&cols.iter().map(|c| c.cards.row_count()).collect::<Vec<_>>(), u.stk_width);
    let mut lane_x = Vec::new();
    let mut lane_w = Vec::new();
    let mut x = 0.0;
    u.stk_lane_rights.clear();
    for (li, c) in cols.iter().enumerate() {
        let columns = slots[li];
        let width = columns as f32 * STK_W + (columns - 1) as f32 * STK_GAP;
        lane_x.push(x);
        lane_w.push(width);
        u.stk_lane_rights.push(x + width);
        let mut y = STK_TOP;
        for first in (0..c.cards.row_count()).step_by(columns) {
            let mut row_h = 0.0_f32;
            for col in 0..columns {
                let Some(card) = c.cards.row_data(first + col) else { break };
                let h = stk_height(card.title.as_str());
                row_h = row_h.max(h);
                items.push(StkItem { card, lane: c.id.clone(), hue: c.hue, x: x + col as f32 * (STK_W + STK_GAP), y, h });
            }
            y += row_h + 12.0;
        }
        bottom = bottom.max(y);
        x += width + STK_GAP;
    }
    g.set_stk_lane_x(model(lane_x));
    g.set_stk_lane_w(model(lane_w));
    g.set_stk_content_w(if cols.is_empty() { 0.0 } else { x - STK_GAP });
    items.sort_by(|a, b| a.card.id.cmp(&b.card.id));
    STK.with(|m| {
        let same = m.row_count() == items.len() && (0..items.len()).all(|i| m.row_data(i).map(|r| r.card.id == items[i].card.id).unwrap_or(false));
        if same {
            for (i, it) in items.into_iter().enumerate() { m.set_row_data(i, it); }
        } else {
            m.set_vec(items);
        }
        g.set_stk_items(slint::ModelRc::from(m.clone()));
    });
    g.set_stk_h(bottom + 8.0);
}

#[cfg(test)]
mod sticker_layout_tests {
    use super::{sticker_slots, STK_GAP, STK_W};

    #[test]
    fn spare_width_goes_to_populated_lane() {
        let width = 4.0 * STK_W + 3.0 * STK_GAP;
        assert_eq!(sticker_slots(&[1, 11, 0], width), vec![1, 2, 1]);
        assert_eq!(sticker_slots(&[1, 11, 0], 3.0 * STK_W + 2.0 * STK_GAP), vec![1, 1, 1]);
    }
}
