//! Local inbox for reminders and changes to shared tasks assigned to or watched by this user.
use super::{now_ms, App};
use super::shared::Shared;
use serde_json::{json, Value};
use sputnik_core::{j::{o, s, text}, sharedcore as core, t};

impl App {
    pub fn push_alert(&mut self, id: String, list: &str, task: &str, title: &str, body: &str) {
        if id.is_empty() || self.alerts.iter().any(|a| a["id"] == id) { return; }
        self.alerts.insert(0, json!({
            "id": id, "list": list, "task": task, "title": title, "body": body,
            "at": now_ms(), "read": false,
        }));
        self.alerts.truncate(100);
        self.put("alerts.json", json!(self.alerts));
    }

    pub fn read_alert(&mut self, id: &str) -> Option<(String, String)> {
        let alert = self.alerts.iter_mut().find(|a| a["id"] == id)?;
        alert["read"] = json!(true);
        let target = (text(&alert["list"]), text(&alert["task"]));
        self.put("alerts.json", json!(self.alerts));
        Some(target)
    }

    pub fn read_all_alerts(&mut self) {
        for alert in &mut self.alerts { alert["read"] = json!(true); }
        self.put("alerts.json", json!(self.alerts));
    }

    /// Compare the cached shared records with a completed background pull. Never replay the
    /// whole shared sphere when a device connects for the first time.
    pub fn record_shared_changes(&mut self, before: &Shared) {
        let me = self.shared.me.clone();
        if me.is_empty() { return; }
        let mut found = Vec::new();
        for (cal, store) in &self.shared.stores {
            let Some(previous) = before.stores.get(cal) else { continue };
            if s(&previous["sync"]).is_empty() { continue; }
            for (key, rec) in o(&store["recs"]) {
                if core::kind_of(&rec["k"]) != Some("task") { continue; }
                let old = &previous["recs"][key];
                let at = core::last_time(rec);
                if at <= core::last_time(old) { continue; }
                let by = s(&rec["f"]["by"]);
                if by.is_empty() || by == me { continue; }
                let is_mine = |r: &Value| s(&r["f"]["$who"]) == me || s(&r["f"]["$watcher"]) == me;
                if !is_mine(rec) && !is_mine(old) { continue; }
                let who = self.shared.people(cal).iter().find(|p| s(&p["email"]) == by)
                    .map(|p| text(&p["name"])).unwrap_or_else(|| core::name_of(&rec["f"]["by"]));
                let fields: Vec<&str> = o(&rec["ft"]).iter().filter(|(_, stamp)| stamp.as_f64().unwrap_or(0.0) > core::last_time(old))
                    .map(|(name, _)| name.as_str()).collect();
                if fields.contains(&"$pipeReviews") {
                    if let Some(event) = rec["f"]["$pipeReviews"].as_array().and_then(|v| v.last()) {
                        let name = s(&event["name"]);
                        let action = match s(&event["action"]) {
                            "request" if event["watcher"] == me => Some(t!("отправил этап «{}» на ревью", name)),
                            "accept" if event["who"] == me => Some(t!("принял этап «{}»", name)),
                            "fix" | "back" if event["who"] == me => Some(t!("вернул этап «{}» на доработку · {}", name, s(&event["comment"]))),
                            _ => None,
                        };
                        if let Some(action) = action {
                            found.push((format!("review:{cal}:{key}:{at:.0}"), core::list_id(s(&rec["f"]["list"])), key.clone(), text(&rec["f"]["title"]), format!("{who} {action}")));
                            continue;
                        }
                    }
                }
                let action = if fields.contains(&"$who") && s(&rec["f"]["$who"]) == me {
                    t!("назначил вас исполнителем")
                } else if fields.contains(&"$watcher") && s(&rec["f"]["$watcher"]) == me {
                    t!("добавил вас смотрителем")
                } else if fields.contains(&"status") { t!("изменил статус") }
                else if fields.contains(&"$status") { t!("переместил задачу") }
                else if fields.contains(&"due") { t!("изменил срок") }
                else if fields.contains(&"notes") { t!("изменил заметку") }
                else if fields.contains(&"title") { t!("переименовал задачу") }
                else { t!("изменил задачу") };
                let title = text(&rec["f"]["title"]);
                found.push((format!("shared:{cal}:{key}:{at:.0}"), core::list_id(s(&rec["f"]["list"])), key.clone(), title, format!("{who} {action}")));
            }
        }
        for (id, list, task, title, body) in found {
            self.push_alert(id, &list, &task, &title, &body);
        }
    }
}
