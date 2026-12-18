use super::*;
use crate::data::api;
use sputnik_core::space_templates::{create_personal_lists, List, Rows};

fn team(
    sh: &mut shared::Shared,
    name: &str,
    lists: Vec<List>,
) -> Result<(Option<String>, Rows), String> {
    let cal = sh
        .create_sphere(name, "clay", "star")
        .map_err(|e| e.to_string())?;
    let mut rows = vec![];
    for list in lists {
        match sh.create_list(&cal, &list.title, &list.settings) {
            Ok(row) => rows.push((row, list.settings)),
            Err(e) => {
                if sh.remove_sphere(&cal).is_err() {
                    return Err(t!(
                        "Не удалось отменить создание. Проверь календарь сферы «{}». {}",
                        name,
                        e
                    ));
                }
                return Err(e.to_string());
            }
        }
    }
    Ok((Some(sputnik_core::sharedcore::sphere_id(&cal)), rows))
}

impl App {
    pub fn create_space(
        &mut self,
        name: String,
        team_space: bool,
        lists: Vec<List>,
        finish: impl FnOnce(Result<String, String>) + Send + 'static,
    ) {
        let demo = self.flags.demo;
        let owner=self.active_space.clone();
        // Serialize with refresh, so no intermediate lists are published to the UI.
        self.shared_job(Box::new(move |sh| {
            let result = if demo {
                let seed = now_ms();
                let mut n = 0;
                create_personal_lists(
                    lists,
                    |title| {
                        n += 1;
                        Ok(json!({"title":title,"id":format!("demo-{seed}-{n}")}))
                    },
                    |_| true,
                )
                .map(|rows| (None, rows))
            } else if team_space {
                team(sh, &name, lists)
            } else {
                create_personal_lists(
                    lists,
                    |title| api::create_list(title).map_err(|e| e.to_string()),
                    api::rollback_empty_list,
                )
                .map(|rows| (None, rows))
            };
            Box::new(move |app| {
                finish(result.map(|(shared_id, rows)| {
                    let color = sph::PICKER[app.spheres().len() % sph::PICKER.len()];
                    let id = shared_id.unwrap_or_else(|| {
                        app.stage_sphere(None, json!({"name":name,"color":color}))
                    });
                    app.place_new(format!("s:{id}"),&owner);
                    for (row, mut settings) in rows {
                        settings["sphere"] = json!(id);
                        lay::touch(&mut app.layer, "lists", s(&row["id"]), &settings, now_ms());
                        app.lists.push(row);
                    }
                    app.save_layer();
                    app.save_cache();
                    id
                }));
            })
        }));
    }
}
