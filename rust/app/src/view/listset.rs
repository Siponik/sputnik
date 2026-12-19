//! Черновик настроек одного списка. Доска и слой меняются только при сохранении.
use super::*;
use crate::{ListSettingRow, Opt};
use serde_json::json;
use slint::Model;
use sputnik_core::{boardedit as be, templates as tp, t};

pub struct Draft {
    pub(super) id: String,
    pub(super) panel: super::flow::Panel,
    original: Value,
    data: Value,
}

impl Draft {
    fn new(app: &App, id: &str) -> Option<Self> {
        let list = app.list(id)?;
        let ll = app.ll(id);
        let board = app.board(id);
        let mut data = tp::own_patch(&board);
        data["template"] = board["id"].clone();
        data["name"] = list["title"].clone();
        data["sphere"] = json!(app.sphere_of(id).unwrap_or_default());
        data["colw"] = json!(n(&ll["colw"]).unwrap_or(300.0).clamp(200.0, 360.0));
        data["sort"] = json!(tp::sort_of(ll));
        data["hidden"] = json!(ll["hidden"] == true);
        data["quiet"] = json!(ll["quiet"] == true);
        data["archive"] = json!(tp::archive_days(ll));
        Some(Self { id: id.into(), panel: Default::default(), original: data.clone(), data })
    }

    fn valid(&self) -> bool {
        !s(&self.data["name"]).trim().is_empty()
            && ["cols", "labels"].iter().all(|key| row_errors(a(&self.data[*key])).iter().all(String::is_empty))
    }
}

pub fn open(app: &App, u: &mut Ui, id: &str) {
    u.ls = Draft::new(app, id);
}

fn row_errors(rows: &[Value]) -> Vec<String> {
    let names: Vec<_> = rows.iter().map(|row| s(&row["name"]).trim().to_lowercase()).collect();
    names.iter().map(|name| {
        if name.is_empty() { t!("Введи название").into() }
        else if names.iter().filter(|other| *other == name).count() > 1 { t!("Такое название уже есть").into() }
        else { String::new() }
    }).collect()
}

// Сохраняет экземпляры полей и фокус при вводе названия или обновлении счётчика.
fn update_rows(current: ModelRc<ListSettingRow>, rows: Vec<ListSettingRow>, replace: impl FnOnce(ModelRc<ListSettingRow>)) {
    if let Some(model) = current.as_any().downcast_ref::<VecModel<ListSettingRow>>() {
        if model.row_count() == rows.len() {
            for (index, row) in rows.into_iter().enumerate() {
                if model.row_data(index).as_ref() != Some(&row) {
                    model.set_row_data(index, row);
                }
            }
            return;
        }
    }
    replace(model(rows));
}

pub fn render(app: &App, u: &Ui, g: &S) {
    let Some(draft) = &u.ls else { g.set_ls_open(false); return };
    let data = &draft.data;
    let id = draft.id.as_str();
    let cur = s(&data["sphere"]);
    let fixed = !app.native && id.starts_with("sh:");
    let mut spheres = vec![Opt { label: ss(t!("Без сферы")), on: cur.is_empty(), ..Default::default() }];
    spheres.extend(app.spheres().iter().filter(|x| x["lost"] != true || x["id"] == cur).map(|x| Opt {
        id: ss(text(&x["id"])), label: ss(text(&x["name"])),
        hue: color(&sputnik_core::spheres::sphere_color(x)), on: cur == s(&x["id"]), ..Default::default()
    }));
    if fixed { spheres.retain(|option| option.on); }
    g.set_ls_spheres(model(spheres));
    g.set_ls_sphere_fixed(fixed);
    g.set_ls_name(ss(s(&data["name"])));
    g.set_ls_sort(ss(s(&data["sort"])));
    g.set_ls_view(ss(s(&data["view"])));
    g.set_ls_colw(n(&data["colw"]).unwrap_or(300.0) as f32);
    g.set_ls_archive(int(&data["archive"]).unwrap_or(3) as i32);
    g.set_ls_today(data["hidden"] != true);
    g.set_ls_quiet(data["quiet"] == true);
    g.set_ls_template_changed(data["template"] != draft.original["template"]);
    g.set_ls_can_save(draft.valid());
    let templates = tp::templates_from(&app.layer);
    let selected = tp::template_of(&data["template"], &app.layer);
    g.set_ls_tpl(ss(s(&selected["name"])));
    g.set_ls_templates(model(templates.iter().map(|template| Opt {
        id: ss(s(&template["id"])), label: ss(s(&template["name"])),
        hint: ss(s(&template["hint"])), on: template["id"] == data["template"], ..Default::default()
    }).collect()));

    let old = app.board(id);
    let old_cols = a(&old["cols"]);
    let cols = a(&data["cols"]);
    let labels = a(&data["labels"]);
    let mut counts = std::collections::HashMap::new();
    for task in app.tasks_of(id).iter().filter(|task| App::top(task)) {
        let from = app.col_of(task, old_cols);
        let to = target_column(&from, old_cols, cols);
        *counts.entry(to).or_insert(0) += 1;
    }
    update_rows(g.get_ls_cols(), cols.iter().zip(row_errors(cols)).map(|(row, error)| ListSettingRow {
        name: ss(s(&row["name"])), limit: int(&row["limit"]).unwrap_or(0) as i32,
        count: counts.get(s(&row["id"])).copied().unwrap_or(0),
        hue: color(&tp::col_color(row)), done: row["id"] == "done", error: ss(error),
    }).collect(), |rows| g.set_ls_cols(rows));
    update_rows(g.get_ls_labels(), labels.iter().zip(row_errors(labels)).map(|(row, error)| ListSettingRow {
        name: ss(s(&row["name"])), hue: color(&tp::col_color(row)), error: ss(error), ..Default::default()
    }).collect(), |rows| g.set_ls_labels(rows));
    g.set_ls_dirty(draft.data != draft.original);
    g.set_ls_pipeline(draft.original["view"] == "pipe");
    super::flow::render_settings(app, u, g, draft);
    g.set_ls_open(true);
}

pub fn set(app: &App, u: &mut Ui, key: &str, value: &str) {
    let Some(draft) = &mut u.ls else { return };
    let data = &mut draft.data;
    match key {
        "name" => data["name"] = json!(value),
        "sphere" if app.native || !draft.id.starts_with("sh:") => data["sphere"] = json!(value),
        "sort" if ["own", "due", "prio"].contains(&value) => data["sort"] = json!(value),
        "view" if ["kanban", "pipe", "stickers", "list"].contains(&value) => data["view"] = json!(value),
        "colw" => if let Ok(width) = value.parse::<f64>() { data["colw"] = json!(width.clamp(200.0, 360.0)); },
        "archive" => if let Ok(days) = value.parse::<i64>() { if [0, 3, 7].contains(&days) { data["archive"] = json!(days); } },
        "today" => data["hidden"] = json!(data["hidden"] != true),
        "quiet" => data["quiet"] = json!(data["quiet"] != true),
        "template" if data["template"] != value => {
            if let Some(template) = tp::templates_from(&app.layer).into_iter().find(|template| template["id"] == value) {
                for (field, v) in o(&tp::own_patch(&template)) {
                    data[field] = v.clone();
                }
                data["template"] = json!(value);
            }
        }
        "col-reset" | "label-reset" => {
            let field = if key == "col-reset" { "cols" } else { "labels" };
            data[field] = tp::template_of(&data["template"], &app.layer)[field].clone();
        }
        _ if key.starts_with("col-") || key.starts_with("label-") => edit_rows(data, key, value),
        _ => {}
    }
}

fn edit_rows(data: &mut Value, key: &str, value: &str) {
    let column = key.starts_with("col-");
    let field = if column { "cols" } else { "labels" };
    let Some(rows) = data[field].as_array_mut() else { return };
    if key.ends_with("-add") {
        let at = if column { rows.len().saturating_sub(1) } else { rows.len() };
        let stamp = crate::state::now_ms() as u64;
        let mut row = if column { be::new_col(stamp) }
            else { json!({"id": format!("l{stamp}"), "name": t!("Новая метка"), "color": 1}) };
        let prefix = text(&row["id"]);
        let mut suffix = 1;
        while rows.iter().any(|other| other["id"] == row["id"]) {
            row["id"] = json!(format!("{prefix}-{suffix}"));
            suffix += 1;
        }
        rows.insert(at, row);
        return;
    }
    let (index, rest) = value.split_once('|').unwrap_or((value, ""));
    let Ok(i) = index.parse::<usize>() else { return };
    if i >= rows.len() { return; }
    match key {
        "col-name" | "label-name" => rows[i]["name"] = json!(rest),
        "col-color" | "label-color" => rows[i] = be::recolor(&rows[i]),
        "col-limit" => rows[i] = be::relimit(&rows[i], rest.parse().unwrap_or(0)),
        "col-move" => *rows = be::move_col(rows, i as i64, rest.parse().unwrap_or(i as i64)),
        "label-del" => { rows.remove(i); }
        "col-del" if rows.len() > 2 && rows[i]["id"] != "done" => { rows.remove(i); }
        _ => {}
    }
}

fn target_column<'a>(from: &str, old: &[Value], new: &'a [Value]) -> &'a str {
    if from == "done" { return "done"; }
    let open = new.iter().filter(|col| col["id"] != "done");
    if let Some(same) = open.clone().find(|col| col["id"] == from) {
        return s(&same["id"]);
    }
    let title = old.iter().find(|col| col["id"] == from).map(|col| s(&col["name"]).trim().to_lowercase());
    if let Some(same) = open.clone().find(|col| title.as_deref() == Some(&s(&col["name"]).trim().to_lowercase())) {
        return s(&same["id"]);
    }
    open.clone().next().map(|col| s(&col["id"])).unwrap_or("inbox")
}

pub fn close(u: &mut Ui) {
    if u.ls.as_ref().is_some_and(|draft| draft.data != draft.original) {
        super::wire::ask(u, t!("Закрыть настройки без сохранения?"), t!("Сбросить изменения"), |_, u| u.ls = None);
    } else {
        u.ls = None;
    }
}

pub fn save(app: &mut App, u: &mut Ui) {
    if let Some(draft) = u.ls.as_ref() {
        if draft.data["view"] != draft.original["view"] {
            let count = app.tasks_of(&draft.id).len();
            super::wire::ask(u, t!("Преобразовать список? Задач — {}. Перед изменением типа сохраним копию полей. Для общих списков изменения видны всем.", count), t!("Преобразовать"), |app, u| {
                if !app.flags.demo && super::recovery::snapshot(app).is_err() {
                    app.say(t!("Не удалось сохранить данные на диске"));
                    return;
                }
                apply_draft(app,u);
            });
            return;
        }
    }
    apply_draft(app,u);
}

fn apply_draft(app: &mut App, u: &mut Ui) {
    let Some(draft) = u.ls.as_ref() else { return };
    if !draft.valid() { return; }
    if app.list(&draft.id).is_none() {
        u.ls = None;
        return;
    }
    if draft.data["sphere"] != draft.original["sphere"] && !s(&draft.data["sphere"]).is_empty()
        && !app.spheres().iter().any(|sphere| sphere["id"] == draft.data["sphere"] && sphere["lost"] != true) {
        app.say(t!("Выбранная сфера недоступна"));
        return;
    }
    let Some(draft) = u.ls.take() else { return };
    let id = &draft.id;
    let data = &draft.data;
    let old_board = app.board(id);
    let structural = data["template"] != draft.original["template"];
    let cols_changed = structural || data["cols"] != draft.original["cols"];
    let labels_changed = structural || data["labels"] != draft.original["labels"];
    let mut changes = Json::new();
    let mut shape = tp::own_patch(data);
    for row in shape["labels"].as_array_mut().into_iter().flatten() {
        row["name"] = json!(s(&row["name"]).trim());
    }
    let template_defaults = tp::own_patch(&tp::template_of(&data["template"], &app.layer));
    let use_defaults = !id.starts_with("sh:") || tp::is_builtin(&data["template"]);
    for key in ["template", "view", "cols", "fields", "labels", "sphere", "colw", "sort", "hidden", "quiet", "archive"] {
        if data[key] == draft.original[key] && !(structural && ["view", "cols", "fields", "labels"].contains(&key)) { continue; }
        let value = match key {
            "sphere" if s(&data[key]).is_empty() => Value::Null,
            "view" | "cols" | "fields" | "labels" if use_defaults && shape[key] == template_defaults[key] => Value::Null,
            "view" | "cols" | "fields" | "labels" => shape[key].clone(),
            _ => data[key].clone(),
        };
        changes.insert(key.into(), value);
    }
    let mut task_updates = Vec::new();
    if cols_changed || labels_changed {
        for task in app.tasks_of(id).iter().filter(|task| App::top(task)) {
            let key = s(&task["id"]);
            let layer = app.lt(key);
            let mut patch = Json::new();
            if cols_changed && !App::is_done(task) {
                let from = app.col_of(task, a(&old_board["cols"]));
                let to = target_column(&from, a(&old_board["cols"]), a(&shape["cols"]));
                let previous = s(&layer["status"]);
                // Сохраняем старое положение первой колонки, даже если у задачи ещё нет status.
                if (previous != to) && (from != to || (previous.is_empty() && Some(to) != a(&shape["cols"]).first().map(|col| s(&col["id"])))) {
                    patch.insert("status".into(), json!(to));
                }
            }
            if labels_changed {
                let old = a(&layer["labels"]);
                let next: Vec<_> = old.iter().filter_map(|label| {
                    let available = a(&shape["labels"]);
                    available.iter().find(|entry| entry["id"] == *label).or_else(|| {
                        let name = a(&old_board["labels"]).iter().find(|entry| entry["id"] == *label)?;
                        available.iter().find(|entry| entry["name"] == name["name"])
                    }).map(|entry| entry["id"].clone())
                }).collect();
                if next != old { patch.insert("labels".into(), json!(next)); }
            }
            if !patch.is_empty() { task_updates.push((key.to_string(), Value::Object(patch))); }
        }
    }
    if !changes.is_empty() { app.set_list_field(id, Value::Object(changes)); }
    for (task, patch) in task_updates { app.set_task(&task, patch); }
    if labels_changed && u.board == *id { u.board_label_filters.clear(); }
    let name = s(&data["name"]).trim();
    if name != s(&draft.original["name"]) { app.rename_list(id, name); }
}

#[cfg(test)]
mod tests {
    use super::{a, row_errors, target_column};
    use serde_json::json;

    #[test]
    fn template_changes_keep_done_and_only_fall_back_to_an_open_column() {
        let old = json!([
            {"id":"todo","name":"Входящие"}, {"id":"doing","name":"В работе"},
            {"id":"review","name":"Проверка"}, {"id":"done","name":"Готово"}
        ]);
        let next = json!([
            {"id":"backlog","name":"Список"}, {"id":"progress","name":"В работе"},
            {"id":"done","name":"Проверка"}
        ]);
        assert_eq!(target_column("doing", a(&old), a(&next)), "progress");
        assert_eq!(target_column("review", a(&old), a(&next)), "backlog");
        assert_eq!(target_column("done", a(&old), a(&next)), "done");
    }

    #[test]
    fn blank_and_duplicate_names_prevent_saving() {
        let rows = json!([{"name":" Art "},{"name":"art"},{"name":"Code"},{"name":" "}]);
        let valid: Vec<_> = row_errors(a(&rows)).iter().map(String::is_empty).collect();
        assert_eq!(valid, [false, false, true, false]);
    }
}
