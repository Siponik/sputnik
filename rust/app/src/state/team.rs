//! Native client for the opt-in Worker. Only the identity login exchanges credentials.
//! Cache format is shared with the pilot, indexed by server-verified email.
use super::*;
use crate::{
    cloud::{local, remote},
    data::{google, session::Session::Team, store},
};
use rusqlite::Connection;
use sputnik_core::workspace as ws;

#[derive(Default)]
pub struct Session {
    token: String,
    generation: u64,
    pub email: String,
    pub status: String,
    pub invite: Option<(String, String, String)>,
    pub focus: Option<String>,
    pub current: String,
    pub busy: bool,
    pub saving: bool,
    pub cache: Value,
    pub conflict: Option<Value>,
    deferred: std::collections::HashMap<String, Value>,
}
impl Session {
    fn attach(&mut self, email: String, token: String) {
        match cache(&email, None) {
            Ok(saved) => {
                self.email = email;
                self.token = token;
                self.cache = saved;
            }
            Err(e) => self.status = e,
        }
    }

    pub fn restore(&mut self) {
        if crate::data::d1::enabled() {
            Team.clear();
            if let Some((email, token)) = crate::data::d1::session() {
                if email.is_empty() {
                    // Older Windows credentials stored just the subject hash.
                    self.token = format!("app:{token}");
                } else {
                    self.attach(email, format!("app:{token}"));
                }
            }
            return;
        }
        let Some((email, token)) = Team.load() else { return };
        self.attach(email, token);
    }

    pub fn disconnect(&mut self) {
        Team.clear();
        let token = std::mem::take(&mut self.token);
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
        if !token.is_empty() && !crate::data::d1::enabled() {
            std::thread::spawn(move || {
                let _ = remote("logout", json!({}), &token);
            });
        }
    }
    pub fn data(&self) -> &Value {
        &self.cache["data"]
    }
}
pub fn uid() -> String {
    let h = format!("{:032x}", rand::random::<u128>());
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}
fn cache(email: &str, next: Option<&Value>) -> Result<Value, String> {
    let path = store::own("workspaces.sqlite3");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let db = Connection::open(path).map_err(|e| e.to_string())?;
    let mut result = local(&db, email, next).map_err(|e| e.to_string())?;
    if let Some(msg) = result["error"].as_str() {
        return Err(msg.into());
    }
    if let Some(next) = next {
        result["data"] = next["data"].clone();
    } else if result["version"] == 0 {
        result["data"] = json!({"docs":{},"queue":[]});
    }
    if !result["data"]["docs"].is_object() || !result["data"]["queue"].is_array() {
        return Err(t!("Ошибка очереди").into());
    }
    Ok(result)
}
fn backup(data: &Value) -> Result<String, String> {
    let file = format!("spaces-{}.json", uid());
    store::write_json(&file, data).map_err(|e| e.to_string())?;
    Ok(file)
}
enum Sync {
    Updated(Value),
    Conflict(Value),
    Expired,
}
fn exchange(mut saved: Value, token: &str, avatar: Value) -> Result<Sync, String> {
    let data = &mut saved["data"];
    if let Some(cmd) = a(&data["queue"]).first() {
        let mut wire = cmd.clone();
        // Earlier clients queued absent event links as JSON null.
        if wire["type"] == "surface" && wire["surface"]["layer"]["eventLinks"].is_null() {
            if let Some(layer) = wire["surface"]["layer"].as_object_mut() {
                layer.remove("eventLinks");
            }
        }
        let r = remote("apply", wire, token)?;
        if r["status"] == 401 {
            return Ok(Sync::Expired);
        }
        if matches!(r["status"].as_i64(), Some(400 | 403 | 409 | 413)) {
            return Ok(Sync::Conflict(r));
        }
        if !ws::acknowledge(data, &r["doc"]) {
            return Err(text(&r["error"]));
        }
    } else {
        let versions: Json = o(&data["docs"])
            .iter()
            .map(|(k, v)| (k.clone(), v["rev"].clone()))
            .collect();
        let mut request = json!({"versions":versions, "includeAvatars":true});
        if avatar.is_string() && avatar != data["publishedAvatar"] {
            request["avatar"] = avatar.clone();
        }
        let reply = remote("sync", request, token)?;
        if reply["status"] == 401 {
            return Ok(Sync::Expired);
        }
        if !reply["allowed"].is_array() || !reply["docs"].is_array() {
            return Err(text(&reply["error"]));
        }
        let allowed = a(&reply["allowed"]);
        data["avatars"] = reply["avatars"].clone();
        if reply["avatars"].is_object() && !allowed.is_empty() && avatar.is_string() {
            data["publishedAvatar"] = avatar;
        } else {
            data["publishedAvatar"] = Value::Null;
        }
        data["docs"]
            .as_object_mut()
            .unwrap()
            .retain(|key, _| allowed.iter().any(|id| id == key.as_str()));
        for doc in a(&reply["docs"]) {
            if allowed.contains(&doc["id"]) {
                data["docs"][text(&doc["id"])] = doc.clone()
            }
        }
    }
    Ok(Sync::Updated(saved))
}
impl App {
    fn team_expired(&mut self) {
        self.team.disconnect();
        if crate::data::d1::enabled() {
            crate::data::d1::logout();
            self.flags.need_login = true;
        }
    }

    pub fn team_login(&mut self) {
        if crate::data::d1::enabled() {
            self.team_sync();
            return;
        }
        if self.flags.demo {
            self.team.status = t!("Сначала войди в аккаунт Спутника").into();
            return;
        }
        if self.team.busy {
            return;
        }
        self.team.disconnect();
        let gen = self.team.generation;
        self.team.busy = true;
        google::begin_login();
        self.team.status = t!("Вход через Google").into();
        run(
            move || -> Result<_, String> {
                let reply = remote("login", google::cloud_identity()?, "")?;
                let email = text(&reply["email"]);
                let token = text(&reply["token"]);
                if email.is_empty() || token.is_empty() {
                    return Err(t!("Вход в облако не выполнен").into());
                }
                let saved = cache(&email, None)?;
                Ok((email, token, saved))
            },
            move |app, r| {
                if gen != app.team.generation {
                    return;
                }
                app.team.busy = false;
                match r {
                    Ok((email, token, saved)) => {
                        Team.save(&email, &token);
                        app.team.email = email;
                        app.team.token = token;
                        app.team.cache = saved;
                        app.team_sync();
                    }
                    Err(e) => app.team.status = e,
                }
            },
        );
    }

    pub fn team_invitation(&mut self, project: &str, action: &str, value: &str) {
        if self.team.busy || self.team.token.is_empty() || self.team.conflict.is_some() {
            return;
        }
        if !a(&self.team.data()["queue"]).is_empty() {
            self.team.status = t!("Сначала синхронизируй изменения").into();
            return;
        }
        let token = self.team.token.clone();
        let gen = self.team.generation;
        let endpoint = match action {
            "join" => "join",
            "invite" => "invite",
            "revoke" => "revoke",
            _ => return,
        };
        let joining = endpoint == "join";
        let project = project.to_owned();
        let role = value.to_owned();
        let body = if joining {
            json!({"code":value})
        } else {
            json!({"project":project,"role":value})
        };
        self.team.busy = true;
        self.team.invite = None;
        self.team.status = t!("Подключаюсь…").into();
        run(
            move || remote(endpoint, body, &token),
            move |app, result| {
                if app.team.generation != gen {
                    return;
                }
                app.team.busy = false;
                match result {
                    Ok(r) if r["status"] == 401 => {
                        app.team_expired();
                        app.team.status = t!("Войди в облако повторно").into();
                    }
                    Ok(r) if r["revoked"] == true => {
                        app.team.status = t!("Все неиспользованные коды отозваны").into();
                    }
                    Ok(r) if joining && r["project"].is_string() => {
                        app.team.focus = Some(text(&r["project"]));
                        app.team_sync();
                    }
                    Ok(r) if !joining && r["code"].is_string() => {
                        app.team.invite = Some((project, role, text(&r["code"])));
                        app.team.status = t!("Код действует 24 часа до первого входа").into();
                    }
                    Ok(r) => {
                        app.team.status = r["error"].as_str().unwrap_or(t!("Проверь код")).into()
                    }
                    Err(_) => app.team.status = t!("Не удалось подключиться к серверу").into(),
                }
            },
        );
    }

    pub(super) fn save_surface(&mut self, project: &str, mut surface: Value) -> Result<(),String> {
        if self.team.saving || self.team.conflict.is_some() {
            return Err(t!("Сначала заверши синхронизацию пространства").into());
        }
        let name = s(&self.team.data()["docs"][project]["title"]);
        sputnik_core::taskcodes::team(&mut surface, project, name);
        self.queue_space(json!({"type":"surface","project":project,"surface":surface}))
    }

    // exchange() discards stale snapshots by cache version, so a background
    // refresh need not block edits. Never overlap a local SQLite writer.
    pub fn queue_space(&mut self, mut cmd: Value) -> Result<(), String> {
        if self.team.email.is_empty() || self.team.token.is_empty() {
            return Err(t!("Войди в аккаунт для совместной работы").into());
        }
        if self.team.saving || self.team.conflict.is_some() {
            return Err(t!("Проверь сохранение и конфликты в общих пространствах").into());
        }
        let mut next = self.team.cache.clone();
        cmd["request"] = json!(uid());
        ws::enqueue(&mut next["data"],cmd,&self.team.email,now_ms() as i64)?;
        self.team.cache = cache(&self.team.email,Some(&next))?;
        self.team_sync();
        Ok(())
    }

    pub fn delete_space(&mut self, id: &str) -> &'static str {
        let doc = &self.team.data()["docs"][id];
        if doc["people"][&self.team.email] != "owner" || self.team.token.is_empty() {
            return t!("Удалить пространство может только владелец");
        }
        if self.team.busy || self.team.conflict.is_some() || !a(&self.team.data()["queue"]).is_empty() {
            self.team_sync();
            return t!("Проверь синхронизацию перед удалением и повтори");
        }
        let body = json!({"project":id,"rev":doc["rev"],"confirm":id});
        let id = id.to_owned();
        let token = self.team.token.clone();
        let generation = self.team.generation;
        self.team.busy = true;
        self.team.saving = true;
        run(move || remote("delete-space", body, &token), move |app, result| {
            if generation != app.team.generation { return; }
            app.team.busy = false;
            app.team.saving = false;
            if result.is_ok_and(|r| r["deleted"] == id) {
                let mut next = app.team.cache.clone();
                if let Some(docs) = next["data"]["docs"].as_object_mut() { docs.remove(&id); }
                app.team.cache = cache(&app.team.email, Some(&next)).unwrap_or(next);
                app.team.invite = None;
                app.say(t!("Общее пространство удалено"));
            } else {
                app.say(t!("Удаление не подтверждено. Проверь сеть, права и версию пространства"));
            }
            app.team_sync();
        });
        ""
    }

    pub fn team_save(&mut self, mut cmd: Value) {
        if self.team.busy || self.team.email.is_empty() {
            return;
        }
        let mut next = self.team.cache.clone();
        let cmd_kind = text(&cmd["type"]);
        let created_id = text(&cmd["project"]);
        let resolve = cmd["type"] == "accept";
        let export = cmd["type"] == "export";
        if resolve {
            if self.team.conflict.is_none() {
                return;
            }
            let id = text(&next["data"]["queue"][0]["project"]);
            next["data"]["queue"]
                .as_array_mut()
                .unwrap()
                .retain(|a| a["project"] != id);
            next["data"]["docs"].as_object_mut().unwrap().remove(&id);
        } else if !export {
            if self.team.conflict.is_some() {
                return;
            }
            cmd["request"] = json!(uid());
            if let Err(e) = ws::enqueue(&mut next["data"], cmd, &self.team.email, now_ms() as i64) {
                self.team.status = e;
                return;
            }
        }
        let created = (cmd_kind == "create").then_some(created_id);
        let prior = self.team.data().clone();
        let email = self.team.email.clone();
        let gen = self.team.generation;
        self.team.busy = true;
        self.team.saving = true;
        run(
            move || -> Result<_, String> {
                let file = if resolve || export {
                    backup(&prior)?
                } else {
                    String::new()
                };
                if export {
                    return Ok((None, file));
                }
                Ok((Some(cache(&email, Some(&next))?), file))
            },
            move |app, r| {
                if gen != app.team.generation {
                    return;
                }
                app.team.busy = false;
                app.team.saving = false;
                match r {
                    Ok((saved, file)) => {
                        if !file.is_empty() {
                            app.team.status = t!("Копия сохранена: {}", file);
                            let _ = open::that(store::own(&file).parent().unwrap());
                        }
                        if let Some(saved) = saved {
                            if created.is_some() {
                                app.team.focus = created;
                            }
                            app.team.cache = saved;
                            app.team.deferred.clear();
                            app.team.conflict = None;
                            app.team_sync();
                        }
                    }
                    Err(e) => app.team.status = e,
                }
            },
        );
    }

    pub fn team_sync(&mut self) {
        if self.flags.need_login { return; }
        if self.team.busy || self.team.token.is_empty() || self.team.conflict.is_some() {
            return;
        }
        let token = self.team.token.clone();
        if self.team.email.is_empty() {
            let generation = self.team.generation;
            self.team.busy = true;
            run(move || crate::cloud::personal("me", json!({}), token.trim_start_matches("app:")), move |app, result| {
                if app.team.generation != generation { return; }
                app.team.busy = false;
                match result {
                    Ok(r) if r["status"] == 401 => app.team_expired(),
                    Ok(r) if !s(&r["email"]).is_empty() => {
                        app.team.attach(text(&r["email"]), app.team.token.clone());
                        if !app.team.email.is_empty() { app.team_sync(); }
                    }
                    _ => app.team.status = t!("Не удалось открыть профиль. Повтори попытку.").into(),
                }
            });
            return;
        }
        let mut saved = self.team.cache.clone();
        let sending = !a(&saved["data"]["queue"]).is_empty();
        if sending
            && !ws::select_pending(&mut saved["data"], |id| self.team.deferred.contains_key(id))
        {
            let first = s(&saved["data"]["queue"][0]["project"]);
            self.team.conflict = self.team.deferred.get(first).cloned();
            self.team.status = t!("Конфликт версий или отказ сервера").into();
            return;
        }
        let project = s(&saved["data"]["queue"][0]["project"]).to_owned();
        let email = self.team.email.clone();
        let gen = self.team.generation;
        self.team.busy = true;
        self.team.status = t!("Синхронизация").into();
        let version = saved["version"].clone();
        // An older, longer local badge must not prevent workspace sync.
        let avatar = self.setting("avatar").as_str()
            .filter(|s| s.chars().count() <= 5 && !s.chars().any(char::is_control))
            .map(Value::from).unwrap_or(Value::Null);
        run(
            move || exchange(saved, &token, avatar),
            move |app, r| {
                if gen != app.team.generation { return; }
                app.team.busy = false;
                // A local edit may have landed during the request. Replay with
                // the same receipt instead of replacing the newer SQLite queue.
                if app.team.cache["version"] != version {
                    app.team_sync();
                    return;
                }
                match r {
                    Ok(Sync::Expired) => {
                        app.team_expired();
                        app.team.status = t!("Войди в облако повторно").into();
                    }
                    Ok(Sync::Conflict(r)) => {
                        // Keep the original queue untouched until another project is acknowledged.
                        app.team.deferred.insert(project, r);
                        app.team_sync();
                    }
                    Ok(Sync::Updated(saved)) => {
                        let saved = if saved == app.team.cache { saved } else {
                            match cache(&email, Some(&saved)) {
                                Ok(v) => v,
                                Err(e) => { app.team.status=e; return; }
                            }
                        };
                        let me = &app.team.email;
                        let old = &app.team.data()["docs"];
                        let mut notices = vec![];
                        for (id, doc) in o(&saved["data"]["docs"]) {
                            if old[id].is_null() || old[id]["rev"] == doc["rev"] {
                                continue;
                            }
                            for task in a(&doc["tasks"]) {
                                let Some(i) = ws::active(task) else { continue };
                                let Some(event) = a(&task["history"]).last() else {
                                    continue;
                                };
                                if task["steps"][i]["assignee"] == me.as_str()
                                    && event["actor"] != me.as_str()
                                    && event["to"] == me.as_str()
                                    && !ws::selected(&old[id], s(&task["id"])).is_some_and(|x| {
                                        a(&x["history"])
                                            .iter()
                                            .any(|ev| ev["request"] == event["request"])
                                    })
                                {
                                    notices.push(format!(
                                        "{} · {}",
                                        s(&task["title"]),
                                        s(&task["steps"][i]["title"])
                                    ));
                                }
                            }
                        }
                        app.team.cache = saved;
                        app.team.status = t!("Синхронизировано").into();
                        for msg in notices {
                            if app.setting("notify") != &false {
                                crate::notify::show(t!("Новый этап"), &msg)
                            }
                            app.say(msg);
                        }
                        if sending {
                            app.team_sync()
                        }
                    }
                    Err(e) => {
                        app.team.status = if e == "offline" || e.is_empty() {
                            t!("Нет сети · правки в очереди").into()
                        } else {
                            e
                        }
                    }
                }
            },
        );
    }
}
