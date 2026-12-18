//! Personal D1 profile. A session is pinned to one verified identity.
//! Serialize snapshots and commits so concurrent UI jobs cannot reuse a revision.
use super::{
    api::R,
    google::{self, Fail},
    session::Session::Personal,
    store,
};
use crate::{cloud::personal as remote, state::team::uid};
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
        let beta = option_env!("SPUTNIK_CHANNEL") != Some("main");
        option_env!("SPUTNIK_D1").is_some()
            || std::env::args_os().any(|a| a == "--d1")
            || (beta && !std::env::args_os().any(|a| a == "--google"))
    })
}

#[derive(Default)]
struct Db {
    token: String,
    email: String,
    rev: u64,
    rows: Vec<Value>,
}
static DB: Mutex<Option<Db>> = Mutex::new(None);
fn auth() -> Fail {
    Fail::Auth(google::APP_SIGN_IN_AGAIN.into())
}
fn fail(s: &str) -> Fail {
    Fail::Status(400, s.into())
}
fn with<T>(f: impl FnOnce(&mut Db) -> R<T>) -> R<T> {
    let mut guard = DB.lock().unwrap();
    let db = guard.as_mut().ok_or_else(auth)?;
    // Startup can flush queued changes before the first full refresh. Hydrate
    // the revision and the records before any patch, merge or deletion.
    if db.rev == 0 {
        db.pull()?;
        if db.rev == 0 {
            return Err(fail("Нет данных подтверждённого профиля D1"));
        }
    }
    f(db)
}
fn row(kind: &str, parent: &str, id: &str, body: Value) -> Value {
    json!({"kind":kind,"parent":parent,"id":id,"body":body})
}
impl Db {
    fn request(&self, data: Value) -> R<Value> {
        let reply = remote("personal", data, &self.token).map_err(Fail::Net)?;
        if reply["status"] == 401 {
            Personal.clear();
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
    let importing = IMPORT.load(std::sync::atomic::Ordering::Relaxed)
        || std::env::args_os().any(|a| a == "--import-google");
    let dir = store::config_dir();
    let legacy = dir.join("rust/token.json").exists() || dir.join("token.json").exists();
    let identity = if importing && !legacy {
        google::import_identity()?
    } else {
        google::cloud_identity()?
    };
    authenticate("login", identity, importing, legacy)
}

pub fn password(username: String, password: String, register: bool) -> Result<(), String> {
    if register && store::own("identity.json").exists() {
        return Err("На этом устройстве уже есть профиль. Войди в него.".into());
    }
    authenticate(if register { "register" } else { "password" }, json!({ "username":username, "password":password }), false, false)
}

fn authenticate(endpoint: &str, identity: Value, importing: bool, legacy: bool) -> Result<(), String> {
    if google::cancelled() {
        return Err("Вход отменён".into());
    }
    google::progress("Открываю профиль Спутника…");
    let reply = remote(endpoint, identity, "")?;
    if let Some(message) = reply["error"].as_str() {
        return Err(message.into());
    }
    let email = reply["email"].as_str().filter(|s| !s.is_empty()).ok_or("Нет имени аккаунта")?.to_owned();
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
        token, email,
        ..Default::default()
    };
    google::progress("Вход выполнен · проверяю базу D1…");
    db.pull().map_err(|e| e.to_string())?;
    if google::cancelled() {
        return Err("Вход отменён".into());
    }
    let pending = store::read("verify-pending.json");
    if pending.is_none() && store::own("verify-pending.json").exists() {
        return Err("Не удалось прочитать данные незавершённой сверки".into());
    }
    if pending.as_ref()
        .is_some_and(|p| p["account"] != key || p["import"] != importing)
    {
        return Err("Повтори тот же способ входа для завершения сверки.".into());
    }
    if importing && db.rev > 0 && pending.is_none() {
        return Err("В D1 уже есть данные. Выбери вход без переноса.".into());
    }
    if db.rev == 0 || pending.is_some() {
        // Older builds stored only the account and mode. For those retries
        // reconstruct the export read-only. Never replay a committed batch.
        let saved = pending.as_ref().and_then(|p| p.get("rows"));
        let expected = if let (1.., Some(rows)) = (db.rev, saved) {
            rows.as_array().ok_or("Повреждён снимок для сверки")?.clone()
        } else if importing {
            super::import::collect(&db.email, legacy)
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
        if db.rev == 0 {
            google::progress(format!("Сохраняю в D1 · {} записей", expected.len()));
            store::write_json(
                "verify-pending.json",
                &json!({"import":importing,"legacy":legacy,"account":key,"rows":expected}),
            )
            .map_err(|e| e.to_string())?;
            db.commit(expected.clone(), &uid()).map_err(|e| e.to_string())?;
            google::progress("Сверяю данные после переноса…");
            db.pull().map_err(|e| e.to_string())?;
        }
        google::progress("Сверяю записи D1…");
        sputnik_core::import_verify::verify(&expected, &db.rows)
            .map_err(|why| format!("Сверка D1 · {why}. Оригиналы сохранены"))?;
        store::write_json(
            "verified.json",
            &json!({"records":db.rows.len(),"rev":db.rev}),
        )
        .map_err(|e| e.to_string())?;
    }
    if !path.exists() {
        store::write_json("identity.json", &json!(key)).map_err(|e| e.to_string())?;
    }
    if importing && legacy && pending.as_ref().is_none_or(|p| p["legacy"] != false) {
        // collect() already checked that the legacy profile belongs to this user.
        store::write_json("drive-link.json", &json!(key)).map_err(|e|e.to_string())?;
    }
    if store::own("verify-pending.json").exists() {
        std::fs::remove_file(store::own("verify-pending.json")).map_err(|e| e.to_string())?;
    }
    Personal.save(&format!("{key}:{}", db.email), &db.token);
    *DB.lock().unwrap() = Some(db);
    Ok(())
}
pub fn restore() -> bool {
    if store::own("verify-pending.json").exists() {
        return false;
    }
    let Some((account, token)) = Personal.load() else { return false };
    let (key,email) = account.split_once(':').unwrap_or((&account,""));
    if store::read("identity.json") != Some(json!(key)) {
        return false;
    }
    *DB.lock().unwrap() = Some(Db { token, email:email.into(), ..Default::default() });
    true
}
pub fn session() -> Option<(String, String)> {
    let guard = DB.lock().unwrap();
    let db = guard.as_ref()?;
    Some((db.email.clone(), db.token.clone()))
}

pub fn logout() {
    Personal.clear();
    if let Some(db) = DB.lock().unwrap().take() {
        std::thread::spawn(move || {
            let _ = remote("logout", json!({}), &db.token);
        });
    }
}
pub fn refresh() -> R<()> {
    DB.lock().unwrap().as_mut().ok_or_else(auth)?.pull()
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
