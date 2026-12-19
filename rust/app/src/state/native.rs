//! Present a team document through the normal board and calendar models.
//! Only a synchronous UI action sees the projection. Background jobs always
//! operate on the personal profile and its own outbox.
use super::*;
use sputnik_core::{sharedcore as sc, workspace as ws};
use std::mem::{replace, take};

impl App {
    pub fn current_doc(&self) -> &Value {
        &self.team.data()["docs"][&self.team.current]
    }

    pub fn with_board<R>(&mut self, edit: bool, action: impl FnOnce(&mut App) -> R) -> R {
        let doc = self.current_doc();
        if self.team.current.is_empty() || !doc.is_object() || self.flags.need_login {
            return action(self);
        }
        let project = self.team.current.clone();
        let role = text(&doc["people"][&self.team.email]);
        let before = ws::surface(doc);
        let mut layer = lay::empty_layer();
        extend(layer.as_object_mut().unwrap(),o(&before["layer"]));
        // Personal preferences are available to the renderer but are never exported.
        for key in ["spaces","settings"] { layer[key] = self.layer[key].clone(); }
        let mut recs = json!({});
        for list in a(&before["lists"]) {
            if let Some(key) = sc::list_key(s(&list["id"])) { recs[key] = json!({}); }
        }
        for (email, permission) in o(&doc["people"]) {
            let k = sc::member_key(email);
            recs[&k] = json!({"k":k,"f":{"email":email,"joined":true}});
            if permission == "owner" { recs[sc::SPHERE_KEY]["f"]["owner"] = json!(email); }
        }
        let mut members = shared::Shared { me:self.team.email.clone(), ..Default::default() };
        members.stores.insert(project.clone(),json!({"cal":project,"accepted":true,"role":role,"recs":recs}));
        let calendar = json!({"id":project,"summary":doc["title"],"primary":true,"selected":true,
            "accessRole":if ws::can_edit(&role) {"owner"} else {"reader"}});
        let personal_space = take(&mut self.active_space);
        let lists = replace(&mut self.lists,a(&before["lists"]).to_vec());
        let tasks = replace(&mut self.tasks,before["tasks"].clone());
        let calendars = replace(&mut self.calendars,vec![calendar]);
        let events = replace(&mut self.events,a(&before["events"]).to_vec());
        let layer = replace(&mut self.layer,layer);
        let outbox = replace(&mut self.outbox,sync::Outbox::new(vec![]));
        let shared = replace(&mut self.shared,members);
        let inbox = take(&mut self.inbox_st);
        self.native = true;
        let result = action(self);
        self.native = false;
        self.shared = shared;
        self.inbox_st = inbox;
        self.outbox = outbox;
        self.active_space = personal_space;
        self.calendars = calendars;
        let edited = replace(&mut self.layer,layer);
        let new_lists = replace(&mut self.lists,lists);
        let new_tasks = replace(&mut self.tasks,tasks);
        let new_events = replace(&mut self.events,events);
        if edit && !self.flags.need_login {
            let after = json!({"lists":new_lists,"tasks":new_tasks,"events":new_events,"layer":ws::board_layer(&edited)});
            if after != before {
                if !ws::can_edit(&role) {
                    self.say(t!("Только просмотр. Обратись к владельцу за правом редактирования"));
                } else if let Err(message) = self.save_surface(&project,after) {
                    self.say(message);
                }
            }
        }
        result
    }

    pub fn native_list(&mut self, title:&str, fields:Value) -> String {
        let id = sc::list_id(&team::uid());
        self.lists.push(json!({"id":id,"title":title}));
        self.tasks[&id] = json!([]);
        self.touch("lists",&id,fields);
        id
    }
}
