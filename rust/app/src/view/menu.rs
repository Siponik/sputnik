//! Меню по правому клику (G_ListMenu): какие пункты показать и что они делают.
use super::*;
use crate::MItem;
use serde_json::json;

#[derive(Clone, Default)]
pub struct Menu {
    pub kind: String,
    pub id: String,
    pub x: f32,
    pub y: f32,
    /// Открытое подменю: "" — основное.
    pub sub: String,
}

pub(super) fn it(id: &str, label: &str, icon: &str, key: &str) -> MItem {
    MItem { id: ss(id), label: ss(label), icon: ss(icon), key: ss(key), ..Default::default() }
}

const VIEWS: [(&str, &str, &str); 4] = [("kanban", "Канбан", "board"), ("pipe", "Конвейер", "stage"), ("list", "Список", "sort"), ("stickers", "Стикеры", "pin")];

fn items(app: &App, u: &Ui, m: &Menu) -> (String, Vec<MItem>) {
    match m.kind.as_str() {
        "spaces" | "profile" => super::spaces::items(app,m),
        "cv-node" | "cv-bg" => super::cvmenu::items(u, m),
        "dir" => super::notedir::items(m),
        "ed" => super::edmenu::items(m),
        "tbl" => super::notetable::items(app, u, m),
        "list" => {
            let ll = app.ll(&m.id);
            let name = app.list_name(&m.id);
            match m.sub.as_str() {
                "view" => {
                    let cur = s(&ll["view"]);
                    (t!("{} · вид", name), VIEWS.iter().enumerate().map(|(i, (id, l, ic))| MItem {
                        on: cur == *id || (cur.is_empty() && *id == "kanban"), ..it(&format!("view:{id}"), sputnik_core::i18n::tr(l), ic, &(i + 1).to_string()) }).collect())
                }
                "sphere" => {
                    let cur = s(&ll["sphere"]);
                    let mut v = vec![MItem { on: cur.is_empty(), ..it("sphere:", t!("Без сферы"), "circle", "") }];
                    v.extend(app.spheres().iter().map(|x| MItem { on: cur == s(&x["id"]), ..it(&format!("sphere:{}", text(&x["id"])), &text(&x["name"]), "spheres", "") }));
                    (t!("{} · сфера", name), v)
                }
                _ => {
                    let main = app.lists.first().map(|l| l["id"] == m.id.as_str()).unwrap_or(false);
                    let mut del = MItem { red: !main, off: main, sep: true, ..it("delete", if main { t!("Основной список не удаляется") } else { t!("Удалить список…") }, "trash", if main { "" } else { "Del" }) };
                    del.sep = true;
                    (name, vec![
                        it("open", t!("Открыть"), "open", ""),
                        it("settings", t!("Переименовать"), "edit", ""),
                        it("settings", t!("Настроить список…"), "settings", "Ctrl ."),
                        MItem { sep: true, sub: true, ..it("sub:view", t!("Вид"), "board", "") },
                        MItem { sub: true, off: m.id.starts_with("sh:"), ..it("sub:sphere", t!("Сфера"), "spheres", "") },
                        MItem { sep: true, ..it("today", if ll["hidden"] == true { t!("Показывать в «Сегодня»") } else { t!("Скрыть из «Сегодня»") }, if ll["hidden"] == true { "eye" } else { "eyeoff" }, "") },
                        it("quiet", if ll["quiet"] == true { t!("Вернуть в сводку и бота") } else { t!("Без сводки и бота") }, "bell", ""),
                        it("arch", t!("В архив"), "archive", ""),
                        del,
                    ])
                }
            }
        }
        "sphere" => super::spheres::menu_items(app, &m.id),
        "note" if m.sub == "todo" => {
            let n = todo_new(app, &m.id).len();
            (t!("{} в список", format!("{n} {}", sputnik_core::habits::plural(n as i64, ["задача", "задачи", "задач"]))), app.board_lists().iter().map(|l| it(&format!("todo:{}", text(&l["id"])), &text(&l["title"]), "board", "")).collect())
        }
        "note" => {
            let title = app.notes.notes.iter().find(|n| n.path == m.id).map(|n| n.title.clone()).unwrap_or_default();
            let todo = todo_new(app, &m.id).len();
            (t!("Заметка · {}", title), vec![
                it("note-open", t!("Открыть"), "open", ""),
                it("note-pin", if super::notes::pins().contains(&m.id) { t!("Открепить") } else { t!("Закрепить вверху папки") }, "pin", ""),
                it("note-graph", t!("Показать на графе"), "graph", ""),
                MItem { sub: true, off: todo == 0, ..it("sub:todo", &if todo == 0 { t!("Чек-лист → в задачи").to_string() } else { t!("Чек-лист → в задачи · {}", todo) }, "check", "") },
                MItem { sep: true, ..it("note-dir", t!("Показать в папке Windows"), "folder", "") },
                it("note-file", t!("Открыть в другой программе"), "share", ""),
                MItem { sep: true, ..it("note-rename", t!("Переименовать…"), "edit", "") },
                MItem { red: true, ..it("note-trash", t!("Удалить в корзину"), "trash", "") },
            ])
        }
        "newnote" => {
            let mut v = vec![
                it("new:", t!("Заметка"), "note", ""),
                it("canvas:", t!("Холст"), "canvas", ""),
                it("folder:", t!("Папка…"), "folder", ""),
            ];
            let t = super::notefile::templates(app);
            for (k, (p, title)) in t.into_iter().enumerate() {
                v.push(MItem { sep: k == 0, ..it(&format!("tpl:{p}"), &t!("Заметка по шаблону «{}»", title), "copy", "") });
            }
            (String::from(t!("Создать")), v)
        }
        "tab" => (String::from(t!("Вкладка")), vec![
            it("tab-close", t!("Закрыть"), "close", "Ctrl W"),
            it("tab-others", t!("Закрыть остальные"), "close", ""),
            MItem { sep: true, ..it("note-dir", t!("Показать в папке Windows"), "folder", "") },
        ]),
        _ => (String::new(), vec![]),
    }
}

fn note_file(app: &App, path: &str) -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from(path);
    if p.is_absolute() { Some(p) } else { app.notes.root.as_ref().map(|r| r.join(p)) }
}

fn note_pick(app: &mut App, u: &mut Ui, m: &Menu, id: &str) {
    let p = m.id.clone();
    match id {
        "note-open" => { u.note_graph = false; super::wire::open_note_tab(app, u, &p); }
        "note-pin" => super::notes::pin_toggle(&p),
        "note-graph" => { super::wire::open_note_tab(app, u, &p); u.note_graph = true; }
        x if x.starts_with("todo:") => todo_send(app, &p, &x["todo:".len()..]),
        "note-dir" => { if let Some(f) = note_file(app, &p) { let _ = open::that(f.parent().unwrap_or(&f)); } }
        "note-file" => { if let Some(f) = note_file(app, &p) { let _ = open::that(f); } }
        "note-rename" => super::notefile::ask_rename(u, p),
        "note-trash" => super::notefile::ask_trash(app, u, p),
        "tab-close" => {
            if u.note_path == p { super::wire::save_draft(app, u); }
            u.note_tabs.retain(|t| t != &p);
            if u.note_path == p { u.note_path = u.note_tabs.last().cloned().unwrap_or_default(); }
        }
        "tab-others" => {
            if u.note_path != p { super::wire::save_draft(app, u); }
            u.note_tabs.retain(|t| t == &p);
            if u.note_path != p { super::wire::open_note_tab(app, u, &p); }
        }
        _ => {}
    }
}

pub fn render(app: &App, u: &Ui, g: &S) {
    g.set_profile_name(ss(app.setting("nickname").as_str().unwrap_or(t!("Мой профиль"))));
    g.set_profile_icon(ss(text(app.setting("avatar"))));
    let key = super::spaces::current(app);
    g.set_space_tint(super::spaces::tint(app, &key));
    g.set_space_key(ss(key));
    let orbit = u.menu.as_ref().is_some_and(|m| m.kind == "spaces" && m.sub == "orbit");
    g.set_orbit_open(orbit);
    g.set_space_picker(u.menu.as_ref().is_some_and(|m| m.kind == "spaces" && m.sub.is_empty()));
    g.set_space_icon(ss(if app.team.current.is_empty() { super::spaces::icon_for(app, &app.active_space) } else { super::spaces::team_icon(app, &app.team.current, app.current_doc()) }));
    let form = match u.menu.as_ref() {
        Some(m) if m.kind == "profile" => "profile",
        Some(m) if m.kind == "spaces" && matches!(m.sub.as_str(), "new" | "new-team") => m.sub.as_str(),
        _ => "",
    };
    if form.starts_with("new") { g.set_suggested_icon(ss(super::spaces::suggested_icon(app))); }
    g.set_space_form(ss(form));
    g.set_space_naming(u.menu.as_ref().is_some_and(|m| m.kind == "spaces" && m.sub == "rename"));
    g.set_menu_open(u.menu.is_some());
    let Some(m) = &u.menu else { return };
    let (title, v) = items(app, u, m);
    g.set_menu_x(m.x);
    g.set_menu_y(m.y);
    g.set_menu_title(ss(title));
    // меню сферы — с шапкой цвета сферы (G_Spheres)
    g.set_menu_head(if m.kind == "sphere" { app.spheres().iter().find(|x| x["id"] == m.id.as_str()).map(|x| super::spheres::head(&sputnik_core::spheres::sphere_color(x))).unwrap_or_default() } else { slint::Color::default() });
    if orbit || g.get_space_picker() {
        g.set_picker_count(v.iter().take_while(|m| m.id.starts_with("switch:") || m.id.starts_with("team:")).count() as i32);
        g.set_space_active(v.iter().position(|m| m.on).unwrap_or_default() as i32);
    }
    g.set_menu_items(model(v));
}

pub fn pick(app: &mut App, u: &mut Ui, id: &str) {
    let Some(m) = u.menu.clone() else { return };
    if let Some(sub) = id.strip_prefix("sub:") {
        if let Some(mm) = u.menu.as_mut() { mm.sub = sub.into(); }
        return;
    }
    u.menu = None;
    if matches!(m.kind.as_str(),"spaces"|"profile"){super::spaces::pick(app,u,m,id);return}
    if m.kind == "note" || m.kind == "tab" { note_pick(app, u, &m, id); return; }
    if m.kind == "ed" { super::edmenu::pick(u, &m, id); return; }
    if m.kind == "tbl" { super::notetable::pick(app, u, &m, id); return; }
    if m.kind == "dir" { super::notedir::pick(app, u, m.id.clone(), id); return; }
    if m.kind.starts_with("cv-") { super::cvmenu::pick(app, u, &m, id); return; }
    if m.kind == "newnote" {
        match id {
            "canvas:" => super::canvas::new_canvas(app, u, &super::notefile::cur_dir(u)),
            "folder:" => super::notefile::ask_folder(u),
            _ => super::notefile::create(app, u, &m.id, id.strip_prefix("tpl:").unwrap_or("")),
        }
        return;
    }
    if m.kind == "sphere" {
        let sid = m.id.clone();
        match id {
            "sph-edit" | "sph-share" => { u.tab = 2; u.arch = false; u.sphere_page = if id == "sph-share" { 3 } else { 2 }; u.sph = Some(sid); }
            "sph-list" => { u.tab = 2; u.arch = false; u.sph = Some(sid.clone()); super::spheres::open_list_create(u, &sid, sputnik_core::templates::BLANK_LIST); }
            "sph-arch" => super::spheres::archive(app, u, "sphere", &sid, true),
            "sph-del" => super::spheres::ask_delete(app, u, sid),
            _ => {}
        }
        return;
    }
    if m.kind != "list" { return; }
    let l = m.id.clone();
    let (k, v) = id.split_once(':').unwrap_or((id, ""));
    match k {
        "open" => { u.board = l; u.arch = false; }
        "settings" => { super::listset::open(app, u, &l); }
        "view" => app.set_list_field(&l, json!({"view": v})),
        "sphere" if !l.starts_with("sh:") => app.set_list_field(&l, json!({"sphere": if v.is_empty() { Value::Null } else { json!(v) }})),
        "arch" => super::spheres::archive(app, u, "list", &l, true),
        "today" => { let h = app.ll(&l)["hidden"] == true; app.set_list_field(&l, json!({"hidden": !h})); }
        "quiet" => { let q = app.ll(&l)["quiet"] == true; app.set_list_field(&l, json!({"quiet": !q})); }
        "delete" => {
            let n0 = app.tasks_of(&l).len();
            super::wire::ask(u, t!("Удалить список «{}» и {} задач в нём? В Google Tasks он удалится насовсем.", app.list_name(&l), n0), t!("Удалить"), move |app, u| {
                app.delete_list(&l);
                u.board.clear();
            });
        }
        _ => {}
    }
}

/// Ключ отправленного пункта: хеш пути и текста (FNV-1a) — в слой уходит только он, не текст заметки.
fn todo_key(path: &str, item: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.bytes().chain([0u8]).chain(item.bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Пункты `- [ ]` заметки, которые ещё не уходили задачами.
fn todo_new(app: &App, path: &str) -> Vec<String> {
    let Some(n) = app.notes.notes.iter().find(|n| n.path == path) else { return vec![] };
    sputnik_core::notefile::open_todos(&n.body).into_iter().filter(|t| !app.layer["noteSent"][todo_key(path, t)].is_object()).collect()
}

/// «Чек-лист → в задачи»: пункты уходят задачами в список, в описании — откуда. Файл заметки не меняется.
fn todo_send(app: &mut App, path: &str, list: &str) {
    let items = todo_new(app, path);
    let title = app.notes.notes.iter().find(|n| n.path == path).map(|n| n.title.clone()).unwrap_or_default();
    for t in &items {
        app.add_task(list, t, None, serde_json::json!({}), None, &format!("Из заметки [[{title}]]"));
        app.touch("noteSent", &todo_key(path, t), serde_json::json!({"at": crate::state::now_ms()}));
    }
    let name = app.list_name(list);
    app.say(t!("{} в «{}»", format!("{} {}", items.len(), sputnik_core::habits::plural(items.len() as i64, ["задача создана", "задачи созданы", "задач создано"])), name));
}
