use super::*;
use sputnik_core::taskcodes::{self, Pending, BOOK};

impl App {
    pub fn task_code(&self, id: &str) -> &str {
        let book = if self.native {
            &self.layer["cals"][&self.team.current][BOOK]
        } else {
            &self.layer[BOOK]
        };
        taskcodes::get(book, id)
    }

    /// Обрабатываем все доски профиля, независимо от фильтров открытого окна.
    /// При первом запуске после обновления заполняем коды и для старых задач.
    pub(super) fn number_tasks(&mut self) {
        if self.native {
            return;
        }
        let mut pending = Pending::default();
        let spheres = self.spheres();
        for list in &self.lists {
            let id = s(&list["id"]);
            if self.ll(id)["gone"] == true || tpl::is_habit_list(list, &self.layer) {
                continue;
            }
            let (scope, name) = if let Some(sphere) = self.list_sphere(list) {
                let name = spheres
                    .iter()
                    .find(|row| row["id"] == sphere)
                    .map(|row| s(&row["name"]))
                    .unwrap_or_else(|| s(&self.layer["spheres"][&sphere]["name"]));
                (format!("s:{sphere}"), name)
            } else {
                let space = self.space_owner(&format!("l:{id}"));
                let name = self.layer["spaces"][space]["name"]
                    .as_str()
                    .unwrap_or("Личное");
                (format!("p:{space}"), name)
            };
            pending.board(&self.layer[BOOK], &self.tasks[id], &scope, name);
        }
        if !pending.is_empty() {
            pending.assign(&mut self.layer[BOOK], now_ms() as i64);
            self.save_layer();
        }
    }
}
