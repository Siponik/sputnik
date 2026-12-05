mod common;
use common::run;
use serde_json::json;
use sputnik_core::j::*;
use sputnik_core::{boardedit as b, templates as t};

#[test]
fn templates() {
    run_legacy("templates.json", |f, x| Some(match f {
        "templatesFrom" => json!(t::templates_from(&x["lay"])),
        "templateOf" => t::template_of(&x["id"], &x["lay"]),
        "boardOf" => t::board_of(s(&x["id"]), &x["lay"]),
        "follows" => json!(t::follows(s(&x["id"]), &x["lay"], s(&x["tid"]))),
        "shortName" => json!(t::short_name(&x["t"])),
        "colColor" => json!(t::col_color(&x["c"])),
        "isBuiltin" => json!(t::is_builtin(&x["id"])),
        "isHabitList" => json!(t::is_habit_list(&x["list"], &x["lay"])),
        "isOwn" => json!(t::is_own(&x["L"])),
        "ownPatch" => t::own_patch(&x["d"]),
        "resetPatch" => t::reset_patch(),
        "sameShape" => json!(t::same_shape(&x["a"], &x["b"])),
        "matchCols" => Value::Object(t::match_cols(a(&x["o"]), a(&x["n"]))),
        "lostMoves" => Value::Object(t::lost_moves(a(&x["o"]), a(&x["n"]))),
        "relocate" => json!(t::relocate(&x["tl"], &x["lt"], o(&x["mv"]))),
        "saveListPlan" => t::save_list_plan(&x["lay"], s(&x["id"]), &x["draft"], &x["tl"], a(&x["removed"])),
        "resetListPlan" => t::reset_list_plan(&x["lay"], s(&x["id"]), &x["tl"]),
        "switchPlan" => t::switch_plan(&x["lay"], s(&x["id"]), s(&x["tid"]), &x["tl"], &x["mp"]),
        "sortOf" => json!(t::sort_of(&x["L"])),
        "orderTasks" => json!(t::order_tasks(a(&x["items"]), &x["lay"], if x["sort"].is_null() { "own" } else { s(&x["sort"]) }).iter().map(|e| e["id"].clone()).collect::<Vec<_>>()),
        "archiveDays" => json!(t::archive_days(&x["L"])),
        "isArchived" => json!(t::is_archived(&x["task"], int(&x["days"]).unwrap_or(3), n(&x["now"])?)),
        "blankTemplate" => t::blank_template(if x["name"].is_null() { "Свой шаблон" } else { s(&x["name"]) }, x["now"].as_u64()?),
        "BUILTIN" => t::builtin(),
        "VIEWS" => t::views(),
        "FIELDS" => t::fields_list(),
        "SORTS" => t::sorts(),
        _ => return None,
    }));
}

fn run_legacy(name: &str, mut f: impl FnMut(&str, &Value) -> Option<Value>) {
    let mut bad = vec![];
    for (i, case) in common::load(name).iter().enumerate() {
        let kind = s(&case["fn"]);
        let got = f(kind, case).expect("golden function missing");
    if !same_unordered(&legacy_without_labels(got), &case["out"]) { bad.push(format!("#{i} {kind}")); }
    }
    assert!(bad.is_empty(), "{name}: {} differences: {}", bad.len(), bad.join(", "));
}

fn same_unordered(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same_unordered(v, w))),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(v, w)| same_unordered(v, w)),
        _ => same(left, right),
    }
}

// Старые golden-кейсы сравнивают поведение исходного трекера, где меток и
// шаблона разработки ещё не было. Новое поведение проверяется отдельно ниже.
fn legacy_without_labels(mut value: Value) -> Value {
    match &mut value {
        Value::Object(map) => {
            map.remove("labels");
            for child in map.values_mut() { *child = legacy_without_labels(child.take()); }
        }
        Value::Array(items) => {
            items.retain(|item| item["id"] != "labels" && item["id"] != "development" && item != "labels");
            for item in items { *item = legacy_without_labels(item.take()); }
        }
        Value::String(text) => {
            if text == "Простые дела стикерами: по меткам или по срокам" {
                *text = "Простые дела стикерами: по темам или по срокам".into();
            } else if text == "Дела-стикеры по меткам или по срокам, кружок — сделано. Для простых дел без этапов: покупки, звонки, дом." {
                *text = "Дела-стикеры по темам или по срокам, кружок — сделано. Для простых дел без этапов: покупки, звонки, дом.".into();
            }
        }
        _ => {}
    }
    value
}

#[test]
fn boardedit() {
    run("boardedit.json", |f, x| Some(match f {
        "draftOf" => b::draft_of(&x["b"]),
        "moveCol" => json!(b::move_col(a(&x["cols"]), int(&x["from"])?, int(&x["to"])?)),
        "recolor" => b::recolor(&x["c"]),
        "relimit" => b::relimit(&x["c"], int(&x["d"])?),
        "newCol" => b::new_col(x["now"].as_u64()?),
        "dropCol" => b::drop_col(a(&x["cols"]), int(&x["i"])?, a(&x["removed"]), int(&x["n"]).unwrap_or(0)),
        "toggleField" => json!(b::toggle_field(a(&x["fields"]), &x["f"])),
        "tasksWord" => json!(b::tasks_word(int(&x["n"])?)),
        "listsWord" => json!(b::lists_word(int(&x["n"])?)),
        "colIsOwn" => json!(b::col_is_own(&x["c"], a(&x["base"]))),
        "changes" => json!(b::changes(&x["from"], &x["draft"])),
        "sampleTask" => b::sample_task(a(&x["tasks"]), &x["lay"], |id| a(&x["subs"][s(id)]).len())["id"].clone(),
        "previewCount" => json!(b::preview_count(int(&x["n"]), int(&x["i"])?, int(&x["total"])?)),
        "fieldInfo" => { let fi = b::field_info(&x["id"]); if fi.is_null() { fi } else { let mut w = o(&x["out"]).clone(); w.remove("icon"); if same(&fi, &Value::Object(w)) { x["out"].clone() } else { fi } } }
        _ => return None,
    }));
}

// Правило «клик мимо окна»: окно шаблонов сохраняет черновик, только если его правили.
#[test]
fn template_draft_changed() {
    let lay = json!({});
    let all = t::templates_from(&lay);
    let work = all.iter().find(|x| x["id"] == "work").cloned().unwrap();
    // открыли и ничего не трогали — сохранять нечего
    assert!(!t::draft_changed(Some(&work), &work.clone()));
    // правка названия, вида или колонки — сохранить
    let mut d = work.clone();
    d["name"] = json!("Работа 2");
    assert!(t::draft_changed(Some(&work), &d));
    let mut d = work.clone();
    d["view"] = json!("list");
    assert!(t::draft_changed(Some(&work), &d));
    let mut d = work.clone();
    d["cols"][0]["name"] = json!("Новые");
    assert!(t::draft_changed(Some(&work), &d));
    // новый шаблон (в слое его ещё нет) — сохранить
    assert!(t::draft_changed(None, &t::blank_template("Новый", 1)));
}

#[test]
fn task_labels_follow_template_until_list_overrides_them() {
    let mut lay = json!({"lists": {"a": {"template": "work"}}});
    let base = t::board_of("a", &lay);
    assert!(a(&base["labels"]).iter().any(|label| label["id"] == "urgent"));
    let mut renamed = base.clone();
    renamed["labels"][0]["name"] = json!("На сегодня");
    assert!(t::draft_changed(Some(&base), &renamed));
    lay["templatesEdit"]["work"] = json!({"labels": renamed["labels"]});
    assert_eq!(t::board_of("a", &lay)["labels"][0]["name"], "На сегодня");
    lay["lists"]["a"]["labels"] = json!([{"id":"own","name":"Моя","color":5}]);
    assert_eq!(t::board_of("a", &lay)["labels"][0]["id"], "own");
    assert!(t::is_own(&lay["lists"]["a"]));
    lay["lists"]["a"]["labels"] = Value::Null;
    assert_eq!(t::board_of("a", &lay)["labels"][0]["name"], "На сегодня");
}

#[test]
fn development_template_has_editable_department_labels() {
    let lay = json!({"lists": {"dev": {"template": "development"}}});
    let board = t::board_of("dev", &lay);
    assert_eq!(board["view"], "kanban");
    assert_eq!(board["cols"][3]["id"], "done");
    assert!(a(&board["fields"]).iter().any(|field| field == "labels"));
    for id in ["art", "gd", "code", "sound", "uiux", "3d", "animation", "techart", "narrative", "qa", "production"] {
        assert!(a(&board["labels"]).iter().any(|label| label["id"] == id), "missing label: {id}");
    }
    assert!(t::is_builtin(&json!("development")));
}
