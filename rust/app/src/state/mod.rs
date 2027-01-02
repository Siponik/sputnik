//! Состояние приложения «сначала локально»: экран читает память; действие меняет память, пишет файл и кладёт
//! операцию в очередь исходящих; Google обновляется в фоне (sync.rs). Порт app/lib/state/app_state.dart.
use sputnik_core::t;
pub mod bg;
pub mod demo;
pub mod update;
pub mod shared;
mod alerts;
mod birthdays;
mod spaces;
pub mod sync;
mod production;
mod space_create;
pub mod team;
mod native;
mod taskcodes;

use serde_json::{json, Value};
use sputnik_core::dates::{add_days, parse_ymd, ymd, ymd_to_due};
use sputnik_core::j::*;
use sputnik_core::{habits as hb, inbox, layer as lay, reminders as rem, repeat as rep, route, spheres as sph, templates as tpl, today};

pub use bg::{peek, run, with};

pub fn now_ms() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64
}
pub fn today_ymd() -> String {
    ymd(hb::now().date())
}
pub fn iso_now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// Плашка внизу окна: текст и необязательное действие («Отменить», «Открыть»).
pub struct Toast {
    pub text: String,
    pub label: String,
    pub act: Option<Box<dyn FnOnce(&mut App)>>,
    pub id: u64,
}

#[derive(Default, Clone)]
pub struct Flags {
    pub started: bool,
    pub syncing: bool,
    pub offline: bool,
    pub need_login: bool,
    pub logging_in: bool,
    pub login_stage: String,
    pub error: Option<String>,
    pub synced_at: Option<f64>,
    pub cloud_at: Option<f64>,
    pub cloud_err: Option<String>,
    pub load_ms: u128,
    pub demo: bool,
}

pub struct App {
    pub native: bool,
    pub active_space:String,
    pub lists: Vec<Value>,
    /// listId → [задача Google]
    pub tasks: Value,
    pub calendars: Vec<Value>,
    pub events: Vec<Value>,
    pub ev_from: String,
    pub ev_to: String,
    pub layer: Value,
    pub inbox_st: Value,
    /// Local notification history; shared task changes and reminders stay visible in the app.
    pub alerts: Vec<Value>,
    pub flags: Flags,
    /// «Знания» на Drive: идёт ли сверка и что показать в «Состоянии».
    pub notes_sync: crate::notesync::Status,
    pub toast: Option<Toast>,
    pub outbox: sync::Outbox,
    pub shared: shared::Shared,
    pub team: team::Session,
    pub cloud_reminders: Vec<Value>,
    pub bot_err: String,
    pub bot_at: Option<f64>,
    pub bot_received: Vec<Value>,
    pub bot_last: String,
    pub layer_id: Option<String>,
    pub notes: crate::notes::Notes,
    writer: bg::Writer,
    seq: u64,
    layer_dirty: bool,
    shown: Vec<String>,
    pub reaction: &'static str,
    pub timers: Timers,
    pub update: update::Update,
    shared_q: std::collections::VecDeque<shared::Job>,
    shared_busy: bool,
}

#[derive(Default)]
pub struct Timers {
    reaction: Option<slint::Timer>,
    pub layer: Option<slint::Timer>,
    pub bot: Option<slint::Timer>,
    pub toast: Option<slint::Timer>,
    pub outbox: Option<slint::Timer>,
    pub repeat: Vec<slint::Timer>,
}

impl App {
    pub fn load() -> App {
        let t0 = std::time::Instant::now();
        let mut layer = lay::empty_layer();
        extend(layer.as_object_mut().unwrap(), o(&crate::data::store::read_layer()));
        let cache = crate::data::store::read("cache.json").unwrap_or(Value::Null);
        let ops = crate::data::store::read("outbox.json").and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let shared = shared::Shared::load();
        let restore_shared = shared.is_some();
        let mut app = App {
            native: false,
            active_space:String::new(),
            lists: a(&cache["lists"]).to_vec(),
            tasks: if cache["tasks"].is_object() { cache["tasks"].clone() } else { json!({}) },
            calendars: a(&cache["calendars"]).to_vec(),
            events: a(&cache["events"]).to_vec(),
            ev_from: String::new(),
            ev_to: String::new(),
            layer,
            inbox_st: cache["inbox"].clone(),
            alerts: a(&crate::data::store::read("alerts.json").unwrap_or(Value::Null)).to_vec(),
            flags: Flags::default(),
            notes_sync: Default::default(),
            toast: None,
            outbox: sync::Outbox::new(ops),
            shared: shared.unwrap_or_default(),
            team: Default::default(),
            cloud_reminders: vec![],
            bot_err: String::new(),
            bot_at: None,
            bot_received: a(&cache["botReceived"]).to_vec(),
            bot_last: String::new(),
            layer_id: None,
            notes: crate::notes::Notes::load(),
            writer: bg::Writer::new(),
            seq: 0,
            layer_dirty: false,
            shown: vec![],
            reaction: "",
            timers: Timers::default(),
            update: update::Update { history: crate::data::store::read("updnotes.json").filter(|v| v.is_object()).unwrap_or(json!({})), ..Default::default() },
            shared_q: Default::default(),
            shared_busy: false,
        };
        let hour = app.layer["settings"]["remindHour"]["v"].as_str().map(String::from);
        rem::set_default_time(hour.as_deref());
        if !demo::on() {
            app.flags.need_login = !crate::data::google::signed_in();
            app.team.restore();
        }
        if demo::on() {
            demo::fill(&mut app);
        } else if restore_shared {
            app.shared.restore_cached_lists(&mut app.lists, &mut app.tasks);
        }
        app.migrate_sticker_topics();
        if !app.flags.need_login { app.number_tasks(); }
        app.flags.started = true;
        app.flags.load_ms = t0.elapsed().as_millis();
        app
    }

    /// Запись файла фоном (в демо — никуда).
    fn put(&self, name: &str, v: Value) {
        if !self.native && !self.flags.demo {
            self.writer.write(name, v);
        }
    }

    pub fn flush_files(&self) -> bool {
        self.writer.flush()
    }

    pub fn save_cache(&self) {
        self.put("cache.json", json!({"lists": self.lists, "tasks": self.tasks, "calendars": self.calendars,
            "events": self.events, "botReceived": self.bot_received, "inbox": self.inbox_st}));
    }
    pub fn save_outbox(&self) {
        self.put("outbox.json", Value::Array(self.outbox.ops.clone()));
    }
    pub fn save_shared(&self) {
        self.put("shared.json", self.shared.to_json());
    }

    // A single short-lived expression. Replacing the timer cancels the previous reset.
    pub fn react(&mut self, face: &'static str) {
        if self.reaction == face { return; }
        self.reaction = face;
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::SingleShot, std::time::Duration::from_millis(1450), || {
            with(|app| app.reaction = "");
        });
        self.timers.reaction = Some(timer);
    }

    // ---------- плашка ----------

    pub fn say(&mut self, text: impl Into<String>) {
        self.say_act(text, "", None);
    }

    pub fn say_act(&mut self, text: impl Into<String>, label: &str, act: Option<Box<dyn FnOnce(&mut App)>>) {
        self.seq += 1;
        let id = self.seq;
        self.toast = Some(Toast { text: text.into(), label: label.into(), act, id });
        let t = slint::Timer::default();
        t.start(slint::TimerMode::SingleShot, std::time::Duration::from_secs(6), move || {
            with(|a| {
                if a.toast.as_ref().is_some_and(|x| x.id == id) {
                    a.toast = None;
                }
            });
        });
        self.timers.toast = Some(t);
    }

    pub fn toast_act(&mut self) {
        if let Some(t) = self.toast.take() {
            if let Some(f) = t.act {
                f(self);
            }
        }
    }

    // ---------- слой ----------

    pub fn lt(&self, id: &str) -> &Value {
        &self.layer["tasks"][id]
    }
    pub fn ll(&self, id: &str) -> &Value {
        &self.layer["lists"][id]
    }
    pub fn settings(&self) -> &Value {
        &self.layer["settings"]
    }
    pub fn setting(&self, key: &str) -> &Value {
        &self.layer["settings"][key]["v"]
    }
    pub fn set_setting(&mut self, key: &str, v: Value) {
        self.touch("settings", key, json!({ "v": v }));
    }

    pub fn touch(&mut self, section: &str, key: &str, patch: Value) {
        lay::touch(&mut self.layer, section, key, &patch, now_ms());
        if !self.native && (section == "tasks" || section == "lists") {
            self.push_shared(section, key);
        }
        self.save_layer();
    }

    pub fn save_layer(&mut self) {
        if self.native { return; }
        self.layer_dirty = true;
        self.put("layer.json", self.layer.clone());
        let t = slint::Timer::default();
        t.start(slint::TimerMode::SingleShot, std::time::Duration::from_secs(4), || { with(|a| a.sync_layer_soon()); });
        self.timers.layer = Some(t);
        let b = slint::Timer::default();
        b.start(slint::TimerMode::SingleShot, std::time::Duration::from_secs(3), || { with(|a| a.bot_sync()); });
        self.timers.bot = Some(b);
    }

    fn writer_layer(&self) {
        self.put("layer.json", self.layer.clone());
    }
    fn layer_dirty_again(&mut self) {
        self.layer_dirty = true;
    }

    fn sync_layer_soon(&mut self) {
        if !self.layer_dirty || self.flags.need_login {
            return;
        }
        self.layer_dirty = false;
        self.sync_layer();
    }

    // ---------- что показывать ----------

    pub fn list(&self, id: &str) -> Option<&Value> {
        self.lists.iter().find(|l| l["id"] == id)
    }
    pub fn list_name(&self, id: &str) -> String {
        self.list(id).map(|l| text(&l["title"])).unwrap_or_default()
    }
    pub fn tasks_of(&self, list: &str) -> &[Value] {
        a(&self.tasks[list])
    }
    fn tasks_mut(&mut self, list: &str) -> &mut Vec<Value> {
        if !self.tasks.is_object() {
            self.tasks = json!({});
        }
        let m = self.tasks.as_object_mut().unwrap();
        let e = m.entry(list.to_string()).or_insert_with(|| json!([]));
        if !e.is_array() {
            *e = json!([]);
        }
        e.as_array_mut().unwrap()
    }
    pub fn task(&self, list: &str, id: &str) -> Option<&Value> {
        self.tasks_of(list).iter().find(|t| t["id"] == id)
    }
    /// Список задачи (по id).
    pub fn list_of_task(&self, id: &str) -> Option<String> {
        o(&self.tasks).iter().find(|(_, v)| a(v).iter().any(|t| t["id"] == id)).map(|(k, _)| k.clone())
    }
    pub fn is_done(t: &Value) -> bool {
        t["status"] == "completed"
    }
    pub fn top(t: &Value) -> bool {
        t["parent"].is_null() && !s(&t["title"]).trim().is_empty() && t["deleted"] != true
    }

    /// Списки, которые можно открыть на доске и в сфере.
    pub fn browsable_lists(&self) -> impl Iterator<Item = &Value> {
        self.lists.iter().filter(|list| {
            let id = s(&list["id"]);
            self.ll(id)["gone"] != true && !tpl::is_habit_list(list, &self.layer) && !sph::list_archived(id, &self.layer)
        })
    }

    /// Списки для рабочих подборок, в которых учитывается настройка «Сегодня».
    pub fn board_lists(&self) -> Vec<Value> {
        self.browsable_lists().filter(|list| self.ll(s(&list["id"]))["hidden"] != true).cloned().collect()
    }

    pub fn board(&self, list: &str) -> Value {
        tpl::board_of(list, &self.layer)
    }

    /// Старые стикеры хранили одну «тему». Переносим её в метку списка и задачи один раз.
    fn migrate_sticker_topics(&mut self) {
        let lists = self.board_lists();
        let mut changed = false;
        for list in lists {
            let id = text(&list["id"]);
            if s(&self.board(&id)["view"]) != "stickers" { continue; }
            let topics = a(&sputnik_core::stickers::topics_of(self.ll(&id))).to_vec();
            let mut labels = a(&self.board(&id)["labels"]).to_vec();
            let mut updates = Vec::new();
            for task in self.tasks_of(&id) {
                let task_id = text(&task["id"]);
                let layer = self.lt(&task_id);
                if !a(&layer["labels"]).is_empty() { continue; }
                let Some(topic) = topics.iter().find(|topic| topic["id"] == layer["topic"] && !s(&topic["id"]).is_empty()) else { continue };
                let name = text(&topic["name"]);
                let label_id = if let Some(label) = labels.iter().find(|label| s(&label["name"]) == name) {
                    text(&label["id"])
                } else {
                    let base = format!("legacy-{}", s(&topic["id"]));
                    let mut candidate = base.clone();
                    let mut suffix = 2;
                    while labels.iter().any(|label| s(&label["id"]) == candidate) {
                        candidate = format!("{base}-{suffix}");
                        suffix += 1;
                    }
                    let hue = sputnik_core::stickers::topic_color(topic);
                    let palette = sputnik_core::templates::palette();
                    let color = a(&palette).iter().position(|entry| s(&entry["v"]) == hue).unwrap_or(0);
                    labels.push(json!({"id": candidate, "name": name, "color": color}));
                    candidate
                };
                updates.push((task_id, label_id));
            }
            if updates.is_empty() { continue; }
            lay::touch(&mut self.layer, "lists", &id, &json!({"labels": labels}), now_ms());
            self.push_shared("lists", &id);
            for (task_id, label_id) in updates {
                lay::touch(&mut self.layer, "tasks", &task_id, &json!({"labels": [label_id]}), now_ms());
                self.push_shared("tasks", &task_id);
            }
            changed = true;
        }
        if changed { self.save_layer(); }
    }

    pub fn col_of(&self, t: &Value, cols: &[Value]) -> String {
        if Self::is_done(t) {
            return "done".into();
        }
        let st = &self.lt(s(&t["id"]))["status"];
        if t_(st) && st != "done" && cols.iter().any(|c| c["id"] == *st) {
            text(st)
        } else {
            cols.first().map(|c| text(&c["id"])).unwrap_or_else(|| "inbox".into())
        }
    }

    /// Задачи доски по колонкам; выполненные раньше срока архива — не на доске.
    pub fn columns(&self, list: &str) -> Vec<(Value, Vec<Value>)> {
        let b = self.board(list);
        let cols = a(&b["cols"]).to_vec();
        let days = tpl::archive_days(self.ll(list));
        let now = now_ms();
        let items: Vec<Value> = self.tasks_of(list).iter().filter(|t| Self::top(t) && !tpl::is_archived(t, days, now)).cloned().collect();
        let ordered = tpl::order_tasks(&items, &self.layer["tasks"], &tpl::sort_of(self.ll(list)));
        let mut out: Vec<(Value, Vec<Value>)> = cols.iter().map(|c| (c.clone(), vec![])).collect();
        for t in ordered {
            let c = self.col_of(&t, &cols);
            if let Some(x) = out.iter_mut().find(|x| x.0["id"] == c.as_str()) {
                x.1.push(t);
            }
        }
        out
    }

    /// «Сегодня»: открытые со сроком сегодня и раньше + сделанные сегодня.
    pub fn today_items(&self) -> Vec<(String, Value)> {
        let td = today_ymd();
        let mut out: Vec<(String, Value)> = vec![];
        for l in self.space_boards() {
            let id = text(&l["id"]);
            if self.ll(&id)["quiet"] == true {
                continue;
            }
            for x in self.tasks_of(&id) {
                if !Self::top(x) {
                    continue;
                }
                if id.starts_with("sh:") && !self.mine(x) {
                    continue;
                }
                let due = day10(&x["due"]);
                if Self::is_done(x) {
                    if day10(&x["completed"]) == td || (!due.is_empty() && due == td) {
                        out.push((id.clone(), x.clone()));
                    }
                } else if (!due.is_empty() && due <= td) || sputnik_core::planning::planned(self.lt(s(&x["id"])), &td) {
                    out.push((id.clone(), x.clone()));
                }
            }
        }
        let prio = |x: &Value| n(&self.lt(s(&x["id"]))["priority"]).unwrap_or(2.0) as i64;
        let slot = |x: &Value| self.lt(s(&x["id"]))["slot"]["s"].as_str().unwrap_or("99").to_string();
        out.sort_by(|a0, b0| {
            (Self::is_done(&a0.1) as i32).cmp(&(Self::is_done(&b0.1) as i32))
                .then(slot(&a0.1).cmp(&slot(&b0.1)))
                .then(prio(&a0.1).cmp(&prio(&b0.1)))
                .then(day10(&a0.1["due"]).cmp(&day10(&b0.1["due"])))
        });
        out
    }

    /// Задачи со сроком в этот день (все списки).
    pub fn tasks_on(&self, day: &str) -> Vec<(String, Value)> {
        let mut out = vec![];
        for l in self.space_boards() {
            let id = text(&l["id"]);
            for x in self.tasks_of(&id) {
                if Self::top(x) && (day10(&x["due"]) == day || sputnik_core::planning::planned(self.lt(s(&x["id"])), day)) {
                    out.push((id.clone(), x.clone()));
                }
            }
        }
        out
    }

    /// События дня (местное время), весь день — первыми.
    pub fn events_on(&self, day: &str) -> Vec<Value> {
        let mut out: Vec<Value> = self.calendar_events()
            .filter_map(|e| {
                if e["sputnikRepeat"]["every"].is_string() {
                    return sputnik_core::planning::occurrence(e,day).map(std::borrow::Cow::Owned);
                }
                Some(std::borrow::Cow::Borrowed(e))
            })
            .filter(|e| {
                if e["status"] == "cancelled" { return false; }
                let st = &e["start"];
                if st["date"].is_string() {
                    let end = if e["end"]["date"].is_string() { s(&e["end"]["date"]) } else { s(&st["date"]) };
                    return s(&st["date"]) <= day && day < end;
                }
                sputnik_core::dashboard::timed_span(s(&st["dateTime"]), s(&e["end"]["dateTime"]), day).is_some()
            })
            .map(std::borrow::Cow::into_owned).collect();
        out.sort_by(|a0, b0| s(&a0["start"]["dateTime"]).cmp(s(&b0["start"]["dateTime"])));
        out
    }

    pub fn is_birthday(e: &Value) -> bool {
        e["extendedProperties"]["private"]["sputnik"] == "birthday" || e["eventType"] == "birthday" || s(&e["calId"]).contains("#contacts@")
    }

    /// Показывать ли календарь: выбран в Google, не скрыт в слое, не служебный.
    pub fn cal_shown(&self, c: &Value) -> bool {
        if s(&c["summary"]).starts_with("Спутник · ") || s(&c["description"]).contains("sputnik-sphere") {
            return false;
        }
        let r = &self.layer["cals"][s(&c["id"])];
        if r.is_object() && !r["hidden"].is_null() {
            return r["hidden"] != true;
        }
        c["selected"] == true || c["primary"] == true
    }


    // ---------- привычки ----------

    pub fn habit_list(&self) -> Option<Value> {
        self.lists.iter().find(|l| tpl::is_habit_list(l, &self.layer)).cloned()
    }

    pub fn habits(&self) -> Vec<Value> {
        let Some(hl) = self.habit_list() else { return vec![] };
        let mut items: Vec<&Value> = self.tasks_of(s(&hl["id"])).iter().filter(|t| t["parent"].is_null() && !Self::is_done(t)).collect();
        items.sort_by(|a0, b0| s(&a0["position"]).cmp(s(&b0["position"])));
        let hs: Vec<Value> = items
            .iter()
            .map(|t| {
                let m = &self.layer["habits"][s(&t["id"])];
                let name = if s(&t["title"]).is_empty() { json!("Без названия") } else { t["title"].clone() };
                json!({"id": t["id"], "name": name, "days": if m["days"].is_null() { json!([]) } else { m["days"].clone() },
                    "win": m["win"], "time": m["time"], "end": m["end"], "createdAt": m["createdAt"], "part": m["part"],
                    "perWeek": m["perWeek"], "goal": m["goal"], "icon": m["icon"], "color": m["color"], "remind": m["remind"], "tipHide": m["tipHide"]})
            })
            .collect();
        hb::sort_habits(&hs)
    }

    pub fn habit_log(&self) -> &Value {
        &self.layer["log"]
    }

    pub fn habits_left(&self) -> usize {
        let td = today_ymd();
        self.habits().iter().filter(|h| !hb::is_done(self.habit_log(), &h["id"], &td)).count()
    }

    /// Отметка сегодня (у количества — «+1»).
    pub fn toggle_habit(&mut self, h: &Value) {
        let day = today_ymd();
        let mark = hb::next_mark(self.habit_log(), h, &day);
        self.touch("log", &hb::log_key(&h["id"], &day), mark);
        let streak = hb::stats(h, self.habit_log())["streak"].as_i64().unwrap_or(0);
        if hb::is_done(self.habit_log(), &h["id"], &day) {
            if hb::MILESTONES.contains(&streak) {
                self.react("♥‿♥");
                self.say(t!("Серия {}! {}", streak, text(&h["name"])));
            } else {
                self.react("^_^");
            }
        }
    }

    /// Задним числом: state = done | skip | none.
    pub fn set_habit_day(&mut self, h: &Value, day: &str, state: &str) {
        self.touch("log", &hb::log_key(&h["id"], day), hb::day_mark(h, state));
    }

    pub fn save_habit(&mut self, id: &str, patch: Value) {
        self.touch("habits", id, patch);
    }

    pub fn add_habit(&mut self, name: String, fields: Value, notes: &str) {
        self.add_space_habit(name,fields,notes,self.active_space.clone());
    }

    fn add_space_habit(&mut self,name:String,fields:Value,notes:&str,owner:String){
        if let Some(hl) = self.habit_list() {
            let t = self.queue_task(s(&hl["id"]), &name, None, json!({}), None, notes);
            self.place_new(format!("h:{}",s(&t["id"])),&owner);
            let mut f = fields;
            f["createdAt"] = json!(today_ymd());
            self.touch("habits", s(&t["id"]), f);
            self.after_outbox();
            return;
        }
        let notes = notes.to_string();
        run(|| crate::data::api::create_list("Привычки"), move |app, r| match r {
            Ok(l) => {
                app.lists.push(l);
                app.add_space_habit(name, fields, &notes,owner);
            }
            Err(e) => app.say(t!("Не получилось создать список «Привычки»: {}", e)),
        });
    }

    pub fn rename_habit(&mut self, id: &str, name: &str) {
        if let Some(hl) = self.habit_list() {
            let lid = text(&hl["id"]);
            if let Some(t) = self.task(&lid, id).cloned() {
                self.rename(&lid, &t, name);
            }
        }
    }

    pub fn remove_habit(&mut self, id: &str) {
        if let Some(hl) = self.habit_list() {
            let lid = text(&hl["id"]);
            if let Some(t) = self.task(&lid, id).cloned() {
                self.remove(&lid, &t);
            }
        }
    }

    // ---------- доска ----------

    pub fn set_list_field(&mut self, list: &str, patch: Value) {
        self.touch("lists", list, patch);
    }

    /// Ручной выбор списка учит угадывание (settings.route).
    pub fn learn_route(&mut self, title: &str, list: &str, topic: &Value) {
        let cur = self.layer["settings"]["route"].clone();
        let learned = route::learn(&cur, title, list, topic);
        self.touch("settings", "route", learned);
    }

    pub fn set_task(&mut self, id: &str, patch: Value) {
        self.touch("tasks", id, patch);
    }

    /// Перенос в другой список: создать там, удалить здесь; поля слоя едут с задачей.
    pub fn move_to_list(&mut self, from: &str, t: &Value, to: &str) -> Option<String> {
        if from == to {
            return None;
        }
        let mut l = self.lt(s(&t["id"])).clone();
        if let Some(m) = l.as_object_mut() {
            m.shift_remove("t");
        }
        let allowed: Vec<String> = a(&self.board(to)["labels"]).iter().map(|x| text(&x["id"])).collect();
        let selected: Vec<Value> = a(&l["labels"]).iter().filter(|x| allowed.iter().any(|id| id == s(x))).cloned().collect();
        l["labels"] = json!(selected);
        let x = self.add_task(to, s(&t["title"]), Some(&day10(&t["due"])), l, None, s(&t["notes"]));
        let id = text(&t["id"]);
        self.tasks_mut(from).retain(|y| y["id"] != id.as_str());
        if id.starts_with("tmp-") {
            self.outbox.drop_tmp(&id);
        } else {
            self.outbox.add(json!({"op": "delete", "list": from, "id": id}));
        }
        self.after_outbox();
        self.say(t!("Перенесено в «{}»", self.list_name(to)));
        Some(text(&x["id"]))
    }

    pub fn duplicate(&mut self, list: &str, t: &Value) {
        let mut l = self.lt(s(&t["id"])).clone();
        if let Some(m) = l.as_object_mut() {
            m.shift_remove("t");
        }
        self.add_task(list, &format!("{} (копия)", s(&t["title"])), Some(&day10(&t["due"])), l, None, s(&t["notes"]));
    }

    /// Архив списка: выполненные дольше срока архива.
    pub fn archived(&self, list: &str) -> Vec<Value> {
        let days = tpl::archive_days(self.ll(list));
        let now = now_ms();
        let mut v: Vec<Value> = self.tasks_of(list).iter().filter(|t| Self::top(t) && Self::is_done(t) && tpl::is_archived(t, days, now)).cloned().collect();
        v.sort_by(|a0, b0| s(&b0["completed"]).cmp(s(&a0["completed"])));
        v
    }

    /// Открытые задачи верхнего уровня (with_done — и выполненные до архива).
    pub fn top_tasks(&self, list: &str, with_done: bool) -> Vec<Value> {
        let days = tpl::archive_days(self.ll(list));
        let now = now_ms();
        self.tasks_of(list)
            .iter()
            .filter(|t| Self::top(t) && if with_done { !tpl::is_archived(t, days, now) } else { !Self::is_done(t) })
            .cloned()
            .collect()
    }

    pub fn subtasks(&self, list: &str, id: &str) -> Vec<Value> {
        let mut v: Vec<Value> = self.tasks_of(list).iter().filter(|t| t["parent"] == id && t["deleted"] != true).cloned().collect();
        v.sort_by(|a0, b0| s(&a0["position"]).cmp(s(&b0["position"])));
        // свой порядок из слоя (перетаскивание за ручку) — поверх порядка Google
        let ord = |x: &Value| self.lt(s(&x["id"]))["ord"].as_i64().unwrap_or(i64::MAX);
        v.sort_by_key(|x| ord(x));
        v
    }

    pub fn add_subtask(&mut self, list: &str, parent: &str, title: &str) -> String {
        let tmp = self.tmp_id();
        self.tasks_mut(list).push(json!({"id": tmp, "title": title, "status": "needsAction", "parent": parent}));
        self.outbox.add(json!({"op": "create", "list": list, "tmp": tmp, "body": {"title": title}, "parent": parent}));
        self.after_outbox();
        tmp
    }

    // ---------- события и дни рождения (сразу в Google: событие без связи создать нельзя) ----------

    fn remind_props(mins: &[i64]) -> Value {
        if mins.is_empty() {
            return json!({});
        }
        let mut u: Vec<i64> = vec![];
        for m in mins {
            if !u.contains(m) {
                u.push(*m);
            }
        }
        json!({"sputnikR": "1", "sputnikRemind": u.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(",")})
    }

    fn local_iso(day: &str, hhmm: &str) -> String {
        let d = parse_ymd(day).unwrap_or_else(|| hb::now().date());
        let (h, m) = hhmm.split_once(':').map(|(a0, b0)| (a0.parse().unwrap_or(0), b0.parse().unwrap_or(0))).unwrap_or((0, 0));
        let dt = d.and_hms_opt(0, 0, 0).unwrap() + chrono::Duration::minutes(h * 60 + m);
        rem::iso(rem::local(dt))
    }

    // Personal edits live in the Sputnik layer. Imported records stay read-only.
    pub fn calendar_events(&self) -> impl Iterator<Item=&Value> {
        let local = if self.native { &Value::Null } else { &self.layer["calendarEvents"] };
        sputnik_core::planning::calendar_events(&self.events,local)
    }

    pub fn event_key(e:&Value) -> String {
        sputnik_core::planning::event_key(e)
    }

    pub fn remove_event(&mut self, e:&Value) {
        let key = Self::event_key(e);
        if self.native {
            self.events.retain(|v| Self::event_key(v) != key);
        } else {
            self.touch("calendarEvents",&key,json!({"gone":true,"event":null}));
        }
    }

    pub fn busy_events(&self, day: &str) -> Vec<Value> {
        let mut events = self.events_on(day);
        for (_,t) in self.tasks_on(day) {
            for b in sputnik_core::planning::sessions(self.lt(s(&t["id"]))).iter().filter(|b| b["day"] == day) {
                events.push(json!({"summary":t["title"],"start":{"dateTime":Self::local_iso(day,s(&b["s"]))},
                    "end":{"dateTime":Self::local_iso(day,s(&b["e"]))}}));
            }
        }
        events
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_event(&mut self, original: Option<&Value>, title:&str, day:&str, last:&str,
        slot:Option<(String,String)>, notes:&str, remind:&[i64], location:&str,
        repeat:&Value, label_list:&str, labels:&[String], sphere:&str) -> bool {
        let Some(last_date) = parse_ymd(last) else { self.say(t!("Проверьте время в календаре")); return false };
        if last < day || slot.as_ref().is_some_and(|(a,b)| last == day && b <= a) {
            self.say(t!("Окончание должно быть позже начала"));
            return false;
        }
        let cal = if self.native { self.team.current.clone() } else { format!("sputnik:{}",self.active_space) };
        let mut event = original.cloned().unwrap_or_else(||json!({"id":team::uid(),"calId":cal}));
        event["sputnikRepeat"] = repeat.clone();
        event["summary"] = json!(title);
        event["description"] = json!(notes);
        event["location"] = json!(location);
        match slot {
            Some((st,en)) => {
                event["start"] = json!({"dateTime":Self::local_iso(day,&st)});
                event["end"] = json!({"dateTime":Self::local_iso(last,&en)});
            }
            None => {
                event["start"] = json!({"date":day});
                event["end"] = json!({"date":ymd(add_days(last_date,1))});
            }
        }
        let pv = &mut event["extendedProperties"]["private"];
        pv["sputnikR"] = json!("1");
        pv["sputnikRemind"] = json!(remind.iter().map(i64::to_string).collect::<Vec<_>>().join(","));
        pv["sputnikLabels"] = json!(serde_json::to_string(labels).unwrap_or_default());
        pv["sputnikLabelList"] = json!(label_list);
        if !sphere.is_empty() && sphere != ":none" { pv["sputnikSphere"] = json!(sphere); }
        let key = Self::event_key(&event);
        if self.native {
            if let Some(old) = self.events.iter_mut().find(|e| Self::event_key(e)==key) { *old=event; }
            else if original.is_none() { self.events.push(event); }
            else { return false; }
        } else {
            if original.is_none() { self.place_new(format!("c:{cal}"),&self.active_space.clone()); }
            self.touch("calendarEvents",&key,json!({"event":event}));
        }
        self.say(if original.is_some() { t!("Событие сохранено") } else { t!("Событие добавлено") });
        true
    }

    pub fn create_birthday(&mut self, name: &str, day: &str, year: Option<i64>, remind: &[i64], gift_days: i64, notes: &str) {
        let mut props = Self::birthday_props(year, remind, gift_days);
        let lists = self.space_boards();
        if let Some(list) = lists.iter().find(|l| self.board(s(&l["id"]))["view"] == "stickers").or_else(|| lists.first()) {
            props["sputnikGiftList"] = list["id"].clone();
        }
        let cal = if self.native { self.team.current.clone() } else { format!("sputnik:{}", self.active_space) };
        let next = ymd(add_days(parse_ymd(day).unwrap_or_else(|| hb::now().date()), 1));
        let event = json!({"id":team::uid(), "calId":cal, "summary":rem::bday_name(&json!(name)),
            "description":notes, "start":{"date":day}, "end":{"date":next}, "sputnikRepeat":{"every":"year"},
            "transparency":"transparent", "extendedProperties":{"private":props}});
        if self.native {
            self.events.push(event);
        } else {
            self.place_new(format!("c:{cal}"), &self.active_space.clone());
            self.touch("calendarEvents", &Self::event_key(&event), json!({"event":event}));
            self.gift_tasks();
        }
        self.say(t!("День рождения сохранён"));
    }

    /// Подарки ко дням рождения: задача заводится сама, когда подошёл день (settings.gifts — уже заведённые).
    pub fn gift_tasks(&mut self) {
        if self.flags.need_login { return; }
        let today = today_ymd();
        let ls = self.board_lists();
        let birthdays: Vec<_> = self.calendar_events().filter(|e| Self::is_birthday(e))
            .filter(|e| {
                let cal = s(&e["calId"]);
                if !cal.starts_with("sputnik:") { return true; }
                let target = &e["extendedProperties"]["private"]["sputnikGiftList"];
                ls.iter().any(|list| {
                    if list["id"] != *target { return false; }
                    let key = self.list_sphere(list).map(|id| format!("s:{id}"))
                        .unwrap_or_else(|| format!("l:{}", s(&list["id"])));
                    self.space_owner(&key) == self.space_owner(&format!("c:{cal}"))
                })
            })
            .map(|e| sputnik_core::planning::next_birthday(e, &today)).collect();
        let due = sputnik_core::create::gifts_due(&birthdays, &today);
        for g in due {
            let key = text(&g["key"]);
            if !self.layer["settings"]["gifts"][key.as_str()].is_null() {
                continue;
            }
            let dest = g["listId"].as_str().filter(|id| ls.iter().any(|l| l["id"] == *id)).map(String::from)
                .or_else(|| ls.iter().find(|l| s(&self.board(s(&l["id"]))["view"]) == "stickers").map(|l| text(&l["id"])))
                .or_else(|| ls.first().map(|l| text(&l["id"])));
            let Some(dest) = dest else { return };
            self.add_task(&dest, s(&g["title"]), Some(s(&g["due"])), json!({}), None, "");
            let mut gifts = o(&self.layer["settings"]["gifts"]).clone();
            gifts.insert(key, json!(now_ms()));
            gifts.shift_remove("t");
            self.touch("settings", "gifts", Value::Object(gifts));
        }
    }

    // ---------- повторы ----------

    pub fn roll_repeats(&mut self, quiet: bool) {
        let ls: Vec<Value> = self.lists.iter().filter(|l| !tpl::is_habit_list(l, &self.layer)).cloned().collect();
        let todo = rep::due_repeats(&ls, &self.tasks, &self.layer["tasks"]);
        let td = today_ymd();
        for r in todo {
            let list = text(&r["listId"]);
            let t = r["task"].clone();
            let Some(day) = rep::next_due(&r["rule"], &day10(&t["due"]), &td) else { continue };
            let have = rep::existing_next(self.tasks_of(&list), &t, &day);
            if !have.is_null() {
                self.touch("tasks", s(&t["id"]), json!({"repeatNext": have["id"], "repeatAt": now_ms()}));
                continue;
            }
            let was = self.lt(s(&t["id"])).clone();
            let mut carry = Json::new();
            for k in rep::CARRY {
                if !was[k].is_null() {
                    carry.insert(k.into(), was[k].clone());
                }
            }
            let x = self.add_task(&list, s(&t["title"]), Some(&day), Value::Object(carry), None, s(&t["notes"]));
            self.touch("tasks", s(&t["id"]), json!({"repeatNext": x["id"], "repeatAt": now_ms()}));
            if !quiet {
                self.say(t!("Повтор: «{}» — снова {}", s(&t["title"]), if day == td { t!("сегодня").to_string() } else { day }));
            }
        }
    }

    /// «Отменить» выполнение в первые 10 минут убирает созданную копию.
    fn unroll(&mut self, list: &str, t: &Value) {
        let was = self.lt(s(&t["id"])).clone();
        let Some(next) = was["repeatNext"].as_str().map(String::from) else { return };
        if now_ms() - n(&was["repeatAt"]).unwrap_or(0.0) > 600_000.0 {
            return;
        }
        self.touch("tasks", s(&t["id"]), json!({"repeatNext": null, "repeatAt": null}));
        if let Some(x) = self.task(list, &next).cloned() {
            if !Self::is_done(&x) {
                self.remove_quiet(list, &x);
            }
        }
    }

    // ---------- входящие от Claude ----------

    pub fn pull_inbox_layer(&mut self) {
        let r = inbox::pull_patches(&self.inbox_st, &self.layer);
        let def = n(&self.layer["settings"]["remind"]["task"][0]).unwrap_or(60.0);
        for x in a(&r["spheres"]) {
            self.touch("spheres", s(&x[0]), x[1].clone());
        }
        for x in a(&r["lists"]) {
            self.touch("lists", s(&x[0]), x[1].clone());
        }
        for x in a(&r["tasks"]) {
            let mut p = x[1].clone();
            if self.lt(s(&x[0]))["remind"].is_null() && p["remind"].is_null() {
                p["remind"] = json!({"kind": "lead", "min": num(def)});
            }
            self.touch("tasks", s(&x[0]), p);
        }
    }

    pub fn inbox_items(&self) -> Vec<Value> {
        inbox::pending(&self.inbox_st, &self.board_lists(), &self.tasks, &self.layer["tasks"])
    }

    pub fn accept_inbox(&mut self, items: &[Value]) {
        if !items.is_empty() { self.react(";)"); }
        for x in items {
            let t = &x["task"];
            self.touch("tasks", s(&t["id"]), json!({"inbox": "accepted"}));
            if let Some(dest) = x["dest"].as_str() {
                if dest != s(&x["listId"]) {
                    self.move_to_list(s(&x["listId"]), t, dest);
                }
            }
        }
        if items.len() > 1 {
            self.say(t!("Принято задач: {}", items.len()));
        } else if let Some(x) = items.first() {
            self.say(t!("«{}» — принято", s(&x["task"]["title"])));
        }
    }

    pub fn reject_inbox(&mut self, x: &Value) {
        let t = x["task"].clone();
        self.touch("tasks", s(&t["id"]), json!({"inbox": "rejected"}));
        self.remove_quiet(s(&x["listId"]), &t);
        self.say(t!("«{}» — отклонено и удалено", s(&t["title"])));
    }

    // ---------- списки и сферы ----------

    pub fn spheres(&self) -> Vec<Value> {
        let mut v = sph::spheres_from(&self.layer);
        if !self.native { v.extend(self.shared.sphere_items()); }
        v
    }

    pub fn sphere_of(&self, list: &str) -> Option<String> {
        self.list(list).and_then(|row| self.list_sphere(row))
    }

    pub fn list_sphere(&self, list: &Value) -> Option<String> {
        if let Some(cal) = list["shared"].as_str() {
            return Some(sputnik_core::sharedcore::sphere_id(cal));
        }
        let list = s(&list["id"]);
        sph::sphere_of(list, &self.layer).or_else(|| {
            let id = s(&self.ll(list)["sphere"]);
            sputnik_core::sharedcore::cal_of_sphere(id)?;
            self.shared.sphere_items().iter().any(|sphere| sphere["id"] == id).then(|| id.to_string())
        })
    }

    pub fn create_list(&mut self, title: &str, template: &str, sphere: Option<String>, view: Option<String>, then: Option<Box<dyn FnOnce(&mut App, String) + Send>>) {
        if self.native {
            let mut fields = json!({"template":template,"sphere":sphere});
            if let Some(view) = view { fields["view"] = json!(view); }
            self.native_list(title,fields);
            return;
        }
        let title = title.to_string();
        let template = template.to_string();
        let cal = sphere.as_deref().and_then(|x| sputnik_core::sharedcore::cal_of_sphere(x).map(String::from));
        if let Some(cal) = cal {
            self.shared_create_list(&cal, &title, template, sphere, view, then);
            return;
        }
        let owner=self.active_space.clone();
        run(move || crate::data::api::create_list(&title), move |app, r| match r {
            Ok(l) => {
                let id = text(&l["id"]);
                app.lists.push(l);
                if sphere.is_none(){app.place_new(format!("l:{id}"),&owner);}
                let mut p = json!({"template": template});
                if matches!(template.as_str(),"flow-code"|"flow-game"|"flow-ui"|"notes-ideas"|"notes-week") {
                    let preset=tpl::template_of(&p["template"],&app.layer);
                    extend(p.as_object_mut().unwrap(),o(&tpl::own_patch(&preset)));
                }
                if let Some(sp) = sphere {
                    p["sphere"] = json!(sp);
                }
                if let Some(v) = view {
                    p["view"] = json!(v);
                }
                app.touch("lists", &id, p);
                if let Some(f) = then {
                    f(app, id);
                }
            }
            Err(e) => app.say(t!("Список не создался: {}", e)),
        });
    }

    pub fn rename_list(&mut self, id: &str, title: &str) {
        let Some(l) = self.lists.iter_mut().find(|x| x["id"] == id) else { return };
        if l["title"] == title {
            return; // то же название — в Google не ходим
        }
        let was = l["title"].clone();
        l["title"] = json!(title);
        if self.native { return; }
        if id.starts_with("sh:") {
            self.shared_rename_list(id, title);
            return;
        }
        let (id2, t2) = (id.to_string(), title.to_string());
        run(move || crate::data::api::rename_list(&id2, &t2), move |app, r| {
            if let Err(e) = r {
                if let Some(l) = app.lists.iter_mut().find(|x| x["id"] == was["id"].clone().as_str().unwrap_or("")) {
                    l["title"] = was;
                }
                app.say(t!("Не переименовался: {}", e));
            }
        });
    }

    pub fn delete_list(&mut self, id: &str) {
        let id = id.to_string();
        let i2 = id.clone();
        let done = move |app: &mut App, r: Result<(), String>| match r {
            Ok(()) => {
                let ids: Vec<String> = app.tasks_of(&id).iter().map(|t| text(&t["id"])).collect();
                lay::forget_list(&mut app.layer, &id, &ids, now_ms());
                app.lists.retain(|l| l["id"] != id.as_str());
                if let Some(m) = app.tasks.as_object_mut() {
                    m.shift_remove(&id);
                }
                app.save_layer();
                app.say(t!("Список удалён"));
            }
            Err(e) => app.say(t!("Не удалось удалить список: {}", e)),
        };
        if self.native { done(self, Ok(())); return; }
        if i2.starts_with("sh:") {
            self.shared_job(Box::new(move |sh| {
                let r = sh.delete_list(&i2).map_err(|e| e.to_string());
                Box::new(move |app: &mut App| done(app, r))
            }));
        } else {
            run(move || crate::data::api::delete_list(&i2).map_err(|e| e.to_string()), done);
        }
    }

    pub fn switch_template(&mut self, list: &str, tpl_id: &str) {
        let plan = tpl::switch_plan(&self.layer, list, tpl_id, &self.tasks[list], &Value::Null);
        self.touch("lists", list, plan["patch"].clone());
        for m in a(&plan["moves"]).to_vec() {
            self.touch("tasks", s(&m["id"]), json!({"status": m["status"]}));
        }
    }

    pub fn save_sphere(&mut self, id: Option<&str>, fields: Value) -> String {
        if let Some(cal) = id.and_then(sputnik_core::sharedcore::cal_of_sphere) {
            let cal = cal.to_string();
            self.shared_patch(&cal, sputnik_core::sharedcore::SPHERE_KEY, &fields);
            return sputnik_core::sharedcore::sphere_id(&cal);
        }
        let sid = self.stage_sphere(id, fields);
        self.save_layer();
        sid
    }

    // Batch creation writes the sphere and all its list settings in one layer snapshot.
    fn stage_sphere(&mut self, id: Option<&str>, fields: Value) -> String {
        let sid = id.map(String::from).unwrap_or_else(|| {
            let mut n = now_ms() as i64;
            loop {
                let candidate = format!("sp-{n}");
                if self.layer["spheres"][&candidate].is_null() { break candidate; }
                n += 1;
            }
        });
        let mut f = fields;
        if id.is_none() {
            let order = self.spheres().iter().filter_map(|x| n(&x["order"])).filter(|x| *x < 1000.0).fold(0.0, f64::max) + 1.0;
            f["order"] = num(order);
        }
        lay::touch(&mut self.layer, "spheres", &sid, &f, now_ms());
        sid
    }

    /// Архив сфер и списков (п.41): только отметка в слое, задачи в Google остаются.
    pub fn set_archived(&mut self, kind: &str, id: &str, on: bool) {
        let sec = if kind == "sphere" { "spheres" } else { "lists" };
        let patch = if on { json!({"archived": true, "archivedAt": now_ms()}) } else { json!({"archived": null, "archivedAt": null}) };
        self.touch(sec, id, patch);
    }

    pub fn delete_sphere(&mut self, id: &str) {
        if let Some(cal) = sputnik_core::sharedcore::cal_of_sphere(id) {
            let cal = cal.to_string();
            self.shared_remove_sphere(&cal);
            return;
        }
        self.touch("spheres", id, json!({"removed": true}));
        let ids: Vec<String> = self.lists.iter().map(|l| text(&l["id"])).filter(|l| self.ll(l)["sphere"] == id).collect();
        for l in ids {
            self.touch("lists", &l, json!({"sphere": null}));
        }
    }

    // ---------- задачи ----------

    fn tmp_id(&mut self) -> String {
        if self.native { return team::uid(); }
        self.seq += 1;
        format!("tmp-{}-{}", now_ms() as i64, self.seq)
    }

    fn patch_local(&mut self, list: &str, id: &str, body: &Value) {
        if let Some(t) = self.tasks_mut(list).iter_mut().find(|t| t["id"] == id) {
            for (k, v) in o(body) {
                if v.is_null() {
                    t.as_object_mut().unwrap().shift_remove(k);
                } else {
                    t[k.as_str()] = v.clone();
                }
            }
        }
    }

    pub(crate) fn send(&mut self, list: &str, id: &str, body: Value) {
        self.patch_local(list, id, &body);
        self.outbox.add(json!({"op": "patch", "list": list, "id": id, "body": body}));
        self.after_outbox();
    }

    fn waiting_for_review(&mut self, list: &str, task: &Value) -> bool {
        let meta = self.lt(s(&task["id"]));
        if !meta["pipeReviews"].is_array() { return false; }
        let shape = self.board(list);
        let stage = self.col_of(task, a(&shape["cols"]));
        if sputnik_core::production::review(meta, list, &stage, &meta["stageLog"])["action"] != "request" {
            return false;
        }
        self.react("O_O");
        self.say(t!("Этап на ревью у смотрителя"));
        true
    }

    pub fn toggle_done(&mut self, list: &str, t: &Value) {
        if self.waiting_for_review(list, t) { return; }
        self.apply_done(list, t);
    }

    fn apply_done(&mut self, list: &str, t: &Value) {
        if !Self::is_done(t) && self.blocked(list,s(&t["id"])) {self.react(">_<");self.say(t!("Сначала завершите зависимости"));return;}
        let done = !Self::is_done(t);
        if !done {
            self.unroll(list, t);
        }
        let body = if done { json!({"status": "completed", "completed": iso_now()}) } else { json!({"status": "needsAction", "completed": null}) };
        if self.board(list)["view"]=="pipe"{
            let id=s(&t["id"]);
            let mut active=t.clone();
            active["status"]=json!("needsAction");
            let stage=if done{"done".into()}else{self.col_of(&active,a(&self.board(list)["cols"]))};
            let log=sputnik_core::stagelog::push(&self.lt(id)["stageLog"],&stage,now_ms());
            self.set_task(id,json!({"stageLog":log}));
        }
        self.send(list, s(&t["id"]), body);
        self.react(if done { "*w*" } else { "^_O" });
        if done {
            if let Some(tm) = self.lt(s(&t["id"]))["timer"].as_object() {
                let _ = tm;
                let p = sputnik_core::small::stop_patch(self.lt(s(&t["id"])), now_ms());
                self.touch("tasks", s(&t["id"]), p);
            }
            if !self.lt(s(&t["id"]))["repeat"].is_null() {
                self.roll_repeats(false);
            }
        }
    }

    /// Выполнить с «Отменить» на плашке.
    pub fn done_undo(&mut self, list: &str, t: &Value) {
        if !Self::is_done(t) && self.blocked(list,s(&t["id"])) {self.react(">_<");self.say(t!("Сначала завершите зависимости"));return;}
        let was = Self::is_done(t);
        if self.waiting_for_review(list, t) { return; }
        self.apply_done(list, t);
        if !was {
            let (l, id) = (list.to_string(), text(&t["id"]));
            self.say_act(t!("Готово · «{}»", s(&t["title"])), t!("Отменить"), Some(Box::new(move |a: &mut App| {
                if let Some(x) = a.task(&l, &id).cloned() {
                    a.toggle_done(&l, &x);
                }
            })));
        }
    }

    /// Перенос по колонкам: «готово» — выполнить, из «готово» — вернуть.
    pub fn set_stage(&mut self, list: &str, t: &Value, col: &str) {
        if self.waiting_for_review(list, t) { return; }
        self.apply_stage(list, t, col);
    }

    fn apply_stage(&mut self, list: &str, t: &Value, col: &str) {
        let id = text(&t["id"]);
        if self.blocked(list,&id) {
            let shape=self.board(list);
            let cols=a(&shape["cols"]);
            let order=|stage:&str|cols.iter().position(|c|c["id"]==stage);
            if order(col)>order(&self.col_of(t,cols)){self.react(">_<");self.say(t!("Сначала завершите зависимости"));return}
        }
        if col == "done" {
            if !Self::is_done(t) {
                self.apply_done(list, t);
            }
            return;
        }
        if Self::is_done(t) {
            self.apply_done(list, t);
        }
        if !Self::is_done(t) && self.col_of(t, a(&self.board(list)["cols"])) != col {
            self.react("B)");
        }
        let mut stage_at = o(&self.lt(&id)["stageAt"]).clone();
        stage_at.insert(col.into(), num(now_ms()));
        stage_at.shift_remove("t");
        let log = sputnik_core::stagelog::push(&self.lt(&id)["stageLog"], col, now_ms());
        let mut patch = json!({"status": col, "stageAt": stage_at, "stageLog": log});
        if id.starts_with("tmp-") || list.starts_with("sh:") {
            let from = self.col_of(t, a(&self.board(list)["cols"]));
            if list.starts_with("sh:") && from != col {
                let me = self.shared.me.clone();
                let sp = sputnik_core::sharedcore::stage_pass(self.lt(&id), &from, col, &me, Some(now_ms()));
                extend(patch.as_object_mut().unwrap(), o(&sp));
            }
        }
        self.touch("tasks", &id, patch);
    }

    /// Переставить подзадачу id на место before (пусто — в конец), порядок пишется в слой.
    pub fn move_subtask(&mut self, list: &str, parent: &str, id: &str, before: &str) {
        let mut ids: Vec<String> = self.subtasks(list, parent).iter().map(|x| text(&x["id"])).collect();
        let Some(i) = ids.iter().position(|x| x == id) else { return };
        let it = ids.remove(i);
        let at = ids.iter().position(|x| x == before).unwrap_or(ids.len());
        ids.insert(at, it);
        self.set_order(&ids);
    }

    /// Порядок карточек в колонке канбана: всем id по очереди пишется ord 0,1,2…
    pub fn set_order(&mut self, ids: &[String]) {
        for (i, id) in ids.iter().enumerate() {
            self.touch("tasks", id, json!({"ord": i as i64}));
        }
    }

    pub fn set_due(&mut self, list: &str, t: &Value, day: Option<&str>) {
        if day.is_none() { self.set_task(s(&t["id"]), json!({"slot":null})); }
        let due = day.filter(|d| !d.is_empty()).and_then(ymd_to_due);
        self.send(list, s(&t["id"]), json!({ "due": due }));
    }

    /// Редактирование срока. Не меняет план или рабочие сессии.
    pub fn schedule(&mut self, list: &str, t: &Value, day: &str, slot: Value) {
        if day10(&t["due"]) != day {
            self.set_due(list, t, Some(day));
        }
        let point = slot["s"].as_str().map(|st| json!({"s":st,"e":st}));
        self.set_task(s(&t["id"]), json!({ "slot": point }));
    }

    pub fn rename(&mut self, list: &str, t: &Value, title: &str) {
        self.send(list, s(&t["id"]), json!({ "title": title }));
    }
    pub fn set_notes(&mut self, list: &str, t: &Value, notes: &str) {
        self.send(list, s(&t["id"]), json!({ "notes": notes }));
    }
    pub fn set_priority(&mut self, id: &str, p: Option<i64>) {
        self.touch("tasks", id, json!({ "priority": p }));
    }

    fn remove_quiet(&mut self, list: &str, t: &Value) {
        let id = text(&t["id"]);
        self.tasks_mut(list).retain(|x| x["id"] != id.as_str());
        self.touch("tasks", &id, json!({"gone": true}));
        if id.starts_with("tmp-") {
            self.outbox.drop_tmp(&id);
        } else {
            self.outbox.add(json!({"op": "delete", "list": list, "id": id}));
        }
        self.after_outbox();
    }

    /// Удалить с «Отменить» (6 с): отмена создаёт задачу заново с теми же полями.
    pub fn remove(&mut self, list: &str, t: &Value) {
        let mut keep = self.lt(s(&t["id"])).clone();
        if let Some(m) = keep.as_object_mut() {
            m.shift_remove("t");
        }
        self.remove_quiet(list, t);
        let (l, x) = (list.to_string(), t.clone());
        self.say_act(t!("Задача удалена"), t!("Отменить"), Some(Box::new(move |a: &mut App| {
            a.add_task(&l, s(&x["title"]), Some(&day10(&x["due"])), keep, None, s(&x["notes"]));
        })));
    }

    /// Удалить подзадачу; отмена возвращает её под того же родителя.
    pub fn remove_subtask(&mut self, list: &str, parent: &str, task: &Value) {
        let title = text(&task["title"]);
        let done = Self::is_done(task);
        self.remove_quiet(list, task);
        let (list, parent) = (list.to_string(), parent.to_string());
        self.say_act(t!("Подзадача удалена"), t!("Отменить"), Some(Box::new(move |app: &mut App| {
            let id = app.add_subtask(&list, &parent, &title);
            if done {
                if let Some(task) = app.task(&list, &id).cloned() { app.toggle_done(&list, &task); }
            }
        })));
    }

    /// Новая задача: сразу в памяти с временным id, в Google — из очереди.
    pub fn add_task(&mut self, list: &str, title: &str, due: Option<&str>, layer_patch: Value, col: Option<&str>, notes: &str) -> Value {
        let task = self.queue_task(list,title,due,layer_patch,col,notes);
        self.after_outbox();
        task
    }

    /// Keep the temporary ID until any task links are written, even in synchronous demo mode.
    fn queue_task(&mut self, list: &str, title: &str, due: Option<&str>, layer_patch: Value, col: Option<&str>, notes: &str) -> Value {
        let tmp = self.tmp_id();
        let mut body = json!({ "title": title });
        if let Some(d) = due.filter(|d| !d.is_empty()) {
            body["due"] = json!(ymd_to_due(d));
        }
        if !notes.is_empty() {
            body["notes"] = json!(notes);
        }
        let mut t = json!({ "id": tmp, "status": "needsAction" });
        extend(t.as_object_mut().unwrap(), o(&body));
        self.tasks_mut(list).insert(0, t.clone());
        let mut patch = layer_patch;
        if !patch.is_object() {
            patch = json!({});
        }
        if let Some(st) = patch["slot"]["s"].as_str() { patch["slot"]["e"] = json!(st); }
        if s(&self.board(list)["view"]) == "stickers" {
            if a(&patch["labels"]).is_empty() && !s(&patch["topic"]).is_empty() {
                let topics = sputnik_core::stickers::topics_of(self.ll(list));
                if let Some(topic) = a(&topics).iter().find(|topic| topic["id"] == patch["topic"]) {
                    if let Some(label) = a(&self.board(list)["labels"]).iter().find(|label| label["name"] == topic["name"]) {
                        patch["labels"] = json!([label["id"]]);
                    }
                }
            }
            patch.as_object_mut().unwrap().remove("topic");
        }
        if let Some(c) = col.filter(|c| *c != "done") {
            patch["status"] = json!(c);
        }
        let shape=self.board(list);
        if shape["view"]=="pipe"{
            let first=patch["status"].as_str().unwrap_or_else(||s(&shape["cols"][0]["id"]));
            patch["stageLog"]=sputnik_core::stagelog::push(&Value::Null,first,now_ms());
        }
        if list.starts_with("sh:") && patch["who"].is_null() && !self.shared.me.is_empty() {
            patch["who"] = json!(self.shared.me);
        }
        if !o(&patch).is_empty() {
            self.touch("tasks", &tmp, patch);
        }
        self.outbox.add(json!({"op": "create", "list": list, "tmp": tmp, "body": body}));
        t
    }

    /// Умная строка: «купить молоко завтра 17:00 @дом !!» → задача в угаданный (или данный) список.
    pub fn add_line(&mut self, text_: &str, list: Option<&str>, no_date_today: bool) -> Option<(String, String)> {
        let td = hb::now().date();
        let p = route::parse_line(text_, td, &json!({}));
        let title = text(&p["title"]);
        if title.trim().is_empty() {
            return None;
        }
        let ls = self.space_boards();
        let dest = match list {
            Some(l) => Some(l.to_string()),
            None => route::route(text_, &ls, &self.layer, &self.tasks, None, now_ms()).first().map(|r| text(&r["listId"]))
                .or_else(|| ls.first().map(|l| text(&l["id"]))),
        }?;
        let x = today::quick_task(&p, &ymd(td), &dest, no_date_today);
        let mut patch = if x["layer"].is_object() { x["layer"].clone() } else { json!({}) };
        if !x["slot"].is_null() {
            patch["slot"] = x["slot"].clone();
        }
        if patch["remind"].is_null() && (!p["day"].is_null() || no_date_today) {
            let r = rem::default_rule(self.settings());
            if !r.is_null() {
                patch["remind"] = r;
            }
        }
        let due = x["due"].as_str();
        self.add_task(&dest, &title, due, patch, None, "");
        Some((dest, title))
    }

    // ---------- Telegram ----------

    pub fn bot_key(&self) -> String {
        s(&self.layer["settings"]["tgbot"]["key"]).to_string()
    }

    /// Пункты напоминаний — для бота и уведомлений.
    pub fn remind_items(&self) -> Vec<Value> {
        let hour = self.layer["settings"]["remindHour"]["v"].as_str().map(String::from);
        rem::set_default_time(hour.as_deref());
        // свои напоминания событий + дни рождения без них (контакты Google) — по умолчанию из настроек
        let today = today_ymd();
        let evs = rem::with_bday_defaults(&self.calendar_events().map(|e| sputnik_core::planning::next_birthday(e, &today)).collect::<Vec<_>>(), &self.layer["settings"]);
        let ls = self.board_lists();
        let hl = self.habit_list().unwrap_or(Value::Null);
        let mut items = rem::collect(&ls, &self.tasks, &self.layer["tasks"], &hl, &[], &evs);
        items.extend(rem::habit_items(&self.habits(), self.habit_log(), None));
        items.extend(rem::assigned_items(&ls, &self.tasks, &self.layer["tasks"], None));
        items
    }

    /// Уведомления, пока приложение открыто: окно привычки; задачи — если бот не привязан или не напоминает.
    pub fn tick_notify(&mut self) {
        if self.flags.need_login { return; }
        let windows = self.layer["settings"]["notify"]["v"] != false;
        let td = today_ymd();
        let sent: Vec<Value> = self.shown.iter().map(|x| json!(x)).collect();
        let hs = self.habits();
        let due: Vec<Value> = rem::habit_win_due(&hs, self.habit_log(), &sent, None).into_iter().cloned().collect();
        for h in due {
            self.shown.push(format!("{}|{td}", text(&h["id"])));
            self.push_alert(format!("habit:{}|{td}", s(&h["id"])), "", "", &t!("Привычка · {}", text(&h["name"])), t!("Ещё не отмечено сегодня"));
            if windows { crate::notify::show(&t!("Привычка · {}", text(&h["name"])), t!("Ещё не отмечено сегодня")); }
        }
        // Лента всегда получает напоминание; Windows не дублирует активный Telegram-бот.
        let system_reminders = windows && (self.bot_key().is_empty() || self.layer["settings"]["tgRemind"]["v"] == false);
        let now = now_ms();
        for it in self.remind_items() {
            let key = text(&it["key"]);
            let Some(at) = rem::parse_any(s(&it["fireAt"])).map(|d| d.timestamp_millis() as f64) else { continue };
            if self.shown.contains(&key) || at > now || now - at > 300_000.0 {
                continue;
            }
            self.shown.push(key);
            let body = format!("{}{}", s(&it["title"]), it["list"].as_str().map(|l| format!(" · {l}")).unwrap_or_default());
            self.push_alert(format!("reminder:{}", s(&it["key"])), s(&it["listId"]), s(&it["id"]), t!("Спутник · напоминание"), &body);
            if system_reminders { crate::notify::show(t!("Спутник · напоминание"), &body); }
        }
    }

    /// Задача общей сферы — моя или ничья.
    pub fn mine(&self, t: &Value) -> bool {
        let w = &self.lt(s(&t["id"]))["who"];
        !t_(w) || *w == self.shared.me.as_str()
    }
}

fn t_(v: &Value) -> bool {
    sputnik_core::j::t(v)
}
