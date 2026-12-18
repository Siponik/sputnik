//! Single-use read-only Google export. Never substitute the partial UI cache.
use super::google::{cancelled, progress};
use super::{
    api::{self, enc, R},
    google::{api as get, Fail},
    store,
};
use serde_json::{json, Value};
use sputnik_core::j::{a, s};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
thread_local! {static DEADLINE:Cell<Option<Instant>>=const{Cell::new(None)};}
pub fn checkpoint() -> R<()> {
    if cancelled() {
        return Err(error("Перенос отменён"));
    }
    if DEADLINE.get().is_some_and(|until| Instant::now() >= until) {
        return Err(error(
            "Перенос занял больше 10 минут. Запись в базу не начата",
        ));
    }
    Ok(())
}

thread_local! {static READING:Cell<bool>=const{Cell::new(false)};}
pub fn reading() -> bool {
    READING.get()
}
fn error(msg: &str) -> Fail {
    Fail::Status(400, msg.into())
}
fn pages(url: String) -> R<Vec<Value>> {
    let mut result = vec![];
    let mut page = url.clone();
    loop {
        let v = get("GET", &page, None)?;
        result.extend_from_slice(a(&v["items"]));
        if let Some(next) = v["nextPageToken"].as_str() {
            page = format!("{url}&pageToken={}", enc(next));
        } else {
            return Ok(result);
        }
    }
}
fn collect_inner(email: &str, legacy: bool) -> R<Vec<Value>> {
    progress("Вход выполнен · проверяю старый профиль…");
    let old = store::config_dir().join("rust");
    let read = |name: &str| -> R<Option<Value>> {
        if !legacy { return Ok(None); }
        let path = old.join(name);
        if !path.exists() {
            return Ok(None);
        }
        let bytes =
            std::fs::read(path).map_err(|_| error("Не удалось прочитать старый профиль"))?;
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| error("Повреждён файл старого профиля"))
    };
    if read("outbox.json")?.is_some_and(|x| !x.as_array().is_some_and(Vec::is_empty)) {
        return Err(error("Сначала отправь очередь старого профиля"));
    }
    if email.is_empty() || api::my_email()? != email {
        return Err(error("Для импорта войди в тот же аккаунт Google"));
    }
    let mut rows = vec![];
    let mut add = |kind: &str, parent: &str, body: Value| {
        rows.push(json!({"kind":kind,"parent":parent,"id":body["id"],"body":body}));
    };
    progress("Получаю списки Google Tasks…");
    let lists =
        pages("https://tasks.googleapis.com/tasks/v1/users/@me/lists?maxResults=100".into())?;
    for (i, l) in lists.iter().enumerate() {
        progress(format!(
            "Переношу задачи · список {} из {}",
            i + 1,
            lists.len()
        ));
        let id = s(&l["id"]).to_owned();
        add("list", "", l.clone());
        for task in pages(format!("https://tasks.googleapis.com/tasks/v1/lists/{}/tasks?maxResults=100&showCompleted=true&showHidden=true&showDeleted=false",enc(&id)))?{add("task",&id,task)}
    }
    progress("Получаю календари…");
    let calendars=pages("https://www.googleapis.com/calendar/v3/users/me/calendarList?maxResults=250&showHidden=true".into())?;
    for (i, c) in calendars.iter().enumerate() {
        if c["accessRole"] != "owner"
            || s(&c["description"]).contains("sputnik-sphere")
            || s(&c["summary"]).starts_with("Спутник · ")
        {
            continue;
        }
        let id = s(&c["id"]).to_owned();
        progress(format!(
            "Переношу календари · {} из {}",
            i + 1,
            calendars.len()
        ));
        add("calendar", "", c.clone());
        for e in pages(format!("https://www.googleapis.com/calendar/v3/calendars/{}/events?maxResults=2500&singleEvents=false",enc(&id)))?{add("event",&id,e)}
    }
    // Knowledge stays on Drive. Import only the local Sputnik metadata.
    progress("Проверяю локальные настройки и связи…");
    let mut layer = read("layer.json")?.unwrap_or_else(sputnik_core::layer::empty_layer);
    if let Some(settings) = layer["settings"].as_object_mut() {
        settings.remove("tgbot");
    }
    rows.push(json!({"kind":"layer","parent":"","id":"main","body":layer}));
    if rows.len() > 50000
        || serde_json::to_vec(&rows)
            .map_err(|_| error("Ошибка экспорта"))?
            .len()
            > 11999000
    {
        return Err(error(
            "Экспорт превышает размер одной транзакции. Перенос не начат",
        ));
    }
    Ok(rows)
}
pub fn collect(email: &str, legacy: bool) -> R<Vec<Value>> {
    DEADLINE.set(Some(Instant::now() + Duration::from_secs(600)));
    READING.set(true);
    let r = collect_inner(email, legacy);
    READING.set(false);
    DEADLINE.set(None);
    r
}
