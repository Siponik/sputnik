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
