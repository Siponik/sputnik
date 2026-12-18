//! Navigation is independent of sharing, reminders and background sync.
use super::*;

fn default_space(key: &str) -> &'static str {
    if key
        .strip_prefix("s:")
        .and_then(sputnik_core::sharedcore::cal_of_sphere)
        .is_some()
    {
        "shared"
    } else {
        "personal"
    }
}

impl App {
    pub fn space_names(&self) -> Vec<(String, String)> {
        let mut v = vec![
            (String::new(), t!("Все пространства").to_string()),
            ("personal".into(), t!("Личное").into()),
            ("shared".into(), t!("Общие сферы").into()),
        ];
        for (id, row) in o(&self.layer["spaces"]) {
            if row["name"].is_string() && row["gone"] != true {
                v.push((id.clone(), text(&row["name"])));
            }
        }
        v
    }

    pub fn space_owner<'a>(&'a self, key: &str) -> &'a str {
        let id = s(&self.layer["spaceItems"][key]["space"]);
        if self.layer["spaces"][id]["name"].is_string() && self.layer["spaces"][id]["gone"] != true
        {
            id
        } else {
            default_space(key)
        }
    }

    pub fn in_space(&self, key: &str) -> bool {
        self.active_space.is_empty() || self.space_owner(key) == self.active_space
    }

    pub fn place_new(&mut self, key: String, owner: &str) {
        if self.layer["spaces"][owner]["name"].is_string() {
            self.touch("spaceItems", &key, json!({"space":owner}));
        }
    }

    pub fn space_note(&self, path: &str) -> bool {
        let sphere = s(&self.layer["noteLinks"][path]["sphere"]);
        if sphere.is_empty() {
            self.in_space(&format!("n:{path}"))
        } else {
            self.in_space(&format!("s:{sphere}"))
        }
    }

    pub fn space_lists(&self) -> impl Iterator<Item = &Value> {
        self.browsable_lists().filter(|l| {
            self.active_space.is_empty()
                || match self.list_sphere(l) {
                    Some(id) => self.in_space(&format!("s:{id}")),
                    None => self.in_space(&format!("l:{}", s(&l["id"]))),
                }
        })
    }

    pub fn space_boards(&self) -> Vec<Value> {
        self.space_lists()
            .filter(|l| self.ll(s(&l["id"]))["hidden"] != true)
            .cloned()
            .collect()
    }

    pub fn space_spheres(&self) -> Vec<Value> {
        self.spheres()
            .into_iter()
            .filter(|sp| self.in_space(&format!("s:{}", s(&sp["id"]))))
            .collect()
    }
}
#[test]
fn shared_and_personal_sources() {
    assert_eq!(
        default_space(&format!(
            "s:{}",
            sputnik_core::sharedcore::sphere_id("test")
        )),
        "shared"
    );
    for id in ["s:local", "l:list", "c:calendar", "s:"] {
        assert_eq!(default_space(id), "personal");
    }
}
