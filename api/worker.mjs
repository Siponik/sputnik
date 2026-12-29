import {passwordAccount} from './password.mjs'
import {personal} from './personal.mjs'
import {apply,create,key,requireThat} from './model.mjs'
const json=(value,status=200)=>Response.json(value,{status,headers:{'Cache-Control':'no-store'}})
const digest=async s=>Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(s))),n=>n.toString(16).padStart(2,'0')).join('')
async function handle(req,db,personalMode,accounts) {
  const path=new URL(req.url).pathname
  if(path==='/personal'&&!personalMode)return json({},404)
  if(path==='/health') return json({ok:true})
  if(req.method!=='POST'||!req.headers.get('content-type')?.startsWith('application/json'))return json({},405)
  const query=(sql,...params)=>db.prepare(sql).bind(...params)
  const now=Date.now()
  const raw=await req.text()
  if(raw.length>(path==='/personal'?12000000:path==='/apply'?1500000:64000))return json({},413)
  const a=JSON.parse(raw)
  async function issue(email,subject){
    const token=crypto.randomUUID()+crypto.randomUUID()
    const commands=[query('DELETE FROM cloud_sessions WHERE expires<?',now),
      query('INSERT INTO cloud_sessions VALUES(?,?,?)',await digest(token),email,now+7*86400000)]
    if(personalMode)commands.push(
      query('INSERT OR IGNORE INTO personal_accounts VALUES(?,?)',subject,now),
      query('INSERT INTO personal_sessions VALUES(?,?)',await digest(token),subject))
    await db.batch(commands)
    return json(personalMode?{token,email,subject:subject}:{token,email})
  }
  if(personalMode && (path==='/register'||path==='/password')){
    const account=await passwordAccount(query,now,req.headers.get('CF-Connecting-IP'),a,path==='/register')
    if(account.error)return json({error:account.error},account.status)
    return issue(account.email,account.subject)
  }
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
    if(claims.email.toLowerCase().endsWith('.invalid'))return json({},401)
    return issue(claims.email.toLowerCase(),claims.sub)
  }
  const auth=req.headers.get('Authorization')
  if(!auth?.startsWith('Bearer '))return json({},401)
  const hash=await digest(auth.slice(7))
  let session
  if(!personalMode && auth.startsWith('Bearer app:')){
    if(!accounts)return json({error:'Не подключён сервис аккаунтов'},503)
    const result=await accounts.fetch('https://accounts/me',{method:'POST',
      headers:{'Content-Type':'application/json',Authorization:'Bearer '+auth.slice(11)},body:'{}'})
    if(!result.ok)return json({},result.status===401?401:503)
    session=await result.json()
    if(!session?.email)return json({},503)
  }else session=await query('SELECT email FROM cloud_sessions WHERE digest=? AND expires>?',hash,now).first()
  if(!session)return json({},401)
  if(personalMode && path==='/me')return json({email:session.email})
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
    // A client can only publish its own symbol. Refresh even on unchanged boards.
    let avatars
    if(a.includeAvatars===true && !personalMode){
      avatars={}
      if(a.avatar!==undefined){
        requireThat(typeof a.avatar==='string' && [...a.avatar].length<=5 && !/[\x00-\x1f\x7f-\x9f]/u.test(a.avatar))
        if(!a.avatar) await query('DELETE FROM workspace_avatars WHERE email=?',user).run()
        else if(results.length) await query('INSERT INTO workspace_avatars(email,avatar) VALUES(?,?) ON CONFLICT(email) DO UPDATE SET avatar=excluded.avatar WHERE avatar<>excluded.avatar',user,a.avatar).run()
      }
      if(results.length){
        const members=await query(`SELECT DISTINCT p.email,p.avatar FROM workspace_access mine
          JOIN workspace_access peer ON peer.workspace=mine.workspace
          JOIN workspace_avatars p ON p.email=peer.email WHERE mine.email=?`,user).all()
        avatars=Object.fromEntries(members.results.map(p=>[p.email,p.avatar]))
      }
    }
    return json({avatars,allowed:results.map(r=>r.id),docs:rows.flatMap(r=>r.results.map(x=>JSON.parse(x.body)))})
  }
  if(path==='/delete-space'){
    const id=key(a.project)
    requireThat(Number.isSafeInteger(a.rev) && a.rev>0 && a.confirm===id)
    // Access, invites and receipts reference the workspace with ON DELETE CASCADE.
    const removed=await query('DELETE FROM workspaces WHERE id=? AND owner=? AND rev=? RETURNING id',id,user,a.rev).first()
    if(!removed)return json({error:'Проверь права и обнови пространство'},409)
    return json({deleted:removed.id})
  }
  if(path==='/revoke'){
    const id=key(a.project)
    const row=await query('SELECT owner FROM workspaces WHERE id=?',id).first()
    requireThat(row?.owner===user)
    await query('DELETE FROM workspace_invites WHERE workspace=?',id).run()
    return json({revoked:true})
  }
  if(path==='/invite'){
    const id=key(a.project)
    const row=await query('SELECT owner FROM workspaces WHERE id=?',id).first()
    requireThat(row?.owner===user && ['editor','viewer'].includes(a.role))
    const code=crypto.randomUUID().replaceAll('-','')
    const expires=now+86400000
    await db.batch([query('DELETE FROM workspace_invites WHERE expires<=?',now),
      query('INSERT INTO workspace_invites VALUES(?,?,?,?)',await digest(code),id,a.role,expires)])
    return json({code,expires})
  }
  if(path==='/join'){
    const code=String(a.code||'').trim().toLowerCase().replaceAll('-','')
    const invalid='Код неверный, уже использован или истёк'
    requireThat(/^[a-f0-9]{32}$/.test(code),invalid)
    const hash=await digest(code)
    const row=await query(`SELECT w.id,w.owner,w.body,i.role FROM workspace_invites i
      JOIN workspaces w ON w.id=i.workspace WHERE i.digest=? AND i.expires>?`,hash,now).first()
    requireThat(row,invalid)
    const prev=JSON.parse(row.body)
    requireThat(!Object.hasOwn(prev.people,user),'Ты уже в этом пространстве')
    const doc=apply(prev,{type:'member',email:user,role:row.role},row.owner,now)
    const body=JSON.stringify(doc)
    requireThat(new TextEncoder().encode(body).length<1500000,'Достигнут лимит объёма пространства')
    // Claim and access change are one transaction. A concurrent write loses
    // the unique revision race. A consumed code fails the NOT NULL constraint.
    try {
      await db.batch([
        query('INSERT INTO receipts VALUES((SELECT workspace FROM workspace_invites WHERE digest=? AND expires>?),?,?,?,?)',hash,now,'join:'+hash,doc.rev,user,now),
        query('UPDATE workspaces SET body=?,rev=? WHERE id=? AND rev=?',body,doc.rev,row.id,prev.rev),
        query('INSERT INTO workspace_access VALUES(?,?)',user,row.id),
        query('DELETE FROM workspace_invites WHERE digest=?',hash)])
    } catch(e) {
      if(/UNIQUE|NOT NULL/.test(String(e)))return json({error:'Пространство изменилось или код использован. Обнови данные.'},409)
      throw e
    }
    return json({project:row.id,title:doc.title})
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
    requireThat(n<10,'Лимит пространств')
  }
  if(prev?.inviteOnly && a.type==='member') {
    requireThat(typeof a.email==='string' && Object.hasOwn(prev.people,a.email.trim().toLowerCase()),'Пригласи участника по коду')
  }
  const doc=prev?apply(prev,a,user,now):create(id,a.title,user)
  if(!prev && a.inviteOnly===true){
    doc.inviteOnly=true
    if(['folder','star','read','fire','focus','calendar','board','orbit','sun','saturn','nova','luna','comet','binary','ocean','mars','eclipse','cluster','pulse','axis'].includes(a.icon))doc.icon=a.icon
  }
  const body=JSON.stringify(doc)
  requireThat(new TextEncoder().encode(body).length<1500000,'Достигнут лимит объёма пространства')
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
  try{return await handle(req,env.DB,env.PERSONAL===true,env.ACCOUNTS)}catch(e){
    if(e instanceof SyntaxError)return json({},400)
    if(/D1|SQLITE|fetch|network/i.test(e.message))return json({error:'Сервис временно недоступен'},503)
    return json({error:e.message},400)
  }
}}
