use super::*;
use sputnik_core::sharedcore;

pub fn moved(app: &mut App, old: &str, new: &str) {
    let key=format!("n:{old}");
    if old!=new && app.layer["spaceItems"][&key].is_object(){
        let owner=app.space_owner(&key).to_owned();
        if !new.is_empty(){app.place_new(format!("n:{new}"),&owner);}
        app.touch("spaceItems",&key,json!({"space":"","gone":true}));
    }
    let links = app.layer["noteLinks"][old].clone();
    if links.is_object() && links["gone"] != true && old != new {
        if !new.is_empty() {
            app.touch("noteLinks", new, links);
        }
        app.touch(
            "noteLinks",
            old,
            json!({"gone":true,"tasks":[],"sphere":""}),
        );
    }
    app.notes_sync.ids.remove(old);
}

fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() < 256
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
fn drive(id: &str) {
    if valid(id) {
        let _ = open::that(format!("https://drive.google.com/file/d/{id}/view"));
    }
}
fn team_files(app: &App, filter: &str) -> Vec<(String, String)> {
    let mut files = vec![];
    for sp in app
        .shared
        .sphere_items()
        .into_iter()
        .filter(|x| x["lost"] != true && (filter.is_empty() || x["id"] == filter))
    {
        for (k, v) in o(&sp) {
            if let Some(id) = k.strip_prefix("doc-").filter(|id| valid(id) && v == true) {
                if !app.notes_sync.ids.values().any(|local| local == id) {
                    files.push((id.into(), text(&sp["name"])));
                }
            }
        }
    }
    files
}
pub fn render(app: &App, u: &Ui, g: &S) {
    let mut options = relations::options(app, &u.note_space);
    options[0] = Opt {
        label: ss(t!("Все сферы")),
        on: u.note_space.is_empty(),
        ..Default::default()
    };
    let name = options
        .iter()
        .find(|r| r.on)
        .map(|r| r.label.clone())
        .unwrap_or_default();
    g.set_knowledge_filter(name);
    g.set_knowledge_spaces(model(options));
    let mut rows = vec![];
    for (id, sp) in team_files(app, &u.note_space) {
        if let Some(name) = app
            .notes_sync
            .team
            .get(&id)
            .filter(|n| n.to_lowercase().contains(&u.note_q.trim().to_lowercase()))
        {
            rows.push(Opt {
                id: ss(id),
                label: ss(name),
                hint: ss(sp),
                ..Default::default()
            });
        }
    }
    g.set_knowledge_team(model(rows));
}
pub fn wire(g: &S) {
    g.on_knowledge(|cmd,id|act(|app,u|{
        match cmd.as_str(){
            "filter"=>u.note_space=id.to_string(),
            "link"=>{
                let path=&u.note_path;
                if !app.notes.notes.iter().any(|x|x.path==*path)&&!app.notes.canvases.contains(path){return}
                u.relation=Some(("noteLinks".into(),path.clone(),text(&app.layer["noteLinks"][path]["sphere"])));
                u.relation_q.clear();
            }
            "team"=>if team_files(app,&u.note_space).iter().any(|(key,_)|key==id.as_str())&&app.notes_sync.team.contains_key(id.as_str()){drive(&id)},
            "drive"|"publish"=>{
                let Some((section,path,sp))=u.relation.clone() else{return};
                if section!="noteLinks"{return}
                let Some(file)=app.notes_sync.ids.get(&path).filter(|id|valid(id)).cloned() else{
                    app.say(t!("Сначала дождись синхронизации с Drive"));return
                };
                if cmd=="drive"{drive(&file);return}
                let Some(cal)=sharedcore::cal_of_sphere(&sp).filter(|c|!app.shared.is_lost(c)).map(String::from)else{return};
                let field=format!("doc-{file}");
                let published=app.shared.sphere_rec(&cal).is_some_and(|x|x["f"][&field]==true);
                u.relation=None;
                let question=if published {t!("Убрать ссылку из общей сферы? Права Drive сохранятся.")}else{t!("Показать ссылку участникам сферы? Права доступа меняются отдельно в Google Drive.")};
                super::wire::ask(u,question,if published{t!("Убрать")}else{t!("Показать")},move|app,_|{
                    if app.shared.is_lost(&cal){return}
                    app.shared_act(t!("Не удалось обновить ссылку"),move|sh|sh.patch_rec(&cal,sharedcore::SPHERE_KEY,&json!({(field):!published})).map(|_|()));
                });
            }
            _=>{}
        }
    }));
}

/// Exercise the registered Rust/Slint callbacks against a temporary knowledge folder.
#[test]
fn knowledge_canvas_roundtrip() {
    use slint::platform::{software_renderer::*, Platform, WindowAdapter};
    use slint::Model;
    use std::{fs, rc::Rc};

    // Slint's platform and the app store are process globals.
    if std::env::var_os("SPUTNIK_TEST_KNOWLEDGE").is_none() {
        let data = std::env::temp_dir().join(format!("sputnik-knowledge-{}", std::process::id()));
        fs::create_dir(&data).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("knowledge_canvas_roundtrip")
            .arg("--nocapture")
            .env("SPUTNIK_TEST_KNOWLEDGE", "1")
            .env("SPUTNIK_DEMO", "1")
            .env("SPUTNIK_NOTES", data.join("notes"))
            .env("APPDATA", &data)
            .status().unwrap();
        fs::remove_dir_all(&data).unwrap();
        assert!(status.success());
        return;
    }
    struct TestPlatform;
    impl Platform for TestPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }
    }
    slint::platform::set_platform(Box::new(TestPlatform)).unwrap();
    let dir = std::path::PathBuf::from(std::env::var_os("SPUTNIK_NOTES").unwrap());
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("Note.md"), "# Note\nContext").unwrap();
    fs::write(dir.join("Board.canvas"), r#"{"nodes":[],"edges":[]}"#).unwrap();
    image::RgbImage::from_pixel(8, 8, image::Rgb([250, 40, 30])).save(dir.join("Red.png")).unwrap();

    let w = AppWindow::new().unwrap();
    WIN.with(|x| *x.borrow_mut() = Some(w.as_weak()));
    wire::wire(&w);
    crate::state::bg::install(App::load(), super::render);
    let g = w.global::<S>();
    g.invoke_note_open(ss("Note.md"));
    g.invoke_note_open(ss("Board.canvas"));
    g.invoke_companion_open(ss("Board.canvas"), false);
    assert_eq!(g.get_companion().path, "Note.md");
    g.invoke_companion_swap();
    assert_eq!(g.get_note_path(), "Note.md");
    g.invoke_companion_swap();
    assert!(g.get_note_canvas());

    g.invoke_cv_add(ss("text"), 50., 70.);
    let id = g.get_cv_current().id;
    assert!(g.get_cv_edit().is_empty());
    assert!(g.get_cv_current().heading);
    g.invoke_cv_click(ss(""),false);
    g.invoke_cv_click(id.clone(),false);
    g.invoke_cv_edit_start(id.clone());
    g.invoke_cv_card_draft(id.clone(), ss(""), ss(""));
    g.invoke_cv_card_finish(id.clone());
    assert_eq!(g.get_cv_nodes().row_count(),1);
    let raw = fs::read_to_string(dir.join("Board.canvas")).unwrap();
    assert!(sputnik_core::canvas::Doc::parse(&raw).unwrap().node(&id).is_some());
    g.invoke_cv_edit_start(id.clone());
    g.invoke_cv_card_draft(id.clone(), ss("Title"), ss("Example"));
    // Переход на другой узел случается до уведомления о потере фокуса.
    g.invoke_cv_click(ss(""),false);
    g.invoke_cv_click(id.clone(),false);
    assert_eq!(g.get_cv_current().caption, "Title");
    assert_eq!(g.get_cv_current().text, "Example");
    g.invoke_cv_key(ss("style:heading"),0.,0.);
    assert!(!g.get_cv_current().heading);
    assert_eq!(g.get_cv_current().caption,"Title");
    g.invoke_cv_key(ss("style:plain"),0.,0.);
    assert!(g.get_cv_current().plain);
    g.invoke_cv_key(ss("style:bg:2"),0.,0.);
    assert!(!g.get_cv_current().plain);
    assert_eq!(g.get_cv_current().text,"Example");
    g.invoke_cv_key(ss("style:alpha"), 0., 0.);
    assert_eq!(g.get_cv_current().alpha, 0.);
    g.invoke_cv_key(ss("undo"), 0., 0.);
    assert_eq!(g.get_cv_current().alpha, 1.);
    g.invoke_cv_add_file(ss("Red.png"), 450., 100.);
    g.invoke_cv_key(ss("extract"), 0., 0.);
    let palette = g.get_cv_current();
    assert_eq!(palette.kind, "palette");
    assert_eq!(palette.colors.row_data(0).unwrap().label, "#FA281E");

    let error = g.invoke_palette_action(ss("edit-card"),-1,ss("Test"),ss("#ABCDEF #654321"),0.,0.);
    assert!(error.is_empty());
    assert_eq!(g.get_cv_current().codes, "#ABCDEF #654321");
    assert_eq!(g.get_cv_current().title, "Test");
    let hit = g.invoke_task_lookup(ss("Созвон с заказчиком")).row_data(0).unwrap();
    let code = hit.label.split_whitespace().next().unwrap().to_string();
    assert!(code.starts_with("RAB-") && code.len() == 9);
    assert_eq!(g.invoke_task_lookup(ss(code.to_lowercase())).row_data(0).unwrap().id, hit.id);
    g.invoke_task_place(hit.id, 100., 500.);
    assert_eq!(g.get_cv_current().text, code.as_str());
    // На старом холсте в text остался прежний код, ссылка должна открыть тот же объект.
    act(|app,u| canvas::change(app,u,|c| {
        let n=c.doc.node_mut(&c.sel[0]).unwrap();
        n.set_str("text","OLD-042");
    }));
    assert_eq!(g.get_cv_current().text, code.as_str());
    act(|app,_| {
        app.add_task("work","Series A",None,json!({}),None,"");
        app.add_task("icons","Series B",None,json!({}),None,"");
        let first = app.task_code(s(&app.tasks["work"][0]["id"]));
        let next = app.task_code(s(&app.tasks["icons"][0]["id"]));
        assert!(first.starts_with("RAB-") && next.starts_with("RAB-"));
        assert_eq!(first[4..].parse::<u64>().unwrap()+1,next[4..].parse::<u64>().unwrap());
    });
    assert_eq!(g.get_cv_current().kind, "task");
    assert!(!g.get_cv_current().missing);
    let task=g.get_cv_current();
    assert!(task.writable);
    g.invoke_cv_task_action(task.id.clone(),ss("add"),ss("Check card"));
    let subs=g.get_cv_current().subs;
    assert_eq!(subs.row_count(),task.subs.row_count()+1);
    let sub=subs.iter().find(|t|t.label=="Check card").unwrap();
    g.invoke_cv_task_action(task.id.clone(),ss("toggle"),sub.id.clone());
    assert!(g.get_cv_current().subs.iter().any(|t|t.id==sub.id && t.on));
    g.invoke_cv_task_action(task.id.clone(),ss("stage"),ss("not-a-stage"));
    assert_eq!(g.get_cv_current().tag,task.tag);
    let raw = fs::read_to_string(dir.join("Board.canvas")).unwrap();
    assert_eq!(sputnik_core::canvas::Doc::parse(&raw).unwrap().nodes.len(), 4);
}
