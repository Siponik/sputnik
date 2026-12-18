//! Personal D1 profile. A session is pinned to one verified identity.
//! Serialize snapshots and commits so concurrent UI jobs cannot reuse a revision.
use super::{
    api::R,
    google::{self, Fail},
    store,
};
use crate::{cloud::personal as remote, state::team::uid};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{Mutex, OnceLock};

static IMPORT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn request_import(on: bool) {
    IMPORT.store(on, std::sync::atomic::Ordering::Relaxed);
}
pub fn enabled() -> bool {
    static MODE: OnceLock<bool> = OnceLock::new();
    *MODE.get_or_init(|| {
        let beta = option_env!("SPUTNIK_CHANNEL") == Some("beta");
        option_env!("SPUTNIK_D1").is_some()
            || std::env::args_os().any(|a| a == "--d1")
            || (beta && !std::env::args_os().any(|a| a == "--google"))
    })
}

#[derive(Default)]
struct Db {
    token: String,
    rev: u64,
    rows: Vec<Value>,
}
static DB: Mutex<Option<Db>> = Mutex::new(None);
fn auth() -> Fail {
    Fail::Auth(google::SIGN_IN_AGAIN.into())
}
fn fail(s: &str) -> Fail {
    Fail::Status(400, s.into())
}
fn with<T>(f: impl FnOnce(&mut Db) -> R<T>) -> R<T> {
    let mut guard = DB.lock().unwrap();
    f(guard.as_mut().ok_or_else(auth)?)
}
fn row(kind: &str, parent: &str, id: &str, body: Value) -> Value {
    json!({"kind":kind,"parent":parent,"id":id,"body":body})
}
impl Db {
    fn request(&self, data: Value) -> R<Value> {
        let reply = remote("personal", data, &self.token).map_err(Fail::Net)?;
        if reply["status"] == 401 {
            return Err(auth());
        }
        if let Some(msg) = reply["error"].as_str() {
            return Err(Fail::Status(
                reply["status"].as_u64().unwrap_or(500) as u16,
                msg.into(),
            ));
        }
        Ok(reply)
    }
    fn pull(&mut self) -> R<()> {
        let mut v = self.request(json!({"op":"read"}))?;
        let rev = v["rev"].as_u64().ok_or_else(|| fail("Нет версии D1"))?;
        let rows = v["rows"]
            .as_array_mut()
            .ok_or_else(|| fail("Нет данных D1"))?;
        self.rev = rev;
        self.rows = std::mem::take(rows);
        Ok(())
    }
    fn commit(&mut self, rows: Vec<Value>, request: &str) -> R<()> {
        let v =
            self.request(json!({"op":"commit","rev":self.rev,"request":request,"rows":rows}))?;
        if v["replay"] == true {
            return self.pull();
        }
        if v["rev"] != self.rev + 1 {
            return Err(fail("Не подтверждена версия D1"));
        }
        self.rev += 1;
        if self.rev == 1 && self.rows.is_empty() {
            self.rows = rows;
            return Ok(());
        }
        for r in rows {
            let deleted = r["body"].is_null();
            let child = match r["kind"].as_str() {
                Some("list") => "task",
                Some("calendar") => "event",
                _ => "",
            };
            if deleted {
                self.rows.retain(|x| {
                    !(x["kind"] == r["kind"] && x["id"] == r["id"] && x["parent"] == r["parent"]
                        || x["kind"] == child && x["parent"] == r["id"])
                });
            } else if let Some(prev) = self.rows.iter_mut().find(|x| {
                x["kind"] == r["kind"] && x["id"] == r["id"] && x["parent"] == r["parent"]
            }) {
                *prev = r
            } else {
                self.rows.push(r)
            }
        }
        Ok(())
    }
    fn get(&self, kind: &str, parent: &str, id: &str) -> R<Value> {
        self.rows
            .iter()
            .find(|x| x["kind"] == kind && x["parent"] == parent && x["id"] == id)
            .map(|x| x["body"].clone())
            .ok_or_else(|| Fail::Status(404, "Запись не найдена".into()))
    }
}

pub fn login() -> Result<(), String> {
    let identity = google::cloud_identity()?;
    if google::cancelled() {
        return Err("Вход отменён".into());
    }
    google::progress("Открываю профиль Спутника…");
    let reply = remote("login", identity, "")?;
    let subject = reply["subject"]
        .as_str()
        .filter(|x| !x.is_empty())
        .ok_or("Сервис D1 ещё не обновлён")?;
    let token = reply["token"].as_str().ok_or("Нет сессии D1")?.to_owned();
    let key = format!("{:x}", Sha256::digest(subject));
    let path = store::own("identity.json");
    if path.exists() {
        if store::read("identity.json") != Some(json!(key)) {
            return Err("Профиль D1 принадлежит другому аккаунту".into());
        }
    }
    let mut db = Db {
        token,
        ..Default::default()
    };
    google::progress("Вход выполнен · проверяю базу D1…");
    db.pull().map_err(|e| e.to_string())?;
    if google::cancelled() {
        return Err("Вход отменён".into());
    }
    let importing = IMPORT.load(std::sync::atomic::Ordering::Relaxed)
        || std::env::args_os().any(|a| a == "--import-google");
    if store::read("verify-pending.json")
        .is_some_and(|p| p["account"] != key || p["import"] != importing)
    {
        return Err("Повтори тот же способ входа для завершения сверки.".into());
    }
    if importing && db.rev > 0 && !store::own("verify-pending.json").exists() {
        return Err("В D1 уже есть данные. Выбери вход без переноса.".into());
    }
    if db.rev == 0 || store::own("verify-pending.json").exists() {
        let rows = if importing {
            super::import::collect(reply["email"].as_str().ok_or("Нет адреса")?)
                .map_err(|e| e.to_string())?
        } else {
            vec![
                row(
                    "list",
                    "",
                    "inbox",
                    json!({"id":"inbox","title":"Входящие"}),
                ),
                row(
                    "calendar",
                    "",
                    "primary",
                    json!({"id":"primary","primary":true,"selected":true,"accessRole":"owner","summary":"Личное"}),
                ),
            ]
        };
        if google::cancelled() {
            return Err("Перенос отменён до записи".into());
        }
        let mut expected = rows.clone();
        if db.rev == 0 {
            google::progress(format!("Сохраняю в D1 · {} записей", rows.len()));
            store::write_json(
                "verify-pending.json",
                &json!({"import":importing,"account":key}),
            )
            .map_err(|e| e.to_string())?;
            db.commit(rows, &uid()).map_err(|e| e.to_string())?;
            google::progress("Сверяю данные после переноса…");
            db.pull().map_err(|e| e.to_string())?;
        }
        let sort = |rows: &mut Vec<Value>| {
            rows.sort_by_cached_key(|r| json!([r["kind"], r["parent"], r["id"]]).to_string())
        };
        sort(&mut expected);
        sort(&mut db.rows);
        if db.rows != expected {
            return Err("Сверка D1 не прошла. Исходные данные сохранены".into());
        }
        store::write_json(
            "verified.json",
            &json!({"records":db.rows.len(),"rev":db.rev}),
        )
        .map_err(|e| e.to_string())?;
    }
    if !path.exists() {
        store::write_json("identity.json", &json!(key)).map_err(|e| e.to_string())?;
    }
    if store::own("verify-pending.json").exists() {
        std::fs::remove_file(store::own("verify-pending.json")).map_err(|e| e.to_string())?;
    }
    *DB.lock().unwrap() = Some(db);
    Ok(())
}
pub fn logout() {
    if let Some(db) = DB.lock().unwrap().take() {
        std::thread::spawn(move || {
            let _ = remote("logout", json!({}), &db.token);
        });
    }
}
pub fn refresh() -> R<()> {
    with(|db| db.pull())
}
pub fn list(kind: &str, parent: &str) -> R<Vec<Value>> {
    with(|db| {
        Ok(db
            .rows
            .iter()
            .filter(|x| x["kind"] == kind && x["parent"] == parent)
            .map(|x| x["body"].clone())
            .collect())
    })
}
pub fn get(kind: &str, parent: &str, id: &str) -> R<Value> {
    with(|db| db.get(kind, parent, id))
}
pub fn save(kind: &str, parent: &str, id: &str, body: &Value, patch: bool) -> R<Value> {
    with(|db| {
        let mut value = if patch {
            db.get(kind, parent, id)?
        } else {
            json!({})
        };
        for (k, v) in body.as_object().ok_or_else(|| fail("Пустая запись"))? {
            value[k] = v.clone();
        }
        value["id"] = json!(id);
        value["updated"] = json!(chrono::Utc::now().to_rfc3339());
        if kind == "task" {
            if value["status"].is_null() {
                value["status"] = json!("needsAction")
            }
            if value["status"] == "completed" && value["completed"].is_null() {
                value["completed"] = value["updated"].clone()
            }
            if value["status"] != "completed" {
                value["completed"] = Value::Null
            }
        }
        db.commit(vec![row(kind, parent, id, value)], &uid())?;
        db.get(kind, parent, id)
    })
}
pub fn task(list: &str, body: &Value, parent: Option<&str>, tmp: &str) -> R<Value> {
    let id = format!("d1-{:x}", Sha256::digest(format!("{list}/{tmp}")));
    with(|db| {
        if let Ok(existing) = db.get("task", list, &id) {
            return Ok(existing);
        }
        let mut v = body.clone();
        v["id"] = json!(id);
        if let Some(p) = parent {
            v["parent"] = json!(p)
        }
        if v["status"].is_null() {
            v["status"] = json!("needsAction")
        }
        v["updated"] = json!(chrono::Utc::now().to_rfc3339());
        db.commit(vec![row("task", list, &id, v)], &id)?;
        db.get("task", list, &id)
    })
}
pub fn delete(kind: &str, parent: &str, id: &str) -> R<()> {
    with(|db| db.commit(vec![row(kind, parent, id, Value::Null)], &uid()))
}
pub fn layer() -> R<Value> {
    with(|db| {
        Ok(db
            .get("layer", "", "main")
            .unwrap_or_else(|_| sputnik_core::layer::empty_layer()))
    })
}
pub fn push(data: &Value) -> R<String> {
    with(|db| {
        let current = db.get("layer", "", "main").unwrap_or(Value::Null);
        let merged = sputnik_core::layer::merge(data, &current).merged;
        db.commit(vec![row("layer", "", "main", merged)], &uid())?;
        Ok("main".into())
    })
}
pub fn note(path: &str, bytes: &[u8]) -> R<(String, String)> {
    let data = note_body(path, bytes)?;
    let hash = data["hash"].as_str().unwrap().to_string();
    save("note", "", path, &data, false)?;
    Ok((path.into(), hash))
}
pub(super) fn note_body(path: &str, bytes: &[u8]) -> R<Value> {
    if path.is_empty()
        || path.contains(['\\', ':', '\0'])
        || path.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return Err(fail("Недопустимый путь заметки"));
    }
    Ok(
        json!({"id":path,"hash":format!("{:x}",Sha256::digest(bytes)),"data":STANDARD.encode(bytes),"size":bytes.len()}),
    )
}
pub fn download(path: &str) -> R<Vec<u8>> {
    let n = get("note", "", path)?;
    let b = STANDARD
        .decode(n["data"].as_str().unwrap_or(""))
        .map_err(|_| fail("Файл повреждён"))?;
    if note_body(path, &b)?["hash"] != n["hash"] {
        return Err(fail("Не совпала сумма файла"));
    }
    Ok(b)
}

/// Seed the inbox, calendar and their membership in one D1 transaction.
pub fn seed_space(id: &str, title: &str, layer: &Value) -> R<(Value, Value)> {
    with(|db| {
        let list = json!({"id":id,"title":format!("Входящие · {title}")});
        let calendar = json!({"id":id,"summary":title,"selected":true,"accessRole":"owner"});
        let current = db.get("layer", "", "main").unwrap_or(Value::Null);
        let merged = sputnik_core::layer::merge(layer, &current).merged;
        db.commit(
            vec![
                row("list", "", id, list.clone()),
                row("calendar", "", id, calendar.clone()),
                row("layer", "", "main", merged),
            ],
            &format!("seed-{id}"),
        )?;
        Ok((list, calendar))
    })
}
