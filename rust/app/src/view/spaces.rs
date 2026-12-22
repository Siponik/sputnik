use super::menu::{it, Menu};
use super::*;
use crate::MItem;
use serde_json::json;

const LEGACY_ICONS: &[(&str, &str)] = &[
    ("folder", "Папка"),
    ("star", "Звезда"),
    ("read", "Книга"),
    ("fire", "Огонь"),
    ("focus", "Фокус"),
    ("calendar", "Календарь"),
    ("board", "Доска"),
    ("orbit", "Орбита"),
];

const ICONS: &[(&str, &str)] = &[
    ("sun", "Солнце"),
    ("saturn", "Сатурн"),
    ("nova", "Сверхновая"),
    ("luna", "Луна"),
    ("comet", "Комета"),
    ("binary", "Двойная звезда"),
    ("mars", "Марс"),
    ("ocean", "Океан"),
];

pub(super) fn icon_for(app: &App, id: &str) -> &'static str {
    if let Some(icon) = custom_icon(app, &format!("switch:{id}")) { return icon; }
    match id {
        "" => "sputnik",
        "personal" => "luna",
        "shared" => "binary",
        _ => ICONS
            .iter()
            .chain(LEGACY_ICONS)
            .find(|(key, _)| app.layer["spaces"][id]["icon"] == *key)
            .map(|pair| pair.0)
            .unwrap_or_else(|| {
                // Older spaces have no stored icon. Ignore newly created spaces
                // when assigning defaults so they don't shift existing icons.
                let index = o(&app.layer["spaces"])
                    .iter()
                    .filter(|(_, row)| row["icon"].is_null())
                    .position(|(key, _)| key == id)
                    .unwrap_or_default();
                ICONS[index % ICONS.len()].0
            }),
    }
}

fn custom_icon(app: &App, key: &str) -> Option<&'static str> {
    let name = app.setting("spaceIcons")[key].as_str()?;
    ICONS.iter().chain(LEGACY_ICONS).find(|pair| pair.0 == name).map(|pair| pair.0)
}

pub(super) fn team_icon<'a>(app: &App, id: &str, doc: &'a Value) -> &'a str {
    if let Some(icon) = custom_icon(app, &format!("team:{id}")) { return icon; }
    doc["icon"].as_str().unwrap_or("binary")
}

pub(super) fn current(app: &App) -> String {
    if app.team.current.is_empty() { format!("switch:{}", app.active_space) }
    else { format!("team:{}", app.team.current) }
}

const PALETTE: &[(u32, &str)] = &[
    (0x73C8F6, "Небо"), (0xC4A0FF, "Сирень"), (0x68D8B1, "Мята"),
    (0xFFA38B, "Коралл"), (0xF5C962, "Мёд"), (0xF39AC9, "Роза"),
];

pub(super) fn space_rgb(app: &App, key: &str) -> Option<u32> {
    if let Some(i) = app.setting("spaceColors")[key].as_u64() {
        if let Some((rgb, _)) = PALETTE.get(i as usize) { return Some(*rgb); }
    }
    if key == "switch:" { return None; }
    if key == "switch:personal" { return Some(PALETTE[0].0); }
    let hash = key.bytes().fold(0usize, |n, b| n.wrapping_mul(31).wrapping_add(b as usize));
    Some(PALETTE[hash % PALETTE.len()].0)
}

pub(super) fn tint(app: &App, key: &str) -> Color {
    hex(space_rgb(app, key).unwrap_or_else(|| super::settings::base_accent(app).1))
}

fn remember(app: &App, u: &mut Ui) {
    if !u.board.is_empty() { u.space_boards.insert(current(app), u.board.clone()); }
}

fn restore(app: &App, u: &mut Ui) {
    // board::render validates the stored list against current permissions.
    u.board = u.space_boards.get(&current(app)).cloned().unwrap_or_default();
}

#[derive(Default, Copy, Clone)]
struct Totals {
    remaining: i32,
    finished: i32,
}

impl Totals {
    fn add(&mut self, task: &Value) {
        if App::top(task) {
            if App::is_done(task) { self.finished += 1; }
            else { self.remaining += 1; }
        }
    }
}

pub fn items(app: &App, m: &Menu) -> (String, Vec<MItem>) {
    let names = app.space_names();
    let mut rows = vec![];
    if m.sub == "manage" {
        rows.push(it("sub:tint", t!("Цвет пространства"), "accent", ""));
        rows.push(it("sub:space-icon", t!("Сменить значок"), "saturn", ""));
        if !app.team.current.is_empty() {
            rows.push(it("members", t!("Участники и приглашения"), "share", ""));
        } else if app.layer["spaces"][&app.active_space]["name"].is_string() {
            rows.push(it("sub:rename", t!("Переименовать"), "edit", ""));
            rows.push(it("sub:edit", t!("Настроить состав"), "settings", ""));
        }
        rows.push(MItem { sep: true, ..it("sub:orbit", t!("Орбита"), "sputnik", "Ctrl + O") });
        return (t!("Редактировать пространство").into(), rows);
    }
    if m.sub == "tint" {
        let key = current(app);
        let selected = app.setting("spaceColors")[&key].as_u64();
        for (i, &(rgb, label)) in PALETTE.iter().enumerate() {
            rows.push(MItem {
                hue: hex(rgb), on: selected == Some(i as u64),
                ..it(&format!("tint:{i}"), sputnik_core::i18n::tr(label), "", "")
            });
        }
        rows.push(MItem { sep: true, on: selected.is_none(), ..it("tint:auto", t!("Автоматически"), "sputnik", "") });
        return (t!("Цвет пространства").into(), rows);
    }
    if m.sub == "rename" {
        return (t!("Новое название").into(), rows);
    }
    if m.kind == "profile" {
        return (t!("Мой профиль").into(), rows);
    }
    if matches!(m.sub.as_str(), "space-icon" | "new" | "new-team") {
        for &(key, label) in ICONS {
            rows.push(MItem {
                on: key == if app.team.current.is_empty() { icon_for(app, &app.active_space) }
                    else { team_icon(app, &app.team.current, app.current_doc()) },
                ..it(
                    &format!("symbol:{key}"),
                    sputnik_core::i18n::tr(label),
                    key,
                    "",
                )
            });
        }
        return (t!("Значок пространства").into(), rows);
    }
    if m.sub == "edit" {
        rows.push(it("done", t!("Готово"), "check", ""));
        let mut source = |key: String, title: &str, icon: &str| {
            let owner = app.space_owner(&key);
            let hint = names
                .iter()
                .find(|(id, _)| id == owner && *id != app.active_space)
                .map(|(_, name)| name.chars().take(9).collect::<String>())
                .unwrap_or_default();
            rows.push(MItem {
                on: owner == app.active_space,
                ..it(&format!("item:{key}"), title, icon, &hint)
            });
        };
        for x in app.spheres() {
            source(format!("s:{}", s(&x["id"])), s(&x["name"]), "spheres");
        }
        for l in app
            .browsable_lists()
            .filter(|l| app.list_sphere(l).is_none())
        {
            source(format!("l:{}", s(&l["id"])), s(&l["title"]), "board");
        }
        for c in app.calendars.iter().filter(|c| app.cal_shown(c)) {
            source(format!("c:{}", s(&c["id"])), s(&c["summary"]), "calendar");
        }
        for h in app.habits() {
            source(format!("h:{}", s(&h["id"])), s(&h["name"]), "habits");
        }
        for n in &app.notes.notes {
            if s(&app.layer["noteLinks"][&n.path]["sphere"]).is_empty() {
                source(format!("n:{}", n.path), &n.title, "notes");
            }
        }
        return (t!("Состав пространства").into(), rows);
    }
    let mut counts = std::collections::HashMap::<String, Totals>::new();
    let mut total = Totals::default();
    for list in app.browsable_lists() {
        let lid = s(&list["id"]);
        let key = app.list_sphere(list).map(|id| format!("s:{id}")).unwrap_or_else(|| format!("l:{lid}"));
        let count = counts.entry(app.space_owner(&key).to_owned()).or_default();
        for task in app.tasks_of(lid) { count.add(task); }
    }
    for count in counts.values() {
        total.remaining += count.remaining;
        total.finished += count.finished;
    }
    for (i, (id, name)) in names.iter().enumerate() {
        let count = if id.is_empty() { total } else { counts.get(id).copied().unwrap_or_default() };
        let key = format!("switch:{id}");
        rows.push(MItem {
            on: app.team.current.is_empty() && *id == app.active_space,
            sep: i == 1, hue: tint(app, &key),
            remaining: count.remaining, finished: count.finished,
            ..it(&key, name, icon_for(app, id), &format!("{} · {}", t!("Открытые задачи"), count.remaining))
        });
    }
    for (i, (id, doc)) in o(&app.team.data()["docs"]).iter().enumerate() {
        let mut count = Totals::default();
        if doc["surface"].is_object() {
            for task in o(&doc["surface"]["tasks"]).values().flat_map(|v| a(v)) { count.add(task); }
        } else {
            for task in a(&doc["tasks"]) {
                if task["done"] == true { count.finished += 1; } else { count.remaining += 1; }
            }
        }
        let key = format!("team:{id}");
        rows.push(MItem {
            hue: tint(app, &key), on: *id == app.team.current, sep: i == 0,
            remaining: count.remaining, finished: count.finished,
            ..it(&key, s(&doc["title"]), team_icon(app, id, doc),
                &format!("{} · {} · {}", t!("Общее"), t!("Открытые задачи"), count.remaining))
        });
    }
    if m.sub == "orbit" { return (t!("Орбита").into(), rows); }
    rows.push(MItem { sep: true, ..it("sub:manage", t!("Редактировать пространство"), "edit", "") });
    rows.push(MItem {
        sep: true,
        ..it("sub:new", t!("Новое пространство"), "plus", "")
    });
    rows.push(it("cloud", t!("Войти по коду"), "share", ""));
    (t!("Пространства").into(), rows)
}

pub fn pick(app: &mut App, u: &mut Ui, m: Menu, id: &str) {
    if let Some(value) = id.strip_prefix("tint:") {
        let mut colors = o(app.setting("spaceColors")).clone();
        let key = current(app);
        if value == "auto" { colors.remove(&key); }
        else if let Some(i) = value.parse::<usize>().ok().filter(|i| *i < PALETTE.len()) {
            colors.insert(key, json!(i));
        } else { return; }
        app.set_setting("spaceColors", Value::Object(colors));
        return;
    }
    if id == current(app) && app.team.focus.is_none() { return; }
    if id == "settings" {
        u.set_open = true;
        return;
    }
    if let Some(project) = id.strip_prefix("team:") {
        super::wire::save_draft(app,u);
        if u.note_dirty { return; }
        app.team.focus = Some(project.into());
        app.team_sync();
        return;
    }
    if matches!(id,"cloud"|"members") {
        u.team = super::team::View { open:true, members:id=="members", project:app.team.current.clone(), ..Default::default() };
        return;
    }
    if let Some(key) = id.strip_prefix("symbol:") {
        if m.sub != "space-icon" || !ICONS.iter().any(|pair| pair.0 == key) { return; }
        if app.team.current.is_empty() && app.layer["spaces"][&app.active_space]["name"].is_string() {
            app.touch("spaces", &app.active_space.clone(), json!({"icon":key}));
        } else {
            let mut icons = o(app.setting("spaceIcons")).clone();
            icons.insert(current(app), json!(key));
            app.set_setting("spaceIcons", Value::Object(icons));
        }
        return;
    }
    super::wire::save_draft(app, u);
    if u.note_dirty {
        return;
    }
    if let Some(key) = id.strip_prefix("item:") {
        let owner = if app.in_space(key) {
            String::new()
        } else {
            app.active_space.clone()
        };
        app.touch("spaceItems", key, json!({"space":owner}));
        u.menu = Some(m);
    } else if let Some(name) = id.strip_prefix("name:") {
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 40
            || app
                .space_names()
                .iter()
                .any(|(_, n)| n.to_lowercase() == name.to_lowercase())
        {
            app.say(t!("Выбери уникальное название до 40 символов"));
            u.menu = Some(m);
            return;
        }
        app.touch("spaces", &app.active_space.clone(), json!({"name":name}));
    } else if let Some(next) = id.strip_prefix("switch:") {
        remember(app, u);
        if !app.team.current.is_empty() { reset_board(app,u); }
        app.team.current.clear();
        app.team.focus = None;
        app.active_space = next.into();
        restore(app, u);
    } else {
        return;
    }
    after_switch(app, u);
}

fn after_switch(app: &mut App, u: &mut Ui) {
    if !u.note_path.is_empty() && !app.space_note(&u.note_path) {
        super::wire::open_note_tab(app, u, "");
    }
    u.sph = None;
    u.arch = false;
    u.cal_sphere.clear();
    u.note_space.clear();
    u.board_sel.clear();
    super::wire::clear_board_filters(u);
}

pub fn suggested_icon(app: &App) -> &'static str {
    let names = app.space_names();
    ICONS
        .iter()
        .find(|pair| names.iter().all(|(id, _)| icon_for(app, id) != pair.0))
        .unwrap_or(&ICONS[names.len() % ICONS.len()])
        .0
}

pub fn submit(app: &mut App, u: &mut Ui, name: &str, icon: &str) -> &'static str {
    let Some(m) = u.menu.as_ref() else { return "" };
    let (name, icon) = (name.trim(), icon.trim());
    if m.kind == "profile" {
        if name.is_empty() || name.chars().count() > 32 || name.chars().any(char::is_control) {
            return t!("Введи ник до 32 символов");
        }
        if icon.chars().count() > 8 || icon.chars().any(char::is_control) {
            return t!("Введи значок до 8 символов");
        }
        if app.setting("nickname") != name {
            app.set_setting("nickname", json!(name));
        }
        if s(app.setting("avatar")) != icon {
            app.set_setting("avatar", json!(icon));
        }
        u.menu = None;
    } else if m.kind == "spaces" && matches!(m.sub.as_str(), "new" | "new-team") {
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return t!("Введи название до 40 символов");
        }
        if m.sub == "new-team" {
            if app.team.email.is_empty() || app.team.busy || app.team.conflict.is_some() {
                return t!("Дождись синхронизации и повтори");
            }
            if !ICONS.iter().any(|pair| pair.0 == icon) {
                return t!("Выбери значок");
            }
            app.team_save(json!({"type":"create","project":crate::state::team::uid(),"title":name,"inviteOnly":true,"icon":icon}));
            u.menu = None;
            u.team.open = false;
            return "";
        }
        if app
            .space_names()
            .iter()
            .any(|(_, n)| n.to_lowercase() == name.to_lowercase())
        {
            return t!("Пространство с таким названием уже есть");
        }
        if !ICONS.iter().any(|pair| pair.0 == icon) {
            return t!("Выбери значок");
        }
        super::wire::save_draft(app, u);
        if u.note_dirty {
            return t!("Сначала сохрани открытую заметку");
        }
        remember(app, u);
        u.board.clear();
        app.team.current.clear();
        app.active_space = crate::state::team::uid();
        app.touch(
            "spaces",
            &app.active_space.clone(),
            json!({"name":name,"icon":icon}),
        );
        app.seed_space(name.into());
        u.menu = None;
        after_switch(app, u);
    }
    ""
}

fn reset_board(app: &mut App, u: &mut Ui) {
    app.toast = None;
    u.board.clear();
    u.board_sel.clear();
    u.task = None;
    u.flow = Default::default();
    u.create = None;
    u.confirm = None;
    u.menu = None;
    u.ls = None;
    u.search = None;
    u.habit_batch.clear();
    u.dp = None;
    u.relation = None;
    u.space_dialog = None;
    u.list_create_sphere = None;
    u.cal_off.clear();
    u.cal_sphere.clear();
    u.cal_draft = None;
    u.sph = None;
    u.arch = false;
    u.sphere_filter = 0;
    u.sphere_query.clear();
    u.sphere_focus = 0;
    u.set_open = false;
    u.tab = 2;
    u.team = Default::default();
    super::wire::clear_board_filters(u);
}

// Creation and invitation acceptance finish asynchronously. Switch only when
// the authorized document is actually present in the local cache.
pub fn prepare(app: &mut App, u: &mut Ui) {
    if app.flags.need_login { u.space_boards.clear(); return; }
    if app.team.focus.as_ref().is_some_and(|id| app.team.data()["docs"][id].is_object()) {
        let id = app.team.focus.take().unwrap();
        remember(app, u);
        reset_board(app,u);
        app.team.current = id;
        restore(app, u);
    } else if !app.team.current.is_empty() && !app.current_doc().is_object() {
        reset_board(app,u);
        app.team.current.clear();
        restore(app, u);
        app.say(t!("Пространство больше недоступно"));
    }
}
