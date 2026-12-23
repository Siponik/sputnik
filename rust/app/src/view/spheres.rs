//! Сферы (G_Spheres, п.40): обзор сфер, правка выбранной, меню сферы; архив сфер и списков (G_Archive, п.41).
use super::*;
use crate::{ArchSph, MItem, SphCard, SphList, SphMember};
use sputnik_core::{spheres as sph, t};

/// Тёмная шапка ноды по цвету сферы (FILL макетов).
pub fn head(v: &str) -> Color {
    hex(match v.trim() {
        "var(--clay)" | "clay" | "accent" | "var(--type-creative)" => 0x8A5320,
        "var(--gold)" | "gold" => 0x7A6620,
        "var(--type-work)" | "work" | "blue" => 0x2F4F86,
        "var(--type-study)" | "study" | "violet" => 0x5E3F92,
        "var(--type-personal)" | "personal" | "green" => 0x2E6B3E,
        "var(--signal-done)" | "done" | "teal" => 0x2D5F6E,
        "red" => 0x8A3A2E,
        _ => 0x3D3E45,
    })
}

/// 1 сфера, 2 сферы, 5 сфер.
pub fn plural(k: usize, one: &str, few: &str, many: &str) -> String {
    format!("{k} {}", sputnik_core::habits::plural(k as i64, [one, few, many]))
}

fn since(rec: &Value) -> String {
    use chrono::TimeZone;
    n(&rec["archivedAt"]).and_then(|ms| chrono::Local.timestamp_millis_opt(ms as i64).single()).map(|d| d.format("%d.%m").to_string()).map(|d| t!("С {}", d)).unwrap_or_default()
}

fn letter(view: &str) -> &'static str {
    match view { "pipe" => t!("К"), "stickers" => t!("С"), "list" => t!("Л"), _ => t!("К") }
}

/// Списки сферы (без архивных), что видны на доске.
fn lists_of<'a>(app: &'a App, id: &str) -> Vec<&'a Value> {
    app.space_lists().filter(|list| app.list_sphere(list).as_deref() == Some(id)).collect()
}

fn list_row(app: &App, list: &Value) -> SphList {
    let id = s(&list["id"]);
    let board = app.board(id);
    let view = s(&board["view"]);
    let kind = match view {
        "pipe" => t!("Конвейер"), "stickers" => t!("Стикеры"), "list" => t!("Список"), _ => t!("Канбан"),
    };
    let today = crate::state::today_ymd();
    let mut row = SphList { id: ss(id), name: ss(s(&list["title"])), letter: ss(letter(view)),
        info: ss(if s(&board["name"]).is_empty() { kind.to_string() } else { format!("{kind} · {}", s(&board["name"])) }), ..Default::default() };
    for task in app.tasks_of(id).iter().filter(|task| App::top(task) && !App::is_done(task)) {
        row.count += 1;
        let due = day10(&task["due"]);
        if due == today { row.today += 1; }
        else if !due.is_empty() && due < today { row.overdue += 1; }
    }
    row
}

/// Все списки сферы, включая скрытые архивом, — для подписи «2 списка · 31 задач».
fn all_lists_of(app: &App, id: &str) -> Vec<String> {
    app.lists.iter().map(|l| text(&l["id"])).filter(|l| s(&app.ll(l)["sphere"]) == id).collect()
}

fn arch_rows(app: &App, q: &str) -> Vec<ArchSph> {
    let q = q.to_lowercase().replace('ё', "е");
    let hit = |t: &str| q.is_empty() || t.to_lowercase().replace('ё', "е").contains(&q);
    let mut out = vec![];
    for x in sph::archived_spheres(&app.layer) {
        let id = text(&x["id"]);
        let name = text(&x["name"]);
        if !hit(&name) { continue }
        let ls = all_lists_of(app, &id);
        let tn: usize = ls.iter().map(|l| app.tasks_of(l).iter().filter(|t| App::top(t)).count()).sum();
        let first = out.is_empty();
        out.push(ArchSph { kind: ss("sphere"), id: ss(id), name: ss(name), group: ss(t!("Сферы")), first,
            meta: ss(format!("{} · {}{}", plural(ls.len(), "список", "списка", "списков"), plural(tn, "задача", "задачи", "задач"), if first { t!(" · все внутри вернутся вместе со сферой") } else { "" })),
            date: ss(since(&x)), head: head(&sph::sphere_color(&x)), letter: ss(t!("СФ")) });
    }
    let mut lf = true;
    for l in &app.lists {
        let id = text(&l["id"]);
        let ll = app.ll(&id);
        if !sph::is_archived(ll) || ll["gone"] == true { continue }
        let name = text(&l["title"]);
        if !hit(&name) { continue }
        let sp = s(&ll["sphere"]).to_string();
        let spr = &app.layer["spheres"][&sp];
        let tn = app.tasks_of(&id).iter().filter(|t| App::top(t)).count();
        let meta = if spr.is_object() { t!("был в сфере «{}» · {}", text(&spr["name"]), plural(tn, "задача", "задачи", "задач")) } else { plural(tn, "задача", "задачи", "задач") };
        out.push(ArchSph { kind: ss("list"), id: ss(id.clone()), name: ss(name), group: ss(t!("Списки")), first: lf, meta: ss(meta), date: ss(since(ll)),
            head: head(&if spr.is_object() { sph::sphere_color(spr) } else { String::new() }), letter: ss(letter(&super::board::view_of(app, &id))) });
        lf = false;
    }
    out
}

fn search_key(value: &str) -> String {
    value.trim().to_lowercase().replace('ё', "е")
}

fn matches_sphere(sphere: &Value, lists: &[&Value], query: &str) -> bool {
    query.is_empty()
        || search_key(s(&sphere["name"])).contains(query)
        || lists.iter().any(|list| search_key(s(&list["title"])).contains(query))
}

#[test]
fn catalog_search_matches_sphere_or_list() {
    let sphere = json!({"name": "Проект"});
    let list = json!({"title": "Съёмки летом"});
    assert!(matches_sphere(&sphere, &[], ""));
    assert!(matches_sphere(&sphere, &[], &search_key(" РОЕ ")));
    assert!(matches_sphere(&sphere, &[&list], &search_key("СЪЕМ")));
    assert!(!matches_sphere(&sphere, &[&list], "зима"));
}

fn task_counts(rows: &[SphList]) -> (i32, i32, i32) {
    rows.iter().fold((0, 0, 0), |(open, overdue, today), row| {
        (open + row.count, overdue + row.overdue, today + row.today)
    })
}

// Сфера может входить сразу в несколько фильтров, но в каждый только один раз.
fn count_focus(totals: &mut [i32; 4], focus: i32, overdue: i32, today: i32, pinned: bool) -> bool {
    let matches = [true, overdue > 0, today > 0, !pinned];
    for (count, hit) in totals.iter_mut().zip(matches) {
        if hit { *count += 1; }
    }
    matches.get(focus as usize).copied().unwrap_or(true)
}

#[test]
fn focus_counts_spheres_once_even_with_multiple_matching_lists() {
    let rows = [
        SphList { count: 6, overdue: 2, today: 1, ..Default::default() },
        SphList { count: 3, overdue: 1, today: 2, ..Default::default() },
    ];
    let (open, overdue, today) = task_counts(&rows);
    assert_eq!((open, overdue, today), (9, 3, 3));
    let mut totals = [0; 4];
    assert!(count_focus(&mut totals, 1, overdue, today, false));
    assert!(!count_focus(&mut totals, 1, 0, 4, true));
    assert!(!count_focus(&mut totals, 1, 0, 0, false));
    assert_eq!(totals, [3, 1, 2, 2]);
}

pub fn render(app: &App, u: &Ui, g: &S) {
    g.set_sph_invites(model(app.shared.invites().iter().map(|invite| Opt {
        id: ss(text(&invite["cal"])), label: ss(text(&invite["name"])),
        hint: ss(text(&invite["owner"]["name"])), hue: color(""), on: false,
    }).collect()));
    let arch = arch_rows(app, &u.arch_q);
    g.set_arch_tab(u.arch_tab);
    g.set_sph_arch3(model(arch.iter().take(3).cloned().collect()));
    g.set_arch_n(arch.len() as i32);
    g.set_sph_arch(model(arch));
    let open = u.sph.is_some();
    g.set_sph_open(open);
    if u.sphere_editor.is_none() { g.set_sph_editor(ss("")); }
    if !open && u.sphere_editor.is_none() { return }
    let sps = app.space_spheres();
    let eid = u.sph.as_deref().unwrap_or_default();
    let rec = sps.iter().find(|x| x["id"] == eid).cloned().unwrap_or(Value::Null);
    if open && rec.is_null() {
        let mut cards = vec![];
        let solar = app.setting("sphereOrbit") == true;
        g.set_solar_view(solar);
        let mut orbit_counts = [0; 3];
        let mut solar_total = 0;
        if solar {
            let name = if app.team.current.is_empty() {
                app.space_names().into_iter().find(|(id, _)| id == &app.active_space)
                    .map(|(_, name)| name).unwrap_or_default()
            } else { text(&app.current_doc()["title"]) };
            g.set_workspace_title(ss(name));
        }
        let mut nl = 0;
        g.set_sph_compact(app.setting("sphereCompact") == true);
        g.set_sph_query(ss(u.sphere_query.clone()));
        let query = search_key(&u.sphere_query);
        g.set_sph_filter_index(u.sphere_filter);
        g.set_sph_focus(u.sphere_focus);
        let mut totals = [0; 4];
        for sphere in &sps {
            let id = s(&sphere["id"]);
            let cal = sputnik_core::sharedcore::cal_of_sphere(id);
            if (u.sphere_filter == 1 && cal.is_some()) || (u.sphere_filter == 2 && cal.is_none()) { continue; }
            let lists = lists_of(app, id);
            if !matches_sphere(sphere, &lists, &query) { continue; }
            let rows: Vec<_> = lists.iter().map(|list| list_row(app, list)).collect();
            let (open_count, overdue, today) = task_counts(&rows);
            let pinned = in_sidebar(app.settings(), id);
            if !count_focus(&mut totals, u.sphere_focus, overdue, today, pinned) { continue; }
            nl += lists.len();
            let mine = cal.is_some_and(|cal| app.shared.is_owner(cal));
            let names: Vec<_> = cal.into_iter().flat_map(|cal| app.shared.people(cal))
                .filter(|person| person["joined"] == true)
                .map(|person| text(&person["name"])).filter(|name| !name.is_empty()).collect();
            let members = names.iter().take(4).filter_map(|name| name.chars().next()).map(|ch| ss(ch.to_uppercase().collect::<String>())).collect();
            let aside = if cal.is_some() { t!("{} чел.", names.len().max(1)) } else { String::new() };
            let mut card = SphCard {
                hue: color(&sph::sphere_color(sphere)),
                overview: overview_visible(app.settings(), sphere), in_sidebar: pinned,
                id: ss(id), name: ss(text(&sphere["name"])), head: head(&sph::sphere_color(sphere)), aside: ss(aside),
                shared: cal.is_some(), owner: mine, people: ss(names.join(", ")), members: model(members),
                open_count, overdue, today, lists: model(rows), ..Default::default()
            };
            if solar {
                solar_total += open_count;
                orbit_counts[if overdue > 0 { 0 } else if today > 0 { 1 } else { 2 }] += 1;
                for list in lists {
                    let lid = s(&list["id"]);
                    for task in app.tasks_of(lid).iter().filter(|task| App::top(task)) {
                        if App::is_done(task) {
                            card.finished += 1;
                            continue;
                        }
                        let due = day10(&task["due"]);
                        if card.task_id.is_empty() || (!due.is_empty() && (card.due.is_empty() || due.as_str() < card.due.as_str())) {
                            card.task_id = ss(s(&task["id"]));
                            card.task_list = ss(lid);
                            card.nearest = ss(s(&task["title"]));
                            card.due = ss(due);
                        }
                    }
                }
            }
            cards.push(card);
        }
        g.set_sph_totals(model(totals.to_vec()));
        let na = sph::archived_spheres(&app.layer).len();
        g.set_sph_info(ss(format!("{} · {}{}", plural(cards.len(), "СФЕРА", "СФЕРЫ", "СФЕР"), plural(nl, "СПИСОК", "СПИСКА", "СПИСКОВ"), if na > 0 { t!(" · {} В АРХИВЕ", na) } else { String::new() })));
        g.set_solar_total(solar_total);
        g.set_orbit_counts(model(orbit_counts.to_vec()));
        g.set_planets(if solar { model(cards.clone()) } else { Default::default() });
        let (left, right): (Vec<_>, Vec<_>) = cards.into_iter().enumerate().partition(|(index, _)| index % 2 == 0);
        g.set_sph_cards_l(model(left.into_iter().map(|(_, card)| card).collect()));
        g.set_sph_cards_r(model(right.into_iter().map(|(_, card)| card).collect()));
    } else if open {
        let rows: Vec<_> = lists_of(app, eid).iter().map(|list| list_row(app, list)).collect();
        let overview = overview_visible(app.settings(), &rec);
        g.set_sph_overview(overview);
        g.set_sph_page(if !overview && u.sphere_page == 0 { 1 } else { u.sphere_page });
        let stat = |label: &str, count: i32| Opt { label: ss(label), hint: ss(count.to_string()), ..Default::default() };
        let (open_count, overdue, today) = task_counts(&rows);
        g.set_sph_stats(model(vec![
            stat(t!("Открыто"), open_count),
            stat(t!("На сегодня"), today),
            stat(t!("Просрочено"), overdue),
        ]));
        g.set_sph_lists(model(rows));
    }
    g.set_sph_ename(ss(text(&rec["name"])));
    g.set_sph_edit(ss(if rec.is_null() { "" } else { eid }));
    let Some((eid, members)) = &u.sphere_editor else { return };
    let Some(rec) = sps.iter().find(|x| x["id"] == eid.as_str()) else {
        g.set_sph_editor(ss(""));
        return;
    };
    g.set_sph_editor_members(*members);
    g.set_sph_editor_name(ss(text(&rec["name"])));
    let c = s(&rec["color"]);
    g.set_sph_ecolor(sph::PICKER.iter().position(|x| *x == c).map(|i| i as i32).unwrap_or(if c == "done" { -1 } else { 0 }));
    g.set_sph_colors(model(sph::PICKER.iter().map(|x| color(x)).collect()));
    g.set_sph_ehead(head(&sph::sphere_color(rec)));
    let cal = sputnik_core::sharedcore::cal_of_sphere(eid).map(String::from);
    g.set_sph_shared(cal.is_some());
    g.set_sph_owner(cal.as_deref().is_some_and(|c| app.shared.is_owner(c)));
    let members: Vec<SphMember> = cal.as_deref().map(|calendar| app.shared.people(calendar).into_iter().map(|person| SphMember {
        email: ss(text(&person["email"])), name: ss(text(&person["name"])), letter: ss(text(&person["letter"])),
        hue: color(&text(&person["color"])), owner: person["owner"] == true,
    }).collect()).unwrap_or_default();
    g.set_sph_members(model(members));
    g.set_sph_editor(ss(eid));
}

pub fn open_list_create(u: &mut Ui, sphere: &str, template: &str) {
    let context = u.sph.as_deref().filter(|id| !id.is_empty()).unwrap_or(sphere);
    u.list_create_sphere = Some(context.into());
    u.list_create_template = template.into();
}

pub fn render_list_create(app: &App, u: &Ui, g: &S) {
    let Some(sphere) = &u.list_create_sphere else { g.set_list_create_visible(false); return };
    g.set_list_create_template(ss(&u.list_create_template));
    let selected=sputnik_core::templates::template_of(&json!(&u.list_create_template),&app.layer);
    let kind=s(&selected["view"]);
    g.set_create_view(ss(kind));
    let rows=|item:&Value| a(&item[if kind=="stickers" {"labels"} else {"cols"}]).to_vec();
    let labels = a(&selected["labels"]);
    g.set_create_preview(model(rows(&selected).iter().enumerate().map(|(i,c)| Opt {
        hint: ss(if kind == "kanban" { labels.get(i).map(|l| text(&l["name"])).unwrap_or_default() } else { String::new() }),
        label:ss(text(&c["name"])),hue:color(&sputnik_core::templates::col_color(c)),..Default::default()
    }).collect()));
    g.set_list_create_sphere(ss(sphere));
    let mut options = vec![Opt { label: ss(t!("Без сферы")), ..Default::default() }];
    options.extend(app.space_spheres().into_iter().filter(|item| item["lost"] != true).map(|item| Opt {
        id: ss(text(&item["id"])), label: ss(text(&item["name"])), ..Default::default()
    }));
    g.set_list_create_spheres(model(options));
    let options = sputnik_core::templates::creation_templates(&app.layer);
    g.set_list_create_templates(model(options.iter().filter(|item| item["view"]==kind).map(|item|Opt{
        id:ss(text(&item["id"])),label:ss(text(&item["name"])),
        hint:ss(rows(item).iter().map(|c|text(&c["name"])).collect::<Vec<_>>().join(" · ")),
        ..Default::default()
    }).collect()));
    g.set_list_create_visible(true);
}

// Настройка личная даже в общей сфере. У старых сфер учитываем прежнее поле.
fn overview_visible(settings: &Value, sphere: &Value) -> bool {
    let key = format!("sphereOverview:{}", s(&sphere["id"]));
    settings[&key]["v"].as_bool().unwrap_or(sphere["hideOverview"] != true)
}

pub(super) fn in_sidebar(settings: &Value, id: &str) -> bool {
    id.is_empty() || settings[&format!("sphereSidebar:{id}")]["v"] != false
}

pub(super) fn set_visibility(app: &mut App, id: &str, kind: &str, visible: bool) {
    if id.is_empty() { return; }
    let Some(sphere) = app.space_spheres().into_iter().find(|x| x["id"] == id) else { return };
    let key = match kind {
        "sidebar" if in_sidebar(app.settings(), id) != visible => format!("sphereSidebar:{id}"),
        "overview" if overview_visible(app.settings(), &sphere) != visible => format!("sphereOverview:{id}"),
        _ => return,
    };
    app.set_setting(&key, Value::Bool(visible));
}

#[test]
fn overview_visibility_is_personal_and_independent() {
    let a = json!({"id": "a"});
    let b = json!({"id": "b", "hideOverview": true});
    assert!(overview_visible(&json!({}), &a));
    assert!(!overview_visible(&json!({}), &b));
    let settings = json!({"sideAllSpheres": {"v": false}, "sphereSidebar:b": {"v": false}, "sphereOverview:a": {"v": false}, "sphereOverview:b": {"v": true}});
    assert!(in_sidebar(&settings, "a"));
    assert!(!in_sidebar(&settings, "b"));
    assert!(in_sidebar(&settings, ""));
    assert!(!overview_visible(&settings, &a));
    assert!(overview_visible(&settings, &b));
    assert!(overview_visible(&settings, &json!({"id": "c"})));
}

/// Пункты меню сферы (тот же вид, что меню списка).
pub fn menu_items(app: &App, id: &str) -> (String, Vec<MItem>) {
    let name = app.space_spheres().iter().find(|x| x["id"] == id).map(|x| text(&x["name"])).unwrap_or_default();
    let shared = sputnik_core::sharedcore::cal_of_sphere(id).is_some();
    let it = |id: &str, label: &str, icon: &str, key: &str| MItem { id: ss(id), label: ss(label), icon: ss(icon), key: ss(key), ..Default::default() };
    let mut items = vec![
        it("sph-edit", t!("Настроить сферу"), "settings", ""),
        it("sph-list", t!("Создать список"), "plus", ""),
    ];
    if shared {
        items.push(it("sph-share", t!("Участники"), "share", ""));
    } else {
        items.push(MItem { sep: true, ..it("sph-arch", t!("В архив"), "archive", "Ctrl E") });
    }
    items.push(MItem { red: true, sep: shared, ..it("sph-del", t!("Удалить сферу"), "close", "") });
    (name, items)
}

pub fn ask_delete(app: &App, u: &mut Ui, id: String) {
    let name = app.space_spheres().iter().chain(sph::archived_spheres(&app.layer).iter()).find(|x| x["id"] == id.as_str()).map(|x| text(&x["name"])).unwrap_or_default();
    let (question, action) = if let Some(cal) = sputnik_core::sharedcore::cal_of_sphere(&id) {
        if app.shared.is_owner(cal) && !app.shared.is_lost(cal) {
            (t!("Удалить общую сферу «{}» для всех участников? Общие списки и задачи будут удалены.", name), t!("Удалить"))
        } else {
            (t!("Убрать общую сферу «{}» из твоих сфер?", name), t!("Убрать"))
        }
    } else {
        (t!("Удалить сферу «{}»? Её списки и задачи останутся — просто без сферы.", name), t!("Удалить"))
    };
    super::wire::ask(u, question, action, move |app, u| {
        app.delete_sphere(&id);
        u.sphere_editor = None;
        if u.sph.as_deref() == Some(id.as_str()) { u.sph = Some(String::new()); }
    });
}

pub fn archive(app: &mut App, u: &mut Ui, kind: &str, id: &str, on: bool) {
    app.set_archived(kind, id, on);
    if on && kind == "sphere" { u.sphere_editor = None; }
    if on && u.sph.as_deref() == Some(id) { u.sph = Some(String::new()); }
    if on {
        let (kind, id) = (kind.to_owned(), id.to_owned());
        app.say_act(t!("Убрано в архив"), t!("Отменить"), Some(Box::new(move |app| {
            app.set_archived(&kind, &id, false);
            app.say(t!("Возвращено из архива"));
        })));
    } else {
        app.say(t!("Возвращено из архива"));
    }
}

#[test]
fn creation_uses_open_sphere_then_clicked_card() {
    let mut ui = Ui::default();
    ui.sph = Some("game".into());
    open_list_create(&mut ui, "other", "asset3d");
    assert_eq!(ui.list_create_sphere.as_deref(), Some("game"));
    ui.sph = Some(String::new());
    open_list_create(&mut ui, "art", "personal");
    assert_eq!(ui.list_create_sphere.as_deref(), Some("art"));
    ui.sph = None;
    open_list_create(&mut ui, "", "blank-list");
    assert_eq!(ui.list_create_sphere.as_deref(), Some(""));
}
