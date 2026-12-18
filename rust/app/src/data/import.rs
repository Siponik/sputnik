//! Single-use read-only Google export. Never substitute the partial UI cache.
use super::google::{cancelled, progress};
use super::{
    api::{self, enc, R},
    d1,
    google::{api as get, Fail},
    store,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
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

fn cached_note(index: &Value, path: &str, md5: &str) -> Option<Vec<u8>> {
    let saved = &index["files"][path];
    if md5.is_empty()
        || saved["m"] != md5
        || path.contains(['\\', ':'])
        || path.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return None;
    }
    let root = std::path::Path::new(index["root"].as_str()?)
        .canonicalize()
        .ok()?;
    let file = root.join(path).canonicalize().ok()?;
    if !file.starts_with(root) {
        return None;
    }
    let data = std::fs::read(file).ok()?;
    (saved["h"] == format!("{:x}", Sha256::digest(&data))).then_some(data)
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
fn folder(parent: &str, name: &str) -> R<Option<String>> {
    let q=enc(&format!("'{parent}' in parents and name='{name}' and mimeType='application/vnd.google-apps.folder' and trashed=false"));
    let v = get(
        "GET",
        &format!("https://www.googleapis.com/drive/v3/files?q={q}&fields=files(id)"),
        None,
    )?;
    if a(&v["files"]).len() > 1 {
        return Err(error("Есть несколько одноимённых папок знаний"));
    }
    Ok(v["files"][0]["id"].as_str().map(String::from))
}
fn collect_inner(email: &str) -> R<Vec<Value>> {
    progress("Вход выполнен · проверяю старый профиль…");
    let old = store::config_dir().join("rust");
    let read = |name: &str| -> R<Option<Value>> {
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
    progress("Проверяю папку знаний на Drive…");
    if let Some(top) = folder("root", "Спутник")? {
        if let Some(root) = folder(&top, "Знания")? {
            let files: Vec<_> = api::notes_tree(&root)?
                .0
                .into_iter()
                .filter(|f| sputnik_core::notesync::wanted(&f.0))
                .collect();
            let index = read("notes-sync.json").ok().flatten().unwrap_or_default();
            let mut size = 0u64;
            for (i, (path, id, md5, bytes)) in files.iter().enumerate() {
                checkpoint()?;
                progress(format!(
                    "Переношу знания · файл {} из {}",
                    i + 1,
                    files.len()
                ));
                size = size.saturating_add(*bytes);
                if *bytes > 1_350_000 || size > 9_000_000 {
                    return Err(error(
                        "Файлы превышают лимит импорта D1. Оригиналы на Drive сохранены",
                    ));
                }
                let data = match cached_note(&index, path, md5) {
                    Some(data) => data,
                    None => api::download(id)?,
                };
                add("note", "", d1::note_body(path, &data)?);
            }
        }
    }
    progress("Проверяю настройки и связи…");
    let local = read("layer.json")?.unwrap_or_else(sputnik_core::layer::empty_layer);
    let remote = match api::find_layer()? {
        Some(id) => api::pull_layer(&id)?,
        None => Value::Null,
    };
    let mut layer = sputnik_core::layer::merge(&local, &remote).merged;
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
pub fn collect(email: &str) -> R<Vec<Value>> {
    DEADLINE.set(Some(Instant::now() + Duration::from_secs(600)));
    READING.set(true);
    let r = collect_inner(email);
    READING.set(false);
    DEADLINE.set(None);
    r
}
