use super::*;
use crate::data::api;
use sputnik_core::space_templates::List;

type Rows = Vec<(Value, Value)>;

fn personal(
    lists: Vec<List>,
    mut create: impl FnMut(&str) -> Result<Value, String>,
    mut rollback: impl FnMut(&str) -> bool,
) -> Result<Rows, String> {
    let mut created: Rows = Vec::new();
    for list in lists {
        match create(&list.title) {
            Ok(row) if !s(&row["id"]).is_empty() => created.push((row, list.settings)),
            result => {
                let mut left = vec![list.title];
                for (row, _) in created.iter().rev() {
                    if !rollback(s(&row["id"])) {
                        left.push(text(&row["title"]));
                    }
                }
                // A failed POST may have reached Google even if we received no ID.
                return Err(t!(
                    "Проверь списки в Google Tasks перед повтором: {}. {}",
                    left.join(", "),
                    result.err().unwrap_or_default()
                ));
            }
        }
    }
    Ok(created)
}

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
        // Serialize with refresh, so no intermediate lists are published to the UI.
        self.shared_job(Box::new(move |sh| {
            let result = if demo {
                let seed = now_ms();
                let mut n = 0;
                personal(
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
                personal(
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

#[test]
fn failed_batch_rolls_back_only_returned_ids_and_reports_leftovers() {
    let mut removed = vec![];
    let mut count = 0;
    let err = personal(
        sputnik_core::space_templates::plan(1).unwrap().selected(),
        |title| {
            count += 1;
            if count == 3 {
                Err("offline".into())
            } else {
                Ok(json!({"id":count.to_string(),"title":title}))
            }
        },
        |id| {
            removed.push(id.to_owned());
            id != "2"
        },
    )
    .unwrap_err();
    assert_eq!(removed, ["2", "1"]);
    assert_eq!(count, 3);
    assert!(err.contains("3D") && err.contains("offline"));
}
