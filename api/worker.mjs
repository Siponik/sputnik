import {personal} from './personal.mjs'
import {apply,create,key,requireThat} from './model.mjs'
const json=(value,status=200)=>Response.json(value,{status,headers:{'Cache-Control':'no-store'}})
const digest=async s=>Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(s))),n=>n.toString(16).padStart(2,'0')).join('')
async function handle(req,db,personalMode) {
  const path=new URL(req.url).pathname
  if(path==='/personal'&&!personalMode)return json({},404)
  if(path==='/health') return json({ok:true})
  if(req.method!=='POST'||!req.headers.get('content-type')?.startsWith('application/json'))return json({},405)
  const query=(sql,...params)=>db.prepare(sql).bind(...params)
  const now=Date.now()
  const raw=await req.text()
  if(raw.length>(path==='/personal'?12000000:64000))return json({},413)
  const a=JSON.parse(raw)
  if(path==='/login'){
    // Dedicated OpenID flow. No Tasks, Calendar, Drive or refresh tokens.
    requireThat(typeof a.token==='string' && a.token.length<8192 && await digest(a.client)==='09618f61c6d40e38f68b70bd138a39c997c5cb24e95b2a0451c246b7b26c5855')
    const res=await fetch('https://oauth2.googleapis.com/tokeninfo?id_token='+encodeURIComponent(a.token))
    if(!res.ok)return json({},401)
    const claims=await res.json()
    const payload=JSON.parse(atob(a.token.split('.')[1].replace(/-/g,'+').replace(/_/g,'/')))
    if(!claims.sub || claims.sub!==payload.sub || !a.proof) return json({},401)
    if(!['accounts.google.com','https://accounts.google.com'].includes(claims.iss) ||
       claims.aud!==a.client || claims.exp*1000<=now || String(claims.email_verified)!=='true' ||
       !claims.email || payload.nonce!==await digest(a.proof))return json({},401)
    const email=claims.email.toLowerCase(), token=crypto.randomUUID()+crypto.randomUUID()
    const commands=[query('DELETE FROM cloud_sessions WHERE expires<?',now),
      query('INSERT INTO cloud_sessions VALUES(?,?,?)',await digest(token),email,now+7*86400000)]
    if(personalMode)commands.push(
      query('INSERT OR IGNORE INTO personal_accounts VALUES(?,?)',claims.sub,now),
      query('INSERT INTO personal_sessions VALUES(?,?)',await digest(token),claims.sub))
    await db.batch(commands)
    return json(personalMode?{token,email,subject:claims.sub}:{token,email})
  }
  const auth=req.headers.get('Authorization')
  if(!auth?.startsWith('Bearer '))return json({},401)
  const hash=await digest(auth.slice(7))
  const session=await query('SELECT email FROM cloud_sessions WHERE digest=? AND expires>?',hash,now).first()
  if(!session)return json({},401)
  if(path==='/personal')return personal(db,query,hash,a,now)
  const user=session.email
  if(path==='/logout'){
    await query('DELETE FROM cloud_sessions WHERE digest=?',hash).run()
    return json({ok:true})
  }
  if(path==='/sync'){
    const {results}=await query('SELECT w.id,w.rev FROM workspace_access a JOIN workspaces w ON w.id=a.workspace WHERE a.email=?',user).all()
    const changed=results.filter(r=>r.rev!==a.versions?.[r.id]).slice(0,20)
    const rows=changed.length?await db.batch(changed.map(r=>query('SELECT body FROM workspaces WHERE id=? AND EXISTS (SELECT 1 FROM workspace_access WHERE workspace=? AND email=?)',r.id,r.id,user))):[]
    return json({allowed:results.map(r=>r.id),docs:rows.flatMap(r=>r.results.map(x=>JSON.parse(x.body)))})
  }
  if(path!=='/apply')return json({},404)
  const id=key(a.project), rid=key(a.request)
  const row=await query('SELECT body FROM workspaces WHERE id=? AND EXISTS (SELECT 1 FROM workspace_access WHERE workspace=? AND email=?)',id,id,user).first()
  const prev=row && JSON.parse(row.body)
  if(prev && await query('SELECT rev FROM receipts WHERE workspace=? AND request=? AND actor=?',id,rid,user).first()) return json({doc:prev})
  if((prev?.rev||0)!==a.rev)return json({error:'Версия изменилась',doc:prev},409)
  if(!prev){
    requireThat(a.type==='create')
    const {n}=await query('SELECT count(*) n FROM workspaces WHERE owner=?',user).first()
    requireThat(n<10,'Лимит пилотных сфер')
  }
  const doc=prev?apply(prev,a,user,now):create(id,a.title,user)
  const body=JSON.stringify(doc)
  requireThat(new TextEncoder().encode(body).length<1500000,'Достигнут лимит объёма пилотной сферы')
  // An overlapping writer causes a unique revision violation, rolling the entire batch back.
  const statements=[prev?query('UPDATE workspaces SET body=?,rev=? WHERE id=? AND rev=?',body,doc.rev,id,a.rev):
    query('INSERT INTO workspaces VALUES(?,?,1,?)',id,user,body)]
  statements.push(query('INSERT INTO receipts VALUES(?,?,?,?,?)',id,rid,doc.rev,user,now))
  for(const email of Object.keys(prev?.people||{})) if(!doc.people[email])
    statements.push(query('DELETE FROM workspace_access WHERE workspace=? AND email=?',id,email))
  for(const email of Object.keys(doc.people)) if(!prev?.people[email])
    statements.push(query('INSERT INTO workspace_access VALUES(?,?)',email,id))
  try {await db.batch(statements)}catch(e){
    if(String(e).includes('UNIQUE'))return json({error:'Обновите данные'},409)
    throw e
  }
  return json({doc})
}
export default {async fetch(req,env){
  try{return await handle(req,env.DB,env.PERSONAL===true)}catch(e){
    if(e instanceof SyntaxError)return json({},400)
    if(/D1|SQLITE|fetch|network/i.test(e.message))return json({error:'Сервис временно недоступен'},503)
    return json({error:e.message},400)
  }
}}
