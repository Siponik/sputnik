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
    ("saturn", "Квазар"),
    ("nova", "Сверхновая"),
    ("luna", "Белый карлик"),
    ("comet", "Протозвезда"),
    ("binary", "Двойная звезда"),
    ("mars", "Красный гигант"),
    ("ocean", "Голубой гигант"),
    ("eclipse", "Чёрная дыра"),
    ("cluster", "Звёздное скопление"),
    ("pulse", "Пульсар"),
    ("axis", "Галактика"),
];

pub(super) fn icon_for(app: &App, id: &str) -> &'static str {
    // The aggregate view always uses the brand, even with a synced legacy override.
    if id.is_empty() { return "sputnik"; }
    if let Some(icon) = custom_icon(app, &format!("switch:{id}")) { return icon; }
    match id {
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
    automatic_rgb(key)
}

fn automatic_rgb(key: &str) -> Option<u32> {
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
    if m.kind == "profile" {
        return (t!("Мой профиль").into(), rows);
    }
    if matches!(m.sub.as_str(), "manage" | "new" | "new-team") {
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
    rows.push(MItem {
        sep: true,
        ..it("sub:new", t!("Новое пространство"), "plus", "")
    });
    rows.push(it("cloud", t!("Войти по коду"), "share", ""));
    (t!("Пространства").into(), rows)
}

pub fn pick(app: &mut App, u: &mut Ui, _m: Menu, id: &str) {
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
    super::wire::save_draft(app, u);
    if u.note_dirty {
        return;
    }
    if let Some(next) = id.strip_prefix("switch:") {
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
        if icon.chars().count() > 5 || icon.chars().any(char::is_control) {
            return t!("Введи значок до 5 символов");
        }
        if app.setting("nickname") != name {
            app.set_setting("nickname", json!(name));
        }
        if s(app.setting("avatar")) != icon {
            app.set_setting("avatar", json!(icon));
            app.team_sync();
        }
        u.menu = None;
    } else if m.kind == "spaces" && matches!(m.sub.as_str(), "new" | "new-team") {
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return t!("Введи название до 40 символов");
        }
        if m.sub == "new-team" {
            if app.team.email.is_empty() {
                if crate::data::d1::enabled() && !app.team.busy {
                    app.team.restore();
                    app.team_sync();
                }
                if app.team.email.is_empty() {
                    return t!("Проверь вход в аккаунт и подключение к сети");
                }
            }
            if app.team.conflict.is_some() {
                return t!("Открой общие пространства и разреши конфликт версий");
            }
            if !ICONS.iter().any(|pair| pair.0 == icon) {
                return t!("Выбери значок");
            }
            let id = crate::state::team::uid();
            if let Err(e) = app.queue_space(json!({"type":"create","project":id,"title":name,"inviteOnly":true,"icon":icon})) {
                app.team.status = e;
                return t!("Не удалось сохранить пространство. Проверь статус");
            }
            app.team.focus = Some(id);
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
        if app.toast.is_none() { app.say(t!("Пространство больше недоступно")); }
    }
}

// Build the draft from the personal layer, even when a team board is visible.
pub(super) fn open_editor(app: &App, u: &mut Ui, g: &S, target: &str) {
    let Some(m) = u.menu.as_mut().filter(|m| m.kind == "spaces") else {
        return;
    };
    let names = app.space_names();
    let mut rows = vec![];
    let editable;
    let (label, icon) = if let Some(id) = target.strip_prefix("team:") {
        let doc = &app.team.data()["docs"][id];
        if !doc.is_object() {
            return;
        }
        editable = doc["people"][&app.team.email] == "owner";
        g.set_edit_revision(ss(doc["rev"].to_string()));
        for (person, role) in o(&doc["people"]) {
            rows.push(it(
                person,
                super::team::display_account(person),
                "client",
                super::team::role(s(role)),
            ));
        }
        (text(&doc["title"]), team_icon(app, id, doc).to_string())
    } else if let Some(id) = target.strip_prefix("switch:") {
        let Some((_, name)) = names.iter().find(|(k, _)| k == id) else {
            return;
        };
        editable = app.layer["spaces"][id]["name"].is_string();
        if editable {
            let mut source = |key: String, title: &str, icon: &str| {
                let owner = app.space_owner(&key);
                let hint = names
                    .iter()
                    .find(|(k, _)| k == owner && owner != id)
                    .map(|(_, n)| n.as_str())
                    .unwrap_or_default();
                rows.push(MItem {
                    on: owner == id,
                    ..it(&key, title, icon, hint)
                });
            };
            for x in app.spheres() {
                source(format!("s:{}", s(&x["id"])), s(&x["name"]), "spheres");
            }
            for l in app.browsable_lists().filter(|l| app.list_sphere(l).is_none()) {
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
        }
        (name.clone(), icon_for(app, id).to_string())
    } else {
        return;
    };
    m.id = target.into();
    m.sub = "manage".into();
    g.set_edit_icon_locked(target == "switch:");
    g.set_edit_custom(editable);
    g.set_edit_team(target.starts_with("team:"));
    g.set_edit_label(ss(label));
    g.set_edit_icon(ss(icon));
    g.set_edit_rows(model(rows));
    let selected = app.setting("spaceColors")[target]
        .as_u64()
        .filter(|i| *i < PALETTE.len() as u64);
    g.set_edit_index(selected.map_or(0, |i| i as i32 + 1));
    let mut colors = vec![MItem {
        hue: hex(automatic_rgb(target).unwrap_or_else(|| super::settings::base_accent(app).1)),
        ..it("auto", t!("Автоматически"), "sputnik", "")
    }];
    for (i, &(rgb, name)) in PALETTE.iter().enumerate() {
        colors.push(MItem {
            hue: hex(rgb),
            ..it(&i.to_string(), sputnik_core::i18n::tr(name), "", "")
        });
    }
    g.set_edit_colors(model(colors));
}

pub(super) fn save_editor(
    app: &mut App,
    u: &mut Ui,
    g: &S,
    name: &str,
    icon: &str,
    color: i32,
    action: &str,
) -> &'static str {
    use slint::Model;
    let Some(m) = u
        .menu
        .as_ref()
        .filter(|m| m.kind == "spaces" && m.sub == "manage")
    else {
        return t!("Пространство больше недоступно");
    };
    let key = m.id.clone();
    let name = name.trim();
    let id = key.strip_prefix("switch:").unwrap_or_default();
    let project = key.strip_prefix("team:");
    let names = app.space_names();
    if let Some(project) = project {
        if !app.team.data()["docs"][project].is_object() {
            return t!("Пространство больше недоступно");
        }
    } else if !names.iter().any(|(k, _)| k == id) {
        return t!("Пространство больше недоступно");
    }
    let custom = project.is_none() && app.layer["spaces"][id]["name"].is_string();
    let deleting = action == "delete";
    if let Some(project) = project {
        let doc = &app.team.data()["docs"][project];
        if deleting || (g.get_edit_custom() && name != g.get_edit_label().as_str()) {
            if doc["people"][&app.team.email] != "owner" || doc["rev"].to_string() != g.get_edit_revision().as_str() {
                return t!("Открой редактор заново. Данные или права изменились");
            }
            if deleting {
                let error = app.delete_space(project);
                if error.is_empty() { u.menu = None; }
                return error;
            }
            if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
                return t!("Введи название до 40 символов");
            }
            if let Err(e) = app.queue_space(json!({"type":"renameSpace","project":project,"title":name})) {
                app.team.status = e;
                return t!("Не удалось сохранить название. Проверь статус синхронизации");
            }
        }
    }
    if deleting && !custom {
        return t!("Пространство больше недоступно");
    }
    if !deleting
        && custom
        && (name.is_empty()
            || name.chars().count() > 40
            || names
                .iter()
                .any(|(k, n)| k != id && n.to_lowercase() == name.to_lowercase()))
    {
        return t!("Выбери уникальное название до 40 символов");
    }
    let icon_changed = key != "switch:" && icon != g.get_edit_icon().as_str();
    if icon_changed && !ICONS.iter().any(|pair| pair.0 == icon)
        || !(0..=PALETTE.len() as i32).contains(&color)
    {
        return t!("Пространство больше недоступно");
    }
    // The draft uses MItem.sub as a dirty flag so unchanged memberships survive a sync.
    let changes: Vec<_> = g.get_edit_rows().iter().filter(|r| r.sub).collect();
    let active = key == current(app);
    // Moving a source into an inactive workspace can remove it from the visible board.
    let moves_visible_source = app.team.current.is_empty()
        && !app.active_space.is_empty()
        && changes.iter().any(|r| r.on && app.in_space(&r.id));
    let refresh = custom
        && (if deleting {
            active
        } else {
            (active && !changes.is_empty()) || moves_visible_source
        });
    if refresh {
        super::wire::save_draft(app, u);
        if u.note_dirty {
            return t!("Сначала сохрани заметку");
        }
    }
    if deleting {
        // space_owner automatically returns items of a removed space to their defaults.
        app.touch("spaces", id, json!({"gone":true}));
        u.space_boards.remove(&key);
        if app.active_space == id {
            app.active_space.clear();
        }
        if active {
            restore(app, u);
        }
    } else if custom {
        let mut patch = json!({});
        if name != g.get_edit_label().as_str() {
            patch["name"] = json!(name);
        }
        if icon_changed {
            patch["icon"] = json!(icon);
        }
        if !o(&patch).is_empty() {
            app.touch("spaces", id, patch);
        }
        for row in &changes {
            if row.on || app.space_owner(&row.id) == id {
                app.touch(
                    "spaceItems",
                    &row.id,
                    json!({"space":if row.on { id } else { "" }}),
                );
            }
        }
    } else if icon_changed {
        let mut icons = o(app.setting("spaceIcons")).clone();
        icons.insert(key.clone(), json!(icon));
        app.set_setting("spaceIcons", Value::Object(icons));
    }
    if deleting || color != g.get_edit_index() {
        let mut colors = o(app.setting("spaceColors")).clone();
        if deleting || color == 0 {
            colors.remove(&key);
        } else {
            colors.insert(key.clone(), json!(color - 1));
        }
        app.set_setting("spaceColors", Value::Object(colors));
    }
    if refresh {
        after_switch(app, u);
    }
    u.menu = None;
    if action == "orbit" {
        u.menu = Some(Menu {
            kind: "spaces".into(),
            sub: "orbit".into(),
            ..Default::default()
        });
    }
    if action == "members" {
        if let Some(project) = project {
            u.team = super::team::View {
                open: true,
                members: true,
                project: project.into(),
                ..Default::default()
            };
        }
    }
    ""
}
