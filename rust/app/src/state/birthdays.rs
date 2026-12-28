//! Personal birthday edits live in the Sputnik layer, including for read-only contacts.
use super::*;

impl App {
    pub fn event_title(e: &Value) -> String {
        if Self::is_birthday(e) { rem::bday_name(&e["summary"]) } else { text(&e["summary"]) }
    }

    pub(super) fn apply_birthdays(&mut self) {
        let settings = &self.layer["settings"];
        for event in self.events.iter_mut().filter(|e| Self::is_birthday(e)) {
            let edit = &settings[rem::birthday_key(event)]["v"];
            if edit.is_object() { rem::apply_birthday_edit(event, edit); }
        }
    }

    pub(super) fn birthday_props(year: Option<i64>, mins: &[i64], gift: i64) -> Value {
        let mut props = Self::remind_props(mins);
        props["sputnik"] = json!("birthday");
        props["sputnikYear"] = json!(year.map(|v| v.to_string()).unwrap_or_default());
        props["sputnikGift"] = json!(gift.to_string());
        if mins.is_empty() {
            props["sputnikR"] = json!("0");
            props["sputnikRemind"] = json!("");
        }
        props
    }

    #[allow(clippy::too_many_arguments)]
    pub fn edit_birthday(&mut self, e: &Value, name: &str, day: &str, year: Option<i64>, mins: &[i64], gift: i64, notes: &str) {
        let props = Self::birthday_props(year, mins, gift);
        let key = rem::birthday_key(e);
        let mut md = day.get(5..).unwrap_or_default();
        if day == s(&e["start"]["date"]) && self.setting(&key)["md"] == "02-29" {
            md = "02-29";
        }
        let edit = json!({"name": rem::bday_name(&json!(name)), "md": md, "props": props, "notes": notes});
        if self.native {
            for event in self.events.iter_mut().filter(|item| rem::birthday_key(item) == key) {
                rem::apply_birthday_edit(event, &edit);
            }
        } else if s(&e["calId"]).starts_with("sputnik:") {
            let id = Self::event_key(e);
            let mut original = self.layer["calendarEvents"][&id]["event"].clone();
            if !original.is_object() { return; }
            rem::apply_birthday_edit(&mut original, &edit);
            self.touch("calendarEvents", &id, json!({"event":original}));
        } else {
            self.set_setting(&key, edit);
            self.apply_birthdays();
            self.save_cache();
        }
        self.gift_tasks();
        self.say(t!("День рождения сохранён"));
    }
}
