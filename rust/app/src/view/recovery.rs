//! Recovery stays local. Never replay a create or delete from a stale archive.
use super::*;
use crate::data::store;
use crate::state::now_ms;
use serde_json::json;

pub(super) fn snapshot(app: &App) -> std::io::Result<()> {
    store::write_json(&format!("backups/snapshot-{}.json", chrono::Local::now().format("%Y-%m-%d-%H%M%S-%3f")),
        &json!({"layer":app.layer,"operations":app.outbox.ops,"created":now_ms()}))
}

pub fn summary(app: &App) -> String {
    app.outbox.ops.iter().take(6).map(|op| {
        let task = app.task(s(&op["list"]),s(&op["id"])).unwrap_or(&op["body"]);
        format!("{} · {}", s(&op["op"]), short(s(&task["title"]), 42))
    }).collect::<Vec<_>>().join("\n")
}

fn restore(app: &mut App, u: &mut Ui, mut layer: Value) {
    if !layer["tasks"].is_object() || !layer["lists"].is_object() ||
        sputnik_core::layer::SECTIONS.iter().any(|k| !layer[*k].is_null() && !layer[*k].is_object()) {
        app.say(t!("Повреждённая копия")); return;
    }
    let count = o(&layer["tasks"]).len();
    let before = app.layer.clone();
    wire::ask(u, t!("В копии {} записей задач, сейчас {}. Восстановить поля и настройки из копии? Новые записи сохранятся. Задачи Google и очередь останутся без изменений.",count,o(&before["tasks"]).len()),t!("Восстановить"),move |app,_| {
        if app.layer != before || snapshot(app).is_err() {
            app.say(t!("Восстановление отменено. Проверьте копию и повторите.")); return;
        }
        let now = now_ms();
        for section in sputnik_core::layer::SECTIONS {
            if let Some(records) = layer[section].as_object_mut() {
                for (id,rec) in records {
                    if rec.is_object() && !id.starts_with("sh:") && rec["gone"] != true {
                        rec["t"] = json!(now);
                        app.layer[section][id.as_str()] = rec.take();
                    }
                }
            }
        }
        app.save_layer();
        app.say(t!("Восстановлено из копии"));
    });
}

fn compare(app: &mut App, u: &mut Ui, op: &Value) {
    let list = text(&op["list"]);
    let id = text(&op["id"]);
    let body = op["body"].clone();
    let Some(current) = app.task(&list,&id).cloned().filter(|_| op["op"]=="patch" && body.is_object()) else {
        app.say(t!("Сверьте задачу с Google. Создание и удаление повторяются только вручную.")); return;
    };
    let diff = o(&body).iter().filter(|(k,v)| current[k.as_str()] != **v)
        .map(|(k,v)| format!("{} · {} → {}",k,short(&current[k.as_str()].to_string(),45),short(&v.to_string(),45)))
        .collect::<Vec<_>>().join("\n");
    if diff.is_empty() { app.say(t!("Изменения уже применены")); return; }
    wire::ask(u,format!("{}\n{}",short(s(&current["title"]),50),diff),t!("Отправить правку"),move |app,_| {
        if app.task(&list,&id) != Some(&current) || app.outbox.pending_for(&id) || app.flags.need_login {
            app.say(t!("Задача изменилась. Сравните ещё раз.")); return;
        }
        app.send(&list,&id,body);
    });
}

pub fn wire_controls(g: &S) {
    g.on_recovery(|action| act(|app,u| {
        if app.flags.demo { return; }
        if action == 0 {
            match snapshot(app) {
                Ok(()) => app.say(t!("Копия сохранена")),
                Err(e) => app.say(e.to_string()),
            }
            return;
        }
        let dir = store::own(if action == 1 || action == 4 { "backups" } else { "" });
        let Some(path) = rfd::FileDialog::new().set_directory(&dir).add_filter("JSON",&["json"]).pick_file() else { return };
        let Some(name) = path.file_name().and_then(|v| v.to_str()) else {return};
        if path.parent() != Some(dir.as_path()) || !(if action == 1 { name.starts_with("layer-") || name.starts_with("snapshot-") } else if action == 4 { name.starts_with("queue-") || name.starts_with("snapshot-") } else { name.starts_with("rejected-") }) {
            app.say(t!("Выберите файл восстановления Спутника")); return;
        }
        let Some(data) = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
            app.say(t!("Повреждённая копия")); return;
        };
        if action == 1 {
            restore(app,u,data.get("layer").cloned().unwrap_or(data));
        } else if let Some(op) = a(&data["operations"]).first() {
            if action == 2 { compare(app,u,op); }
            else if let Ok(mut clipboard) = arboard::Clipboard::new() {
                if clipboard.set_text(data["operations"].to_string()).is_ok() { app.say(t!("Скопировано")); }
            }
        }
    }));
}
