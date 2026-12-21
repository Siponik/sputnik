use super::menu::{it, Menu};
use super::*;
use crate::MItem;
use serde_json::json;

const ICONS: &[(&str, &str)] = &[
    ("folder", "Папка"),
    ("star", "Звезда"),
    ("read", "Книга"),
    ("fire", "Огонь"),
    ("focus", "Фокус"),
    ("calendar", "Календарь"),
    ("board", "Доска"),
    ("orbit", "Орбита"),
];

pub(super) fn icon_for(app: &App, id: &str) -> &'static str {
    match id {
        "" => "sputnik",
        "personal" => "client",
        "shared" => "share",
        _ => ICONS
            .iter()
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

pub fn items(app: &App, m: &Menu) -> (String, Vec<MItem>) {
    let names = app.space_names();
    let mut rows = vec![];
    if m.sub == "rename" {
        return (t!("Новое название").into(), rows);
    }
    if m.kind == "profile" {
        return (t!("Мой профиль").into(), rows);
    }
    if matches!(m.sub.as_str(), "space-icon" | "new" | "new-team") {
        for &(key, label) in ICONS {
            rows.push(MItem {
                on: key == icon_for(app, &app.active_space),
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
    for (i, (id, name)) in names.iter().enumerate() {
        rows.push(MItem {
            on: app.team.current.is_empty() && *id == app.active_space,
            sep: i == 1,
            ..it(&format!("switch:{id}"), name, icon_for(app, id), "")
        });
    }
    for (i, (id, doc)) in o(&app.team.data()["docs"]).iter().enumerate() {
        rows.push(MItem {
            on: *id == app.team.current,
            sep: i == 0,
            ..it(
                &format!("team:{id}"),
                s(&doc["title"]),
                doc["icon"].as_str().unwrap_or("share"),
                t!("Общее"),
            )
        });
    }
    if !app.team.current.is_empty() {
        rows.push(it("members", t!("Участники и приглашения"), "share", ""));
    } else if app.layer["spaces"][&app.active_space]["name"].is_string() {
        rows.push(MItem {
            sep: true,
            ..it("sub:edit", t!("Настроить состав"), "settings", "")
        });
        rows.push(it("sub:space-icon", t!("Сменить значок"), "star", ""));
        rows.push(it("sub:rename", t!("Переименовать"), "edit", ""));
    }
    rows.push(MItem {
        sep: true,
        ..it("sub:new", t!("Новое пространство"), "plus", "")
    });
    rows.push(it("cloud", t!("Войти по коду"), "share", ""));
    (t!("Пространства").into(), rows)
}

pub fn pick(app: &mut App, u: &mut Ui, m: Menu, id: &str) {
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
        if m.sub == "space-icon"
            && app.layer["spaces"][&app.active_space]["name"].is_string()
            && ICONS.iter().any(|pair| pair.0 == key)
        {
            app.touch("spaces", &app.active_space.clone(), json!({"icon":key}));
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
        if !app.team.current.is_empty() { reset_board(app,u); }
        app.team.current.clear();
        app.team.focus = None;
        app.active_space = next.into();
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
    if app.flags.need_login { return; }
    if app.team.focus.as_ref().is_some_and(|id| app.team.data()["docs"][id].is_object()) {
        let id = app.team.focus.take().unwrap();
        reset_board(app,u);
        app.team.current = id;
    } else if !app.team.current.is_empty() && !app.current_doc().is_object() {
        reset_board(app,u);
        app.team.current.clear();
        app.say(t!("Пространство больше недоступно"));
    }
}
