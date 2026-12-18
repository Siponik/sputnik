//! Native placement picker, production controls and summaries.
use super::*;
use crate::state::now_ms;
use sputnik_core::{dates, production as rules, stagelog};

#[derive(Default)]
pub struct Panel {
    tab: String,
    board: String,
    item: String,
    query: String,
    selected: Vec<String>,
    message: String,
    deadline_undo: Vec<(String, String, String, String)>,
}

fn entry(
    id: &str,
    title: impl Into<String>,
    hint: impl Into<String>,
    on: bool,
) -> crate::FlowOption {
    crate::FlowOption {
        id: ss(id),
        label: ss(title),
        hint: ss(hint),
        on,
        ..Default::default()
    }
}

pub fn connections(app: &App, source: &str, task: &Value) -> Vec<Opt> {
    if !App::top(task) {
        return vec![];
    }
    let id = s(&task["id"]);
    let shape = app.board(source);
    let mut boards = vec![app.list_name(source)];
    for list in app.browsable_lists() {
        let dest = s(&list["id"]);
        if dest != source
            && app.compatible(dest, source)
            && app.projects_task(dest, source, task, &shape)
        {
            boards.push(text(&list["title"]));
        }
    }
    let mut rows = vec![Opt {
        id: ss("boards"),
        label: ss(t!("Показать на досках")),
        hint: ss(boards.join(" · ")),
        ..Default::default()
    }];
    for (field, label) in [
        ("group", t!("Связанные задачи")),
        ("needs", t!("Зависит от")),
    ] {
        let (done, total) = app.related_counts(source, id, field);
        let hint = if total == 0 {
            t!("＋ Добавить").to_string()
        } else if field == "group" {
            t!("Готово {} из {}", done, total)
        } else if done == total {
            t!("Все выполнены").to_string()
        } else {
            t!("Осталось {}", total - done)
        };
        rows.push(Opt {
            id: ss(field),
            label: ss(label),
            hint: ss(hint),
            on: field == "needs" && done < total,
            ..Default::default()
        });
    }
    rows
}

pub fn badge(app: &App, source: &str, task: &Value) -> Option<String> {
    let id = s(&task["id"]);
    let meta = app.lt(id);
    for (field, icon) in [("needs", "!"), ("group", "Σ")] {
        if a(&meta[field]).is_empty() {
            continue;
        }
        let (done, total) = app.related_counts(source, id, field);
        if total > 0 && (field == "group" || done < total) {
            return Some(format!("{icon} {done}/{total}"));
        }
    }
    let track = if task["_source"].is_string() && board::view_of(app, source) == "pipe" {
        Some(source)
    } else {
        app.browsable_lists().map(|l| s(&l["id"])).find(|target| {
            *target != source
                && (meta["placements"][*target]["pin"] == true
                    || app.ll(target)["flow"]["sources"][source] == true)
                && app.compatible(source, target)
                && board::view_of(app, target) == "pipe"
                && app.projects_task(target, source, task, &app.board(source))
        })
    };
    if let Some(track) = track {
        let shape = app.board(track);
        let cols = a(&shape["cols"]);
        let i = app.stage_index(track, source, task, cols);
        if let Some(c) = cols.get(i) {
            return Some(format!(
                "↗ {} · {}/{}",
                s(&c["name"]),
                i,
                cols.len().saturating_sub(1)
            ));
        }
    }
    task["_source"]
        .is_string()
        .then(|| format!("↗ {}", app.list_name(source)))
}

fn context(app: &App, board: &str, id: &str) -> Option<(String, String, Value, usize)> {
    let source = app.list_of_task(id).filter(|v| app.compatible(board, v))?;
    let task = app.task(&source, id)?;
    let track = app.track(board, &source);
    let shape = app.board(&track);
    let i = app.stage_index(&track, &source, task, a(&shape["cols"]));
    Some((source, track, shape, i))
}

pub fn render(app: &App, u: &mut Ui, g: &S, board: &str, tasks: &[Value]) {
    let cfg = &app.ll(board)["flow"];
    let filters = vec![
        entry("area", t!("Метка или проект"), text(&cfg["area"]), false),
        entry("process", t!("Название процесса"), text(&cfg["process"]), false),
        entry("person", t!("Исполнитель"), text(&cfg["person"]), false),
        entry("hideDone", t!("Скрывать завершённые"), "", cfg["hideDone"] == true),
        entry("mine", t!("Только моя работа"), "", cfg["mine"] == true),
    ];
    g.set_source_filter_count(filters.iter().filter(|row| row.on || !row.hint.is_empty()).count() as i32);
    g.set_source_filters(model(filters));
    g.set_flow_limit(rules::threshold(cfg, "") as i32);
    let panel = &u.flow;
    if panel.board != board
        || (!panel.item.is_empty() && context(app, board, &panel.item).is_none())
    {
        u.flow = Panel::default();
        g.set_flow_tab(ss(""));
        return;
    }
    render_panel(app, u, g, board, tasks, panel);
}

// Настройки могут быть открыты из бокового меню для другого списка.
pub(super) fn render_settings(app: &App, u: &Ui, g: &S, draft: &super::listset::Draft) {
    let board = &draft.id;
    let panel = &draft.panel;
    let tasks = if panel.tab == "stats" {
        app.tasks_of(board).iter().filter(|task| App::top(task)).cloned()
            .chain(app.linked(board)).collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    render_panel(app, u, g, board, &tasks, panel);
}

fn render_panel(app: &App, u: &Ui, g: &S, board: &str, tasks: &[Value], panel: &Panel) {
    let cfg = &app.ll(board)["flow"];
    let tab = panel.tab.as_str();
    g.set_flow_tab(ss(tab));
    if tab.is_empty() {
        return;
    }
    let id = panel.item.as_str();
    let meta = app.lt(id);
    g.set_flow_item(ss(id));
    g.set_can_undo_due(!panel.deadline_undo.is_empty());
    g.set_flow_selected(panel.selected.len() as i32);
    let mut rows = vec![];
    let mut caption = String::new();
    let mut title = app.list_name(board);
    if let Some((source, track, shape, i)) = context(app, board, id) {
        title = text(&app.task(&source, id).unwrap()["title"]);
        let cols = a(&shape["cols"]);
        let current = cols.get(i).map(|c| s(&c["id"])).unwrap_or("");
        caption = format!("{} · {}", app.list_name(&source), app.list_name(&track));
        match tab {
            "boards" | "pipe-new" => {
                let task = app.task(&source, id).unwrap();
                for list in app.browsable_lists() {
                    let dest = s(&list["id"]);
                    if dest == source || !app.compatible(dest, &source) {
                        continue;
                    }
                    let pipe = app.board(dest)["view"] == "pipe";
                    if tab == "pipe-new" {
                        if pipe {
                            rows.push(entry(
                                dest,
                                s(&list["title"]),
                                s(&app.board(dest)["name"]),
                                false,
                            ));
                        }
                        continue;
                    }
                    // Old projections remain detachable. New processes use task links.
                    if pipe && !app.projects_task(dest, &source, task, &app.board(&source)) {
                        continue;
                    }
                    let mut row = entry(
                        dest,
                        s(&list["title"]),
                        s(&app.board(dest)["name"]),
                        app.projects_task(dest, &source, task, &app.board(&source)),
                    );
                    row.manual = app.ll(dest)["flow"]["sources"][&source] == true
                        && meta["placements"][dest]["pin"].is_boolean();
                    rows.push(row);
                }
                caption = if tab == "pipe-new" {
                    t!("Введите название в строке нужного конвейера. Новая задача сразу появится в нём и здесь.").into()
                } else {
                    t!(
                        "Выберите, где ещё показать задачу. Оригинал останется в списке «{}».",
                        app.list_name(&source)
                    )
                };
            }
            "details" => {
                rows.push(entry(
                    "project",
                    t!("Категория"),
                    s(&meta["project"]),
                    false,
                ));
                rows.push(entry(
                    "folder",
                    t!("Папка или ссылка"),
                    s(&meta["folder"]),
                    false,
                ));
                rows.push(entry(
                    "strict",
                    t!("Блокировать до завершения зависимостей"),
                    "",
                    meta["strict"] == true,
                ));
                if !meta["flowAuto"].is_null() {
                    rows.push(entry(
                        "history",
                        t!("Последний автопереход"),
                        s(&meta["flowAuto"]["name"]),
                        false,
                    ));
                }
                for version in a(&meta["versions"]).iter().rev() {
                    rows.push(entry(
                        "history",
                        t!("Предыдущая ссылка"),
                        s(&version["path"]),
                        false,
                    ));
                }
                for change in a(&meta["flowHistory"]).iter().rev() {
                    rows.push(entry(
                        "history",
                        app.list_name(s(&change["target"])),
                        s(&change["name"]),
                        false,
                    ));
                }
                for (idx, c) in cols.iter().enumerate() {
                    let stage = s(&c["id"]);
                    rows.push(entry(
                        &format!("plan/{stage}"),
                        format!("{} · {}", t!("План"), s(&c["name"])),
                        s(&meta["plan"][stage]),
                        idx == i,
                    ));
                }
            }
            "quality" => {
                caption = cols.get(i).map(|v| text(&v["name"])).unwrap_or_default();
                for (idx, c) in a(&meta["quality"][current]).iter().enumerate() {
                    rows.push(entry(
                        &idx.to_string(),
                        s(&c["title"]),
                        "",
                        c["done"] == true,
                    ));
                }
            }
            "group" | "needs" => {}
            _ => {}
        }
    }
    match tab {
        "attach" | "sources" | "group" | "needs" | "pipes" => {
            let query = panel.query.trim().to_lowercase();
            for list in app.browsable_lists() {
                let src = s(&list["id"]);
                if !app.compatible(board, src) || (src == board && id.is_empty()) {
                    continue;
                }
                let name = s(&list["title"]);
                let shape = app.board(src);
                if tab == "pipes" && (src == board || shape["view"] != "pipe") {
                    continue;
                }
                if tab == "sources" {
                    rows.push(entry(
                        src,
                        name,
                        s(&shape["name"]),
                        cfg["sources"][src] == true,
                    ));
                    continue;
                }
                for task in app.tasks_of(src).iter().filter(|v| App::top(v)) {
                    let key = s(&task["id"]);
                    let label = s(&task["title"]);
                    if key == id
                        || (!query.is_empty()
                            && !format!("{name} {label}").to_lowercase().contains(&query))
                    {
                        continue;
                    }
                    let selected = if tab == "attach" {
                        app.projects_task(board, src, task, &shape)
                    } else {
                        a(&meta[if tab == "pipes" { "group" } else { tab }])
                            .iter()
                            .any(|v| v == key)
                    };
                    if tab == "attach"
                        && board::view_of(app, board) == "pipe"
                        && shape["view"] != "pipe"
                        && !selected
                    {
                        continue;
                    }
                    let prefix = if App::is_done(task) { "✓ " } else { "" };
                    let mut hint = format!("{name} · {}", s(&shape["name"]));
                    if tab == "pipes" {
                        let stages = a(&shape["cols"]);
                        if let Some(stage) = stages.get(app.stage_index(src, src, task, stages)) {
                            hint = format!("{name} · {}", s(&stage["name"]));
                        }
                    }
                    if tab == "attach"
                        && cfg["sources"][src] == true
                        && !app.lt(key)["placements"][board]["pin"].is_boolean()
                    {
                        hint.push_str(" · AUTO");
                    }
                    let mut row = entry(key, format!("{prefix}{label}"), hint, selected);
                    row.manual = tab == "attach"
                        && cfg["sources"][src] == true
                        && app.lt(key)["placements"][board]["pin"].is_boolean();
                    rows.push(row);
                }
            }
            if tab != "attach" {
                rows.sort_by_key(|r| !r.on);
            }
            caption = if tab == "pipes" {
                t!("Выберите задачи из конвейеров этой сферы. Открепление сохраняет задачу и её этап.").into()
            } else if tab == "sources" {
                t!("Новые задачи этих списков попадут сюда автоматически. Ручной выбор важнее фильтров.").into()
            } else if tab == "attach" {
                t!("Задачи из других списков этой сферы. Открепление сохраняет оригинал.").into()
            } else {
                if tab == "group" {
                    t!("Свяжите отдельные задачи, чтобы видеть общий прогресс. Для показа этой карточки в другом списке выберите «На доску».").into()
                } else {
                    t!("Выберите связанные задачи. Циклические связи запрещены.").into()
                }
            };
        }
        "rules" => {
            rows.push(entry("limit", t!("Порог задержки в днях"), rules::threshold(cfg, "").to_string(), false));
            if board::view_of(app, board) == "pipe" {
                rows.push(entry(
                    "auto",
                    t!("Перемещать на канбане по этапам"),
                    t!("Старт → первая, работа → вторая, финал → предпоследняя колонка"),
                    cfg["auto"] == true,
                ));
                for (key, label) in [
                    ("start", t!("Колонка старта")),
                    ("doing", t!("Колонка работы")),
                    ("end", t!("Колонка финала")),
                ] {
                    rows.push(entry(key, label, s(&cfg[key]), false));
                }
            }
            for c in a(&app.board(board)["cols"]) {
                let k = s(&c["id"]);
                rows.push(entry(
                    &format!("days/{k}"),
                    format!("{} · {}", t!("Порог"), s(&c["name"])),
                    rules::threshold(cfg, k).to_string(),
                    false,
                ));
            }
            caption =
                t!("Укажите порог задержки в днях для списка и отдельных этапов.")
                    .into();
        }
        "batch" => {
            for task in tasks
                .iter()
                .filter(|v| !App::is_done(v) && board::board_filter_matches(app, v, u))
            {
                let k = text(&task["id"]);
                rows.push(entry(
                    &k,
                    s(&task["title"]),
                    [text(&app.lt(&k)["project"]), day10(&task["due"])]
                        .into_iter()
                        .filter(|x| !x.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                    panel.selected.contains(&k),
                ));
            }
        }
        "stats" => {
            let mut groups = std::collections::BTreeMap::<String, Vec<&Value>>::new();
            for task in tasks {
                let src = task["_source"].as_str().unwrap_or(board);
                let track = if board == src {
                    board.into()
                } else {
                    app.track(board, src)
                };
                let l = app.lt(s(&task["id"]));
                groups
                    .entry(track.clone())
                    .or_default()
                    .push(if src == track {
                        &l["stageLog"]
                    } else {
                        &l["placements"][&track]["stageLog"]
                    });
            }
            for (track, logs) in groups {
                let shape = app.board(&track);
                let stages = a(&shape["cols"]);
                let ids: Vec<_> = stages.iter().map(|c| text(&c["id"])).collect();
                let medians = rules::estimates(&logs, &ids);
                let mut returns = 0;
                for log in &logs {
                    for pair in a(log).windows(2) {
                        let index = |v: &Value| ids.iter().position(|k| k == s(&v["stage"]));
                        if let (Some(x), Some(y)) = (index(&pair[0]), index(&pair[1])) {
                            if x > y {
                                returns += 1;
                            }
                        }
                    }
                }
                rows.push(entry(
                    "history",
                    app.list_name(&track),
                    t!("Задач {} · возвратов {}", logs.len(), returns),
                    true,
                ));
                for (i, c) in stages
                    .iter()
                    .enumerate()
                    .take(stages.len().saturating_sub(1))
                {
                    let days: Vec<_> = logs
                        .iter()
                        .flat_map(|l| stagelog::spans(l, now_ms()))
                        .filter(|v| v["stage"] == c["id"] && v["cur"] == false)
                        .filter_map(|v| v["days"].as_i64())
                        .collect();
                    let avg = if days.is_empty() {
                        "—".to_string()
                    } else {
                        format!("{:.1}", days.iter().sum::<i64>() as f64 / days.len() as f64)
                    };
                    let remaining = medians[i..stages.len() - 1]
                        .iter()
                        .copied()
                        .sum::<Option<f64>>()
                        .map(|v| format!("{:.1}", v))
                        .unwrap_or_else(|| "—".into());
                    rows.push(entry(
                        "history",
                        s(&c["name"]),
                        t!("Среднее {} дн · до финала ≈ {} дн", avg, remaining),
                        false,
                    ));
                }
            }
            caption=t!("Прогноз от начала этапа по медиане минимум трёх завершённых переходов на каждом этапе.").into();
        }
        _ => {}
    }
    g.set_flow_heading(ss(title));
    g.set_flow_caption(ss(if panel.message.is_empty() {
        caption
    } else {
        panel.message.clone()
    }));
    g.set_flow_options(model(rows));
}

pub fn wire(g: &S) {
    g.on_track_move(|board, key, index| {
        act(|app, u| {
            let Some((list, id)) = &u.task else { return };
            if index >= 0
                && app
                    .task_tracks(list, id)
                    .iter()
                    .any(|(b, k)| b == board.as_str() && k == key.as_str())
            {
                app.flow_move(&board, &key, index as usize, 999);
            }
        })
    });
    g.on_pipe_review(|id, stage, action, comment| act(|app, u| {
        if u.pipe_open == id.as_str() {
            app.pipe_review(&u.board, &id, &stage, &action, &comment);
        }
    }));
    g.on_pipe_check(|id, stage, index| act(|app, u| {
        if u.pipe_open != id.as_str() || index < 0 { return; }
        let Some((_, _, shape, current)) = context(app, &u.board, &id) else { return };
        if shape["cols"][current]["id"] != stage.as_str() { return; }
        let mut checks = app.lt(&id)["quality"].clone();
        let Some(item) = checks.get_mut(stage.as_str()).and_then(|v| v.get_mut(index as usize)) else { return };
        if !item.is_object() { return; }
        item["done"] = json!(item["done"] != true);
        app.set_task(&id, json!({"quality":checks}));
    }));
    g.on_flow(|command, key, value| {
        act(|app, u| {
            let cmd = command.as_str();
            let k = key.as_str();
            let v = value.trim();
            let (board, p) = if let Some(draft) = u.ls.as_mut() {
                if !matches!(cmd, "sources" | "attach" | "rules" | "stats" | "search" | "toggle" | "save" | "reset" | "close") {
                    return;
                }
                (draft.id.clone(), &mut draft.panel)
            } else {
                let board = u.task.as_ref().map(|(list, _)| list.clone())
                    .unwrap_or_else(|| u.board.clone());
                (board, &mut u.flow)
            };
            p.message.clear();
            let id = p.item.clone();
            let mut cfg = app.ll(&board)["flow"].clone();
            if !cfg.is_object() {
                cfg = json!({});
            }
            let write_config =
                |app: &mut App, data: Value| app.set_list_field(&board, json!({"flow":data}));
            match cmd {
                "close" => *p = Panel::default(),
                "details" | "boards" | "pipes" | "pipe-new" | "attach" | "sources" | "batch"
                | "rules" | "stats" | "group" | "needs" | "quality" => {
                    let item = if matches!(
                        cmd,
                        "boards" | "pipes" | "pipe-new" | "details" | "group" | "needs" | "quality"
                    ) {
                        k.to_string()
                    } else {
                        String::new()
                    };
                    *p = Panel {
                        tab: cmd.into(),
                        board: board.clone(),
                        item,
                        ..Default::default()
                    };
                }
                "create-linked" if p.tab == "pipe-new" => {
                    if v.is_empty() {
                        p.message = t!("Введите название задачи").into();
                        return;
                    }
                    if app.create_pipeline_task(&board, &id, k, v) {
                        *p = Panel::default();
                        app.say(t!("Создана и прикреплена задача «{}»", v));
                    } else {
                        p.message = t!("Конвейер недоступен").into();
                    }
                }
                "search" => p.query = v.into(),
                "open" => {
                    if let Some(source) = app.list_of_task(k).filter(|l| app.compatible(&board, l))
                    {
                        u.task = Some((source, k.into()));
                        u.saved.clear();
                        *p = Panel::default();
                    }
                }
                "jump" => {
                    if let Some(source) = app.list_of_task(k).filter(|l| app.compatible(&board, l))
                    {
                        u.board = source;
                        u.board_sel = k.into();
                        u.pipe_open = k.into();
                        *p = Panel::default();
                    }
                }
                "filter" => {
                    match k {
                        "hideDone" | "mine" => cfg[k] = json!(cfg[k] != true),
                        "person" | "area" | "process" => cfg[k] = json!(v),
                        _ => return,
                    }
                    write_config(app, cfg);
                }
                "save" if p.tab == "rules" => {
                    if k == "auto" {
                        cfg[k] = json!(cfg[k] != true);
                    } else if k == "limit" || k.starts_with("days/") {
                        let Ok(num) = v.parse::<i64>() else {
                            p.message = t!("Введите число от 1 до 365").into();
                            return;
                        };
                        if !(1..=365).contains(&num) {
                            p.message = t!("Введите число от 1 до 365").into();
                            return;
                        }
                        if let Some(stage) = k.strip_prefix("days/") {
                            cfg["days"][stage] = json!(num);
                        } else {
                            cfg[k] = json!(num);
                        }
                    } else if matches!(k, "start" | "doing" | "end")
                    {
                        cfg[k] = json!(v);
                    }
                    write_config(app, cfg);
                }
                "save" if p.tab == "details" => {
                    if let Some(stage) = k.strip_prefix("plan/") {
                        if !v.is_empty() && dates::parse_ymd(v).is_none() {
                            p.message = t!("Дата в формате ГГГГ-ММ-ДД").into();
                            return;
                        }
                        let mut plan = o(&app.lt(&id)["plan"]).clone();
                        plan.insert(stage.into(), json!(v));
                        app.set_task(&id, json!({"plan":plan}));
                    } else if k == "strict" {
                        app.set_task(&id, json!({"strict":app.lt(&id)["strict"]!=true}));
                    } else if k == "project" {
                        app.set_task(&id, json!({"project":v}));
                    } else if k == "folder" {
                        let mut versions = a(&app.lt(&id)["versions"]).to_vec();
                        let old = text(&app.lt(&id)["folder"]);
                        if old != v && !old.is_empty() {
                            versions.push(json!({"at":now_ms(),"path":old}));
                        }
                        app.set_task(&id, json!({"folder":v,"versions":versions}));
                    }
                }
                "folder" => {
                    let path = s(&app.lt(&id)["folder"]);
                    let local = std::path::Path::new(path);
                    if path.starts_with("https://")
                        || (local.is_absolute()
                            && !path.starts_with("\\\\")
                            && !path.starts_with("//")
                            && local.is_dir())
                    {
                        if open::that(path).is_err() {
                            p.message = t!("Не удалось открыть ссылку").into();
                        }
                    } else {
                        p.message = t!("Укажите ссылку HTTPS или локальную папку").into();
                    }
                }
                "toggle" if p.tab == "sources" => {
                    if k != board && app.compatible(&board, k) {
                        cfg["sources"][k] = json!(cfg["sources"][k] != true);
                        write_config(app, cfg);
                    }
                }
                "toggle" | "reset" if matches!(p.tab.as_str(), "boards" | "attach") => {
                    let (board, k) = if p.tab == "boards" {
                        (k.to_string(), id.as_str())
                    } else {
                        (board, k)
                    };
                    let Some(src) = app
                        .list_of_task(k)
                        .filter(|s| *s != board && app.compatible(&board, s))
                    else {
                        return;
                    };
                    let Some(t) = app.task(&src, k) else { return };
                    let active = app.projects_task(&board, &src, t, &app.board(&src));
                    if cmd == "reset" {
                        app.placement(&board, k, json!({"pin":null}));
                        return;
                    }
                    let mut patch = if active && app.ll(&board)["flow"]["sources"][&src] != true {
                        json!({"pin":null})
                    } else {
                        json!({"pin":!active})
                    };
                    if !active
                        && board::view_of(app, &board) == "pipe"
                        && board::view_of(app, &src) != "pipe"
                        && app.lt(k)["placements"][&board]["stageLog"].is_null()
                    {
                        if let Some(first) = a(&app.board(&board)["cols"]).first() {
                            patch["stageLog"] =
                                stagelog::push(&Value::Null, s(&first["id"]), now_ms());
                        }
                    }
                    app.placement(&board, k, patch);
                    p.message = if active {
                        t!(
                            "Откреплено от списка «{}». Оригинал сохранён.",
                            app.list_name(&board)
                        )
                    } else {
                        t!("Задача прикреплена к списку «{}».", app.list_name(&board))
                    };
                }
                "toggle" if matches!(p.tab.as_str(), "pipes" | "group" | "needs") => {
                    if p.tab == "needs" && (k.starts_with("tmp-") || id.starts_with("tmp-")) {
                        p.message = t!("Сначала дождитесь синхронизации задачи").into();
                        return;
                    }
                    if !app
                        .list_of_task(k)
                        .is_some_and(|l| app.compatible(&board, &l))
                    {
                        return;
                    }
                    if p.tab == "pipes"
                        && !app.list_of_task(k).is_some_and(|src| {
                            src != board
                                && app.board(&src)["view"] == "pipe"
                                && app.task(&src, k).is_some_and(App::top)
                        })
                    {
                        return;
                    }
                    let field = if p.tab == "pipes" {
                        "group"
                    } else {
                        p.tab.as_str()
                    };
                    let mut rel = a(&app.lt(&id)[field]).to_vec();
                    if rel.iter().any(|v| v == k) {
                        rel.retain(|v| v != k);
                    } else if rules::cycle(&app.layer["tasks"], &id, k) {
                        p.message = t!("Эта связь создаёт цикл").into();
                        return;
                    } else {
                        rel.push(json!(k));
                    }
                    if p.tab == "pipes" {
                        p.message = if rel.iter().any(|v| v == k) {
                            t!("Задача прикреплена. Её этапами можно управлять из карточки.").into()
                        } else {
                            t!("Связь снята. Задача осталась в конвейере.").into()
                        };
                    }
                    app.set_task(&id, json!({(field):rel}));
                }
                "toggle" if p.tab == "batch" => {
                    if p.selected.iter().any(|s| s == k) {
                        p.selected.retain(|s| s != k);
                    } else {
                        p.selected.push(k.into());
                    }
                }
                "undo-due" if p.tab == "batch" => {
                    let mut skipped = 0;
                    let mut restored = 0;
                    for (src, id, old, expected) in std::mem::take(&mut p.deadline_undo) {
                        let Some(task) = app.task(&src, &id).cloned().filter(|t| {
                            App::top(t)
                                && !App::is_done(t)
                                && day10(&t["due"]) == expected
                                && app.compatible(&board, &src)
                        }) else {
                            skipped += 1;
                            continue;
                        };
                        app.set_due(&src, &task, Some(&old));
                        restored += 1;
                    }
                    p.message = t!(
                        "Восстановлено сроков: {}. Пропущено: {}.",
                        restored,
                        skipped
                    );
                }
                "batch-set" => {
                    if k == "due" && (v.len() != 10 || dates::parse_ymd(v).is_none()) {
                        p.message = t!("Дата в формате ГГГГ-ММ-ДД").into();
                        return;
                    }
                    let mut deadlines = Vec::new();
                    let visible = app.linked(&board);
                    let mut count = 0;
                    for task in std::mem::take(&mut p.selected) {
                        if app.task(&board, &task).is_none()
                            && !visible.iter().any(|t| t["id"] == task)
                        {
                            continue;
                        }
                        if k == "due" {
                            let Some(src) = app.list_of_task(&task) else {
                                continue;
                            };
                            let Some(t) = app
                                .task(&src, &task)
                                .cloned()
                                .filter(|t| App::top(t) && !App::is_done(t))
                            else {
                                continue;
                            };
                            let old = day10(&t["due"]);
                            if old == v || task.starts_with("tmp-") {
                                continue;
                            }
                            app.set_due(&src, &t, Some(v));
                            deadlines.push((src, task, old, v.to_string()));
                        } else if k == "category" {
                            app.set_task(&task, json!({"project":v}));
                        } else if k == "priority" {
                            app.set_priority(&task, Some(1));
                        } else if let Some((src, track, shape, i)) = context(app, &board, &task) {
                            if i + 2 >= a(&shape["cols"]).len() || app.blocked(&src, &task) {
                                continue;
                            }
                            let _ = track;
                            app.flow_move(&board, &task, i + 1, 999);
                        }
                        count += 1;
                    }
                    if k == "due" {
                        if !deadlines.is_empty() {
                            p.deadline_undo = deadlines;
                        }
                        p.message = t!(
                            "Срок изменён у {} задач. Отмена доступна до закрытия окна.",
                            count
                        );
                        return;
                    }
                    p.message = t!(
                        "Обновлено задач: {}. Финальный этап подтверждается отдельно.",
                        count
                    );
                }
                "toggle" | "quality-add" | "remove" if p.tab == "quality" => {
                    let Some((_, _, shape, i)) = context(app, &board, &id) else {
                        return;
                    };
                    let Some(c) = a(&shape["cols"]).get(i) else {
                        return;
                    };
                    let mut checks = o(&app.lt(&id)["quality"]).clone();
                    let stage = s(&c["id"]);
                    let mut list = checks.get(stage).map(a).unwrap_or_default().to_vec();
                    if cmd == "quality-add" && !v.is_empty() {
                        list.push(json!({"title":v,"done":false}));
                    } else if let Ok(index) = k.parse::<usize>() {
                        if index < list.len() {
                            if cmd == "remove" {
                                list.remove(index);
                            } else {
                                list[index]["done"] = json!(list[index]["done"] != true);
                            }
                        }
                    }
                    checks.insert(stage.into(), json!(list));
                    app.set_task(&id, json!({"quality":checks}));
                }
                _ => {}
            }
        })
    });
}
