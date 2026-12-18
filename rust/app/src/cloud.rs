//! Loopback shell for the isolated pilot. No remote scripts or administrative credentials.
use rusqlite::{Connection,params,OptionalExtension};
use serde_json::{json,Value};
use tiny_http::{Server,Response,Header,Request,Method};
use std::sync::atomic::{AtomicU64,Ordering};
use std::time::Duration;
use crate::data::{store,google};

static GENERATION: AtomicU64 = AtomicU64::new(0);
const SERVICE:&str="https://sputnik-tasks-beta.siponikdev.workers.dev";
pub fn stop(){ GENERATION.fetch_add(1,Ordering::SeqCst); }
pub fn launch() -> Result<(),String>{
    let server=Server::http("127.0.0.1:0").map_err(|e|e.to_string())?;
    let host=server.server_addr().to_string();
    let secret=format!("{:032x}",rand::random::<u128>());
    let url=format!("http://{host}/#{secret}");
    let generation=GENERATION.fetch_add(1,Ordering::SeqCst)+1;
    std::thread::spawn(move || {
        let mut session=None;
        while GENERATION.load(Ordering::SeqCst)==generation {
            let Ok(Some(mut req))=server.recv_timeout(Duration::from_secs(2)) else {continue};
            let header=|name:&'static str|req.headers().iter().find(|h|h.field.equiv(name)).map(|h|h.value.as_str()).unwrap_or("");
            if header("Host")!=host {continue;}
            let (mime,body)=match (req.method(),req.url()) {
                (&Method::Get,"/")=>("text/html; charset=utf-8",include_str!("../../../api/client/index.html").to_string()),
                (&Method::Get,"/app.js")=>("text/javascript",include_str!("../../../api/client/app.js").to_string()),
                (&Method::Get,"/model.mjs")=>("text/javascript",include_str!("../../../api/model.mjs").to_string()),
                (&Method::Get,"/style.css")=>("text/css",include_str!("../../../api/client/style.css").to_string()),
                (&Method::Post,_) if header("X-Sputnik")==secret && header("Origin")==format!("http://{host}")=>{
                    let result=dispatch(&mut req,&mut session).unwrap_or_else(|e|json!({"error":e}));
                    ("application/json",result.to_string())
                }
                _=>{let _=req.respond(Response::empty(403));continue;}
            };
            let mut response=Response::from_string(body);
            for (name,value) in [("Content-Type",mime),("Cache-Control","no-store"),("Referrer-Policy","no-referrer"),
                ("Content-Security-Policy","default-src 'self'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'none'")] {
                response.add_header(Header::from_bytes(name,value).unwrap());
            }
            let _=req.respond(response);
        }
    });
    open::that(url).map_err(|e|e.to_string())
}

pub(crate) fn remote(path:&str,body:Value,token:&str)->Result<Value,String>{
    request(SERVICE,path,body,token)
}
pub(crate) fn personal(path:&str,body:Value,token:&str)->Result<Value,String>{
    request("https://sputnik-personal-beta.siponikdev.workers.dev",path,body,token)
}
fn request(service:&str,path:&str,body:Value,token:&str)->Result<Value,String>{
    let agent=ureq::AgentBuilder::new().user_agent("Sputnik-beta/2").timeout(Duration::from_secs(15)).redirects(0).build();
    let r=agent.post(&format!("{service}/{path}")).set("Authorization",&format!("Bearer {token}")).send_json(body);
    match r {
        Ok(r)=>r.into_json().map_err(|e|e.to_string()),
        Err(ureq::Error::Status(code,r))=>{
            let mut err:Value=r.into_json().unwrap_or(json!({}));
            err["status"]=json!(code);
            if err["error"].is_null(){err["error"]=json!(format!("Cloud · HTTP {code}"));}
            Ok(err)
        }
        Err(_)=>Err("offline".into())
    }
}
pub(crate) fn local(db:&Connection,email:&str,next:Option<&Value>)->rusqlite::Result<Value>{
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
        CREATE TABLE IF NOT EXISTS cache(email TEXT PRIMARY KEY, version INTEGER NOT NULL, data TEXT NOT NULL);")?;
    let tx=db.unchecked_transaction()?;
    let (version,data)=db.query_row("SELECT version,data FROM cache WHERE email=?",[email],
        |r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).optional()?.unwrap_or((0,"{}".into()));
    if let Some(v)=next{
        if v["version"].as_i64()!=Some(version){return Ok(json!({"error":"Открыта другая копия. Перезапустите сферу."}));}
        db.execute("INSERT INTO cache VALUES(?,?,?) ON CONFLICT(email) DO UPDATE SET data=excluded.data, version=excluded.version",params![email,version+1,v["data"].to_string()])?;
        tx.commit()?;
        return Ok(json!({"version":version+1}));
    }
    Ok(json!({"version":version,"data":serde_json::from_str::<Value>(&data).map_err(|_|rusqlite::Error::InvalidQuery)?}))
}
fn dispatch(req:&mut Request,session:&mut Option<(String,String)>)->Result<Value,String>{
    use std::io::Read;
    let mut s=String::new();
    req.as_reader().take(32_000_000).read_to_string(&mut s).map_err(|e|e.to_string())?;
    let body:Value=serde_json::from_str(&s).map_err(|e|e.to_string())?;
    if req.url()=="/login"{
        let r=remote("login",google::cloud_identity()?,"")?;
        if let (Some(email),Some(token))=(r["email"].as_str(),r["token"].as_str()){
            *session=Some((email.into(),token.into()));
            return Ok(json!({"email":email}));
        }
        return Err("Вход в облако не выполнен".into());
    }
    let (email,token)=session.as_ref().ok_or("Войдите в Google")?;
    match req.url(){
        "/load"|"/save"=>{
            let db=Connection::open(store::own("workspaces.sqlite3")).map_err(|e|e.to_string())?;
            local(&db,email,(req.url()=="/save").then_some(&body)).map_err(|e|e.to_string())
        }
        "/assigned"=>{
            let title:String=body["title"].as_str().unwrap_or("").chars().take(180).collect();
            let key:String=body["id"].as_str().unwrap_or("").chars().take(64).collect();
            let telegram=body["telegram"]==true;
            let _=slint::invoke_from_event_loop(move || {
                crate::state::with(|app|{
                    app.say(title.clone());
                    if telegram && !app.flags.demo && !app.bot_key().is_empty() {
                        app.cloud_reminders.push(json!({"key":format!("cloud-{key}"),"kind":"assigned",
                            "title":title,"created":crate::state::now_ms(),"fireAt":crate::state::iso_now()}));
                        app.bot_sync();
                    }
                });
            });
            Ok(json!({}))
        }
        "/logout"=>{let _=remote("logout",json!({}),token);*session=None; Ok(json!({}))},
        "/sync"|"/apply"=>remote(&req.url()[1..],body,token),
        _=>Err("Unknown command".into())
    }
}

#[test]
fn isolated_local_queue(){
    let db=Connection::open_in_memory().unwrap();
    let edit=json!({"version":0,"data":{"queue":[{"type":"task"}]}});
    assert_eq!(local(&db,"a",Some(&edit)).unwrap()["version"],1);
    assert!(local(&db,"a",Some(&edit)).unwrap()["error"].is_string());
    assert_eq!(local(&db,"a",None).unwrap()["data"],edit["data"]);
    assert_eq!(local(&db,"b",None).unwrap()["version"],0);
}
