//! Board-local placements are task metadata. A projection never enters the Google queue.
use super::{now_ms, App};
use sputnik_core::{j::*, production as rules, stagelog, t, templates};

impl App {
    pub fn compatible(&self, board: &str, source: &str) -> bool {
        if board == source {
            return true;
        }
        if board.starts_with("sh:") != source.starts_with("sh:") {
            return false;
        }
        let (Some(b), Some(l)) = (self.list(board), self.list(source)) else {
            return false;
        };
        if !self.native && board.starts_with("sh:")
            && (b["shared"].as_str().is_none() || b["shared"] != l["shared"])
        {
            return false;
        }
        for id in [board, source] {
            if self.ll(id)["hidden"] == true
                || self.ll(id)["gone"] == true
                || sputnik_core::spheres::list_archived(id, &self.layer)
            {
                return false;
            }
        }
        let sphere = self.list_sphere(b);
        sphere == self.list_sphere(l) && (self.native || !board.starts_with("sh:") || sphere.is_some())
    }

    pub fn projects_task(&self, board: &str, source: &str, task: &Value, shape: &Value) -> bool {
        let meta = self.lt(s(&task["id"]));
        let cfg = &self.ll(board)["flow"];
        if cfg["hideDone"] == true
            && Self::is_done(task)
            && !meta["placements"][board]["pin"].is_boolean()
        {
            return false;
        }
        let labels: Vec<_> = a(&shape["labels"])
            .iter()
            .filter(|x| a(&meta["labels"]).contains(&x["id"]))
            .map(|x| text(&x["name"]))
            .collect();
        rules::visible(
            cfg,
            source,
            board,
            meta,
            &labels,
            s(&shape["name"]),
            &self.shared.me,
        )
    }

    pub fn linked(&self, board: &str) -> Vec<Value> {
        let mut rows = Vec::new();
        let days = templates::archive_days(self.ll(board));
        let now = now_ms();
        for l in self.browsable_lists() {
            let src = s(&l["id"]);
            if board == src || !self.compatible(board, src) {
                continue;
            }
            let shape = self.board(src);
            for task in self.tasks_of(src) {
                if !Self::top(task)
                    || templates::is_archived(task, days, now)
                    || !self.projects_task(board, src, task, &shape)
                {
                    continue;
                }
                let mut row = task.clone();
                row["_source"] = json!(src);
                rows.push(row);
            }
        }
        rows
    }

    pub fn placement(&mut self, board: &str, id: &str, patch: Value) {
        let mut places = o(&self.lt(id)["placements"]).clone();
        let mut entry = o(&self.lt(id)["placements"][board]).clone();
        extend(&mut entry, o(&patch));
        places.insert(board.into(), Value::Object(entry));
        self.set_task(id, json!({"placements":places}));
    }

    pub fn projected_columns(&self, board: &str, linked: &[Value]) -> Vec<(Value, Vec<Value>)> {
        let mut cols = self.columns(board);
        if cols.is_empty() {
            return cols;
        }
        let pipe = self.board(board)["view"] == "pipe";
        for task in linked {
            let id = s(&task["id"]);
            let source = s(&task["_source"]);
            let p = &self.lt(id)["placements"][board];
            let stage = if pipe && self.board(source)["view"] == "pipe" {
                &self.lt(id)["status"]
            } else {
                &p["status"]
            };
            let index = if Self::is_done(task) && (pipe || !stage.is_string()) {
                cols.len() - 1
            } else {
                cols.iter().position(|c| c.0["id"] == *stage).unwrap_or(0)
            };
            let pos = p["position"].as_u64().unwrap_or(u64::MAX) as usize;
            let items = &mut cols[index].1;
            items.insert(pos.min(items.len()), task.clone());
        }
        cols
    }

    pub fn related_counts(&self, board: &str, id: &str, field: &str) -> (usize, usize) {
        let mut count = 0;
        let mut done = 0;
        for other in a(&self.lt(id)[field]).iter().map(s) {
            if let Some(src) = self
                .list_of_task(other)
                .filter(|src| self.compatible(board, src))
            {
                if let Some(task) = self.task(&src, other).filter(|t| Self::top(t)) {
                    count += 1;
                    done += usize::from(Self::is_done(task));
                }
            }
        }
        (done, count)
    }
    pub fn blocked(&self, list: &str, id: &str) -> bool {
        let (done, total) = self.related_counts(list, id, "needs");
        done < total && self.lt(id)["strict"] == true
    }

    /// The original pipeline owns production progress on mirrored rows.
    pub fn track(&self, board: &str, source: &str) -> String {
        if source != board && self.board(source)["view"] == "pipe" {
            source.into()
        } else {
            board.into()
        }
    }
    pub fn stage_index(&self, board: &str, source: &str, task: &Value, cols: &[Value]) -> usize {
        let meta = self.lt(s(&task["id"]));
        let stage = if source == board {
            &meta["status"]
        } else {
            &meta["placements"][board]["status"]
        };
        if Self::is_done(task) {
            cols.len().saturating_sub(1)
        } else {
            cols.iter().position(|c| c["id"] == *stage).unwrap_or(0)
        }
    }

    /// A track is always a separate task owned by a pipeline.
    pub fn task_tracks(&self, list: &str, id: &str) -> Vec<(String, String)> {
        let mut seen = std::collections::HashSet::new();
        a(&self.lt(id)["group"])
            .iter()
            .map(s)
            .filter_map(|key| {
                if key == id || !seen.insert(key) {
                    return None;
                }
                let src = self.list_of_task(key)?;
                if !self.compatible(list, &src) || self.board(&src)["view"] != "pipe" {
                    return None;
                }
                self.task(&src, key).filter(|t| Self::top(t))?;
                Some((src, key.into()))
            })
            .collect()
    }

    pub fn create_pipeline_task(&mut self, list: &str, id: &str, dest: &str, title: &str) -> bool {
        let title = title.trim();
        if title.is_empty()
            || list == dest
            || !self.compatible(list, dest)
            || !self.task(list, id).is_some_and(Self::top)
            || self.board(dest)["view"] != "pipe"
        {
            return false;
        }
        let created = self.queue_task(dest, title, None, json!({}), None, "");
        let mut group = a(&self.lt(id)["group"]).to_vec();
        group.push(created["id"].clone());
        self.set_task(id, json!({"group":group}));
        self.after_outbox();
        true
    }

    pub fn flow_move(&mut self, board: &str, id: &str, index: usize, pos: usize) {
        self.flow_transition(board, id, index, pos, false);
    }

    pub fn pipe_review(&mut self, board: &str, id: &str, expected: &str, action: &str, comment: &str) {
        let Some(src) = self.list_of_task(id).filter(|l| l.starts_with("sh:") && self.compatible(board,l)) else { return };
        let Some(task) = self.task(&src,id) else { return };
        let track = self.track(board,&src);
        let shape = self.board(&track);
        let cols = a(&shape["cols"]);
        let i = self.stage_index(&track,&src,task,cols);
        let Some(col) = cols.get(i) else { return };
        if shape["view"] != "pipe" || col["id"] != expected { return; }
        let meta = self.lt(id);
        let production = if src == track { meta } else { &meta["placements"][&track] };
        let current = rules::review(meta,&track,expected,&production["stageLog"]);
        let Some(target) = rules::review_target(meta,current,&self.shared.me,action,comment,i,cols.len()) else {
            self.say(t!("Проверьте роли, этап и комментарий"));
            return;
        };
        let mut history = a(&meta["pipeReviews"]).to_vec();
        let mut event = json!({"track":track, "action":action, "stage":cols[target]["id"],
            "name": if action == "accept" {&col["name"]} else {&cols[target]["name"]},
            "by":self.shared.me, "who":meta["who"], "watcher":meta["watcher"], "comment":comment.trim()});
        if target != i {
            self.flow_transition(board,id,target,999,true);
            let Some(task) = self.task(&src,id) else { return };
            if self.stage_index(&track,&src,task,cols) != target { return; }
        }
        // A rollback may restore the previous stage’s assignee.
        if action == "back" {
            event["who"] = self.lt(id)["who"].clone();
        }
        event["at"] = json!(now_ms());
        history.push(event);
        let last = history.len().saturating_sub(40);
        self.set_task(id,json!({"pipeReviews":&history[last..]}));
    }

    fn flow_transition(&mut self, board: &str, id: &str, index: usize, pos: usize, reviewing: bool) {
        let Some(src) = self.list_of_task(id).filter(|l| self.compatible(board, l)) else {
            return;
        };
        let Some(task) = self.task(&src, id).cloned() else {
            return;
        };
        if board != src && !self.projects_task(board, &src, &task, &self.board(&src)) {
            return;
        }
        let pipeline = self.board(board)["view"] == "pipe";
        let track = if pipeline {
            self.track(board, &src)
        } else {
            board.into()
        };
        let shape = self.board(&track);
        let cols = a(&shape["cols"]);
        let Some(col) = cols.get(index) else { return };
        let stage = s(&col["id"]);
        let old = self.stage_index(&track, &src, &task, cols);
        if pipeline && index != old && !reviewing {
            let meta = self.lt(id);
            let production = if src == track { meta } else { &meta["placements"][&track] };
            let current = rules::review(meta,&track,s(&cols[old]["id"]),&production["stageLog"]);
            if current["action"] == "request" {
                self.say(t!("Этап на ревью у смотрителя"));
                return;
            }
        }
        if index > old && self.blocked(&src, id) {
            self.say(t!("Сначала завершите зависимости"));
            return;
        }
        if track == src {
            if index != old {
                if reviewing {
                    self.apply_stage(&src, &task, stage);
                } else {
                    self.set_stage(&src, &task, stage);
                }
            }
        } else {
            let mut patch = json!({"status":stage,"position":pos});
            if index != old && pipeline {
                patch["stageLog"] = stagelog::push(
                    &self.lt(id)["placements"][board]["stageLog"],
                    stage,
                    now_ms(),
                );
            }
            self.placement(&track, id, patch);
        }
        if pipeline && index != old && self.ll(board)["flow"]["auto"] == true {
            let destination = if src != board && self.board(&src)["view"] == "kanban" {
                Some(src.clone())
            } else {
                self.browsable_lists().map(|l| text(&l["id"])).find(|b| {
                    self.compatible(&src, b)
                        && b != &src
                        && self.board(b)["view"] == "kanban"
                        && self.projects_task(b, &src, &task, &self.board(&src))
                })
            };
            if let Some(dest) = destination {
                let b = self.board(&dest);
                let choices = a(&b["cols"]);
                let key = if index == 0 {
                    "start"
                } else if index + 1 == cols.len() {
                    "end"
                } else {
                    "doing"
                };
                let desired = s(&self.ll(board)["flow"][key]);
                let fallback = if index == 0 {
                    0
                } else if index + 1 == cols.len() {
                    choices.len().saturating_sub(2)
                } else {
                    1
                };
                if let Some(c) = (if desired.is_empty() {
                    choices.get(fallback)
                } else {
                    choices
                        .iter()
                        .find(|c| s(&c["name"]).eq_ignore_ascii_case(desired) || c["id"] == desired)
                })
                .filter(|c| c["id"] != "done")
                {
                    if src == dest && !Self::is_done(&task) {
                        self.set_stage(&src, &task, s(&c["id"]));
                    } else if src != dest {
                        self.placement(&dest, id, json!({"status":c["id"]}));
                    }
                    let mut history = a(&self.lt(id)["flowHistory"]).to_vec();
                    history
                        .push(json!({"at":now_ms(),"target":dest,"name":c["name"],"stage":stage}));
                    self.set_task(id, json!({"flowHistory":history}));
                }
            }
        }
    }
}

#[test]
fn mirrored_progress_and_exclusions() {
    // Isolate app startup from real account files and other tests.
    if std::env::var_os("SPUTNIK_TEST_PROJECTIONS").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("mirrored_progress_and_exclusions")
            .env("SPUTNIK_TEST_PROJECTIONS", "1")
            .env(
                "APPDATA",
                std::env::temp_dir().join(format!("sputnik-test-{}", std::process::id())),
            )
            .env("SPUTNIK_DEMO", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let mut app = App::load();
    assert_eq!(app.task_tracks("game","launch").len(),4);
    assert_eq!(app.related_counts("game","launch","group"),(1,4));
    assert_eq!(app.subtasks("game","launch").len(),2);
    app.lists = ["main", "art", "all", "private"]
        .iter()
        .map(|id| json!({"id":id,"title":id}))
        .collect();
    app.tasks = json!({"art":[{"id":"mine","title":"Шахта"}]});
    let cols =
        json!([{"id":"model","name":"3D"},{"id":"uv","name":"UV"},{"id":"done","name":"Done"}]);
    app.layer = json!({
        "spheres":{"game":{"name":"Game"},"other":{"name":"Other"}},
        "lists":{
            "main":{"sphere":"game","cols":[{"id":"new","name":"New"},{"id":"review","name":"Review"},{"id":"done","name":"Done"}]},
            "art":{"sphere":"game","view":"pipe","cols":cols},
            "all":{"sphere":"game","view":"pipe","cols":cols,"flow":{"sources":{"art":true}}},
            "private":{"sphere":"other","flow":{"sources":{"art":true}}}
        },
        "tasks":{"mine":{"status":"uv","placements":{"main":{"pin":true,"status":"review"}}}}
    });
    let linked = app.linked("main");
    assert_eq!(linked.len(), 1);
    assert_eq!(app.projected_columns("main", &linked)[1].1[0]["id"], "mine");
    assert_eq!(app.linked("all").len(), 1);
    assert!(app.linked("private").is_empty());
    assert_eq!(app.track("all", "art"), "art");
    app.layer["tasks"]["mine"]["placements"]["main"]["status"] = json!("new");
    assert_eq!(app.projected_columns("main", &linked)[0].1.len(), 1);
    assert_eq!(
        app.projected_columns("all", &app.linked("all"))[1].1.len(),
        1
    );
    app.layer["tasks"]["mine"]["placements"]["all"] = json!({"pin":false});
    assert!(app.linked("all").is_empty());
    assert_eq!(app.tasks_of("art").len(), 1);
    assert!(app.tasks_of("main").is_empty());
    app.tasks["main"] = json!([{"id":"location","title":"Локация"}]);
    app.layer["tasks"]["location"] = json!({"group":["mine","mine"],"placements":{"all":{"pin":true,"status":"uv"},"art":{"pin":true,"status":"model"},"private":{"pin":true}}});
    app.layer["lists"]["private"]["view"] = json!("pipe");
    assert_eq!(
        app.task_tracks("main", "location"),
        vec![("art".into(), "mine".into())]
    );
    assert!(!app.create_pipeline_task("main", "location", "private", "Секрет"));
    assert!(!app.create_pipeline_task("main", "location", "art", "   "));
    app.flags.demo = true;
    app.outbox.ops.clear();
    assert!(app.create_pipeline_task("main", "location", "art", "Вагонетка"));
    let tracks = app.task_tracks("main", "location");
    assert_eq!(tracks.len(), 2);
    let key = &tracks[1].1;
    assert!(!key.starts_with("tmp-"));
    assert_eq!(app.task("art", key).unwrap()["title"], "Вагонетка");
    assert_eq!(app.tasks_of("main").len(), 1);
    assert_eq!(app.task("main", "location").unwrap()["title"], "Локация");
    assert_eq!(app.lt("location")["placements"]["all"]["status"], "uv");
}
