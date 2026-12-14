//! Демо без Google (SPUTNIK_DEMO=1): примерные списки, задачи, события и привычки, сеть выключена.
//! Нужно, чтобы посмотреть и проверить окно, не входя в аккаунт; ничего не пишется на диск.
use super::{today_ymd, App};
use serde_json::{json, Value};
use sputnik_core::dates::{add_days, parse_ymd, ymd};

pub fn on() -> bool {
    std::env::var("SPUTNIK_DEMO").is_ok_and(|v| v == "1")
}

fn day(k: i64) -> String {
    ymd(add_days(parse_ymd(&today_ymd()).unwrap(), k))
}
fn due(k: i64) -> String {
    format!("{}T00:00:00.000Z", day(k))
}

fn task(id: &str, title: &str, k: Option<i64>, done: bool) -> Value {
    let mut t = json!({"id": id, "title": title, "status": if done { "completed" } else { "needsAction" }, "position": id, "notes": ""});
    if let Some(k) = k {
        t["due"] = json!(due(k));
    }
    if done {
        t["completed"] = json!(format!("{}T10:00:00.000Z", day(0)));
    }
    t
}

fn ev(id: &str, title: &str, k: i64, s: &str, e: &str) -> Value {
    json!({"id": id, "calId": "primary", "summary": title, "status": "confirmed",
        "start": {"dateTime": format!("{}T{s}:00+03:00", day(k))}, "end": {"dateTime": format!("{}T{e}:00+03:00", day(k))}})
}

pub fn fill(app: &mut App) {
    app.flags.need_login = false;
    app.flags.demo = true;
    app.lists = vec![
        json!({"id": "work", "title": "Работа"}),
        json!({"id": "icons", "title": "Иконки для клиента"}),
        json!({"id": "home", "title": "Дела по дому"}),
        json!({"id": "study", "title": "Учёба Blender"}),
        json!({"id": "hab", "title": "Привычки"}),
    ];
    app.tasks = json!({
        "work": [task("w1", "Созвон с заказчиком про сроки", Some(0), false), task("w2", "Отправить смету", Some(-1), false),
                 task("w3", "Подготовить портфолио", Some(2), false), task("w4", "Ответить на письма", Some(0), true),
                 task("w5", "Обновить договор", None, false)],
        "icons": [task("i1", "Иконка «Сундук»", Some(1), false), task("i2", "Иконка «Меч»", Some(3), false),
                  task("i3", "Иконка «Зелье»", None, false), task("i4", "Иконка «Щит»", None, false), task("i5", "Иконка «Карта»", Some(-2), true)],
        "home": [task("h1", "Купить корм коту", Some(0), false), task("h4", "Сдать показания счётчиков", Some(0), false), task("h5", "Пропс «Бочка»", Some(-2), false), task("h2", "Позвонить в управляющую", Some(1), false),
                 task("h3", "Записаться к врачу", Some(5), false), task("h4", "Оплатить интернет", Some(0), false)],
        "study": [task("s1", "Урок 12: скульптинг", Some(0), false), task("s2", "Урок 13: ретопология", Some(4), false)],
        "hab": [task("hb1", "Вода", None, false), task("hb2", "Зарядка", None, false), task("hb3", "Чтение", None, false), task("hb4", "Работа", None, false)],
    });
    app.tasks["work"][2]["notes"] = json!("## Что собрать\n- **3 лучших** рендера\n- [ ] описание к каждому\n- [x] обложка\n\nСсылки: _Behance_ и `artstation`\n> не больше 10 работ");
    app.tasks["work"].as_array_mut().unwrap().push(json!({"id": "w1a", "title": "Список вопросов", "parent": "w1", "status": "needsAction", "position": "1"}));
    for (l, id, title, k) in [("work", "wa1", "Иконки v1", -4), ("home", "ha1", "Вынести коробки", -4), ("icons", "ia1", "Ретопология меча", -5), ("study", "sa1", "Урок 11: сетка", -6), ("work", "wa2", "Квитанция за газ", -21)] {
        let mut t = task(id, title, Some(k - 1), true);
        t["completed"] = json!(format!("{}T10:00:00.000Z", day(k)));
        app.tasks[l].as_array_mut().unwrap().push(t);
    }
    app.calendars = vec![json!({"id": "primary", "summary": "Основной", "primary": true, "accessRole": "owner", "selected": true, "backgroundColor": "#6FA2F2"})];
    app.events = vec![ev("e1", "Планёрка", 0, "10:00", "10:30"), ev("e2", "Обед с Олей", 1, "13:00", "14:00"), ev("e3", "Ревью ассетов", 2, "16:00", "17:30"),
        ev("e4", "Тренировка", 3, "19:00", "20:00"), ev("e5", "Созвон «Таверна»", 0, "11:15", "12:30"),
        json!({"id": "bd1", "calId": "primary", "summary": "Аня · 30 лет", "status": "confirmed", "eventType": "birthday",
            "start": {"date": day(1)}, "end": {"date": day(2)}})];
    let t = 1.0;
    app.layer["spheres"] = json!({"sp1": {"name": "Работа", "color": "clay", "icon": "case", "order": 1, "t": t}, "sp2": {"name": "Личное", "color": "personal", "icon": "home", "order": 2, "t": t}, "sp3": {"name": "Фриланс 2025", "color": "gold", "order": 3, "archived": true, "archivedAt": 1762041600000.0, "t": t}});
    app.layer["lists"] = json!({
        "work": {"template": "work", "sphere": "sp1", "t": t},
        "icons": {"template": "asset3d", "sphere": "sp1", "view": "pipe", "t": t},
        "home": {"template": "personal", "sphere": "sp2", "view": "stickers", "t": t},
        "study": {"template": "study", "sphere": "sp2", "view": "list", "t": t},
        "hab": {"template": "habits", "t": t},
    });
    app.layer["tasks"] = json!({
        "w1": {"slot": {"s": "11:00", "e": "12:00"}, "priority": 1, "status": "doing", "t": t},
        "w2": {"status": "doing", "t": t},
        "w3": {"status": "review", "t": t},
        "i1": {"status": "model", "project": "RPG-набор", "t": t},
        "i2": {"status": "sculpt", "project": "RPG-набор", "t": t, "stageLog": [{"stage": "refs", "at": super::now_ms() - 6.0 * 864e5}, {"stage": "blockout", "at": super::now_ms() - 4.0 * 864e5}, {"stage": "sculpt", "at": super::now_ms() - 2.0 * 864e5}]},
        "h1": {"topic": "buy", "t": t}, "h4": {"topic": "docs", "t": t}, "h2": {"topic": "call", "t": t}, "h3": {"topic": "health", "t": t},
        "s1": {"slot": {"s": "18:00", "e": "19:30"}, "t": t},
    });
    app.layer["habits"] = json!({
        "hb1": {"days": [0, 1, 2, 3, 4, 5, 6], "goal": {"n": 8, "unit": "стаканов"}, "icon": "💧", "color": "work", "createdAt": day(-30), "t": t},
        "hb2": {"days": [0, 1, 2, 3, 4], "part": "morning", "icon": "🏃", "color": "personal", "createdAt": day(-30), "t": t},
        "hb4": {"days": [0, 1, 2, 3, 4], "icon": "💼", "color": "gold", "createdAt": day(-30), "win": {"s": "08:00", "e": "17:00"}, "t": t},
        "hb3": {"days": [0, 1, 2, 3, 4, 5, 6], "part": "evening", "icon": "📖", "color": "study", "createdAt": day(-30), "win": {"s": "21:00", "e": "22:00"}, "t": t},
    });
    let mut log = serde_json::Map::new();
    for k in 1..12 {
        log.insert(format!("hb2|{}", day(-k)), json!({"done": true, "t": t}));
        if k % 3 != 0 {
            log.insert(format!("hb3|{}", day(-k)), json!({"done": true, "t": t}));
        }
        log.insert(format!("hb1|{}", day(-k)), json!({"n": 8, "done": true, "t": t}));
    }
    log.insert(format!("hb1|{}", day(0)), json!({"n": 3, "t": t}));
    app.layer["log"] = Value::Object(log);
    app.inbox_st = json!({"processed": [{"created": [{"listId": "work", "taskId": "w5"}], "at": format!("{}T08:00:00Z", day(0))}]});
    // заметки — только в памяти (root = None: сохранять некуда, папка не трогается)
    let ns = [("Идеи/Сундук.md", "Сундук", "Для [[Иконки RPG]]. Дерево, [[Металл]]."), ("Идеи/Меч.md", "Меч", "[[Иконки RPG]], [[Металл]], [[Ковка]]."),
        ("Иконки RPG.md", "Иконки RPG", "Набор для клиента. [[Палитра]], [[Сундук]], [[Меч]]."), ("Палитра.md", "Палитра", "Тёплые тона, акцент [[Металл]]."),
        ("Металл.md", "Металл", "Блики, [[Палитра]]."), ("Blender/Скульптинг.md", "Скульптинг", "Урок 12. [[Ретопология]] дальше."),
        ("Blender/Ретопология.md", "Ретопология", "После [[Скульптинг]]."), ("Входящие.md", "Входящие", "Разобрать.")];
    app.notes.root = None;
    let mut all: Vec<(String, String, String)> = ns.iter().map(|(p, t, b)| (p.to_string(), t.to_string(), b.to_string())).collect();
    // папки по сферам (как в макете G_NotesGraph): у каждой — хаб и заметки вокруг него
    let packs: [(&str, &str, &[&str]); 6] = [
        ("3D", "Пайплайн ассета", &["Запекание нормалей", "UV без растяжений", "Умные маски Substance", "Щит паладина", "Кейдж", "Низкий полигонаж", "Текстурный атлас", "Ретушь альбедо"]),
        ("DND", "Кампания «Пепельный берег»", &["Город Вельск", "НПС: Мира Тёрн", "Фракция Пепла", "Карта побережья", "Сессия 12", "Сессия 13", "Таверна «Якорь»", "Культ Прилива", "Маяк"]),
        ("Работа", "Клиенты", &["Студия «Север»", "Смета шаблон", "Договор", "Созвоны"]),
        ("Учёба", "Курс: текстуры", &["Урок 1: материалы", "Урок 2: шум", "Урок 3: износ", "Домашка"]),
        ("Личное", "Планы на год", &["Книги", "Спорт"]),
        ("00 Входящие", "Разобрать потом", &["Ссылка на референсы"]),
    ];
    for (f, hub, kids) in packs {
        let body = kids.iter().map(|k| format!("[[{k}]]")).collect::<Vec<_>>().join(", ");
        all.push((format!("{f}/{hub}.md"), hub.to_string(), format!("---\ntags: [{}]\n---\n# {hub}\n\n1. Начало: {body}.\n2. Дальше — по шагам.", f.to_lowercase())));
        for (i, k) in kids.iter().enumerate() {
            let next = kids[(i + 1) % kids.len()];
            all.push((format!("{f}/{k}.md"), k.to_string(), format!("# {k}\n\nСм. [[{hub}]] и [[{next}]].")));
        }
    }
    let extra = [("3D/Запекание нормалей.md", " Потом [[Курс: текстуры]]. #baking #substance"), ("Учёба/Курс: текстуры.md", " Пример — [[Щит паладина]]."), ("3D/Щит паладина.md", "\n\n- [ ] Перепечь щит с новым кейджем\n- [ ] Проверить фаски на ободе\n\n> [!quote] Заметка\n> Щит — главный ассет недели.\n\n| Карта | Размер | Готово |\n|---|---|---|\n| Нормали | 4K | да |\n| AO | 2K | нет |"), ("DND/Город Вельск.md", " Там живёт [[НПС: Мира Тёрн]]. Склад [[Контрабанда]].")];
    for (p, add) in extra {
        if let Some(x) = all.iter_mut().find(|x| x.0 == p) {
            x.2.push_str(add);
        }
    }
    // A standalone example, isolated from the signed-in profile.
    app.lists.extend([
        json!({"id":"game","title":"Демо · Разработка"}),
        json!({"id":"art","title":"Арт"}),
        json!({"id":"code","title":"Код"}),
        json!({"id":"ui","title":"Интерфейс"}),
    ]);
    app.layer["lists"]["game"]=json!({"template":"development","sphere":"sp1","view":"kanban","t":t});
    for (id,template) in [("art","asset3d"),("code","flow-code"),("ui","flow-ui")] {
        app.layer["lists"][id]=json!({"template":template,"sphere":"sp1","view":"pipe","t":t});
    }
    let mut launch=task("launch","Проверить сборку локации «Шахта»",Some(2),false);
    launch["notes"]=json!("## Цель\nОткрыть шахту после улучшения кирки.\n\n- [x] Согласовать стоимость входа\n- [ ] Проверить добычу после перезапуска\n\nОписание и критерии — [[Баланс шахты]].");
    let mut check=task("verify","Проверить сохранение прогресса",None,false);
    let mut ready=task("balance","Согласовать баланс",None,true);
    for sub in [&mut check,&mut ready]{sub["parent"]=json!("launch");}
    app.tasks["game"]=json!([launch,ready,check,task("access","Получить доступ к тестовой сборке",Some(1),false)]);
    let now=super::now_ms();
    app.layer["tasks"]["launch"]=json!({
        "t":now,"status":"doing","priority":1,"pin":true,"project":"Шахта","who":"lena@example.invalid","watcher":"ilya@example.invalid",
        "labels":["3d","code","qa"],"slot":{"s":"14:00","e":"15:30"},"repeat":{"every":"week"},
        "remind":[{"kind":"lead","min":60},{"kind":"lead","min":15}],
        "group":["entrance","ore","counter","cart"],"needs":["access"],"strict":false,
        "stageLog":[{"stage":"inbox","at":now-4.0*864e5},{"stage":"doing","at":now-2.0*864e5}],
        "folder":"https://example.org/mine","plan":{"doing":day(1),"review":day(2)},
        "quality":{"doing":[{"title":"Сохранения совместимы","done":true},{"title":"Баланс проверен","done":false}]}
    });
    app.tasks["art"]=json!([task("entrance","Вход в шахту",Some(1),false),task("cart","Вагонетка",Some(2),false)]);
    app.tasks["code"]=json!([task("ore","Добыча руды",Some(1),false)]);
    app.tasks["ui"]=json!([task("counter","Счётчик руды",Some(0),true)]);
    for (id,stage,who) in [("entrance","uv","lena"),("ore","flow-code-1","ilya"),("counter","done","anya"),("cart","textures","lena")] {
        app.layer["tasks"][id]=json!({"status":stage,"who":format!("{who}@example.invalid"),"project":"Шахта","t":now,
            "stageLog":[{"stage":stage,"at":now-864e5}]});
    }
    all.push(("Баланс шахты.md".into(),"Баланс шахты".into(),"# Баланс шахты\nВход стоит 100 монет. За один цикл добывается 5 единиц руды.".into()));
    app.notes.notes = all.iter().map(|(p, t, b)| {
        let pr = crate::notes::parse(b);
        crate::notes::Note { path: p.clone(), title: t.clone(), body: b.clone(), links: pr.links, tags: pr.tags, props: crate::notes::frontmatter(b), mtime: 0 }
    }).collect();
    app.notes.relayout();
    // для проверки правки на настоящих файлах: SPUTNIK_NOTES=папка
    if let Ok(dir) = std::env::var("SPUTNIK_NOTES") {
        app.notes.root = Some(dir.into());
        app.notes.rescan();
    }
}
