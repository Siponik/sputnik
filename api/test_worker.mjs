import test from 'node:test'
import assert from 'node:assert/strict'
import {DatabaseSync} from 'node:sqlite'
import {readFileSync} from 'node:fs'
import worker from './worker.mjs'
import personalWorker from './personal-worker.mjs'
const sql=new DatabaseSync(':memory:')
sql.exec(readFileSync(new URL('./migrations/0002_workspace.sql',import.meta.url),'utf8'))
sql.exec(readFileSync(new URL('./migrations/0004_workspace_invites.sql',import.meta.url),'utf8'))
sql.exec(readFileSync(new URL('./migrations/0006_workspace_avatars.sql',import.meta.url),'utf8'))
const database=sql=>({
 prepare(text){
  const stmt=sql.prepare(text)
  return {bind(...args){return {first:()=>stmt.get(...args)??null,all:()=>({results:stmt.all(...args)}),run:()=>stmt.run(...args)}}}
 },
 batch(stmts){
   sql.exec('BEGIN')
   try{const r=stmts.map(s=>s.all());sql.exec('COMMIT');return r}
   catch(e){sql.exec('ROLLBACK');throw e}
 }
})
const DB=database(sql)
const uuid=()=>crypto.randomUUID(),id=uuid(),task=uuid()
const owner='a@example.com',guest='b@example.com'
for(const email of [owner,guest]){
 const digest=Buffer.from(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(email))).toString('hex')
 sql.prepare('INSERT INTO cloud_sessions VALUES(?,?,?)').run(digest,email,Date.now()+100000)
}
async function post(email,data,path='apply'){
 const res=await (path==='personal'?personalWorker:worker).fetch(new Request('https://test/'+path,{method:'POST',headers:{authorization:'Bearer '+email,'content-type':'application/json'},body:JSON.stringify({request:uuid(),project:id,...data})}),{DB})
 return {code:res.status,...await res.json()}
}
test('isolated workspace, no duplicate writes, incremental sync and revocation',async()=>{
 assert.equal((await post('invalid',{})).code,401)
 const first={request:uuid(),type:'create',rev:0,title:'Game'}
 assert.equal((await post(owner,first)).doc.rev,1)
 assert.equal((await post(owner,first)).doc.rev,1)
 assert.equal((await post(guest,{type:'rename',rev:1,task,title:'x'})).doc,null)
 const create={type:'task',list:id,task,title:'Mine',rev:1}
 assert.equal((await post(owner,create)).doc.rev,2)
 assert.equal((await post(owner,create)).code,409)
 const member={type:'member',email:guest,role:'viewer',rev:2}
 assert.equal((await post(owner,member)).doc.rev,3)
 assert.equal((await post(guest,{},'sync')).docs.length,1)
 assert.equal((await post(guest,{versions:{[id]:3}},'sync')).docs.length,0)
 const sync={includeAvatars:true,versions:{[id]:3}}
 assert.equal((await post(guest,{...sync,avatar:'123456'},'sync')).code,400)
 await post(owner,{...sync,avatar:'*w*'},'sync')
 const visible=await post(guest,{...sync,avatar:'^_O',email:owner},'sync')
 assert.deepEqual(visible.avatars,{[owner]:'*w*',[guest]:'^_O'})
 assert.deepEqual(visible.docs,[])
 assert.equal((await post(owner,sync,'sync')).avatars[guest],'^_O')
 await post(guest,{...sync,avatar:'(♥‿♥)'},'sync')
 assert.equal((await post(owner,sync,'sync')).avatars[guest],'(♥‿♥)')
 assert.equal((await post(owner,{},'sync')).avatars,undefined)
 await post(guest,{...sync,avatar:''},'sync')
 assert.deepEqual((await post(owner,sync,'sync')).avatars,{[owner]:'*w*'})
 assert.equal((await post(guest,{type:'done',rev:3,task})).code,400)
 assert.equal((await post(owner,{...member,rev:3,role:'remove'})).doc.rev,4)
 assert.deepEqual((await post(guest,{},'sync')).allowed,[])
 assert.deepEqual((await post(guest,sync,'sync')).avatars,{})
})

test('personal D1 import, replay, stale writes, account isolation and cascades',async()=>{
 sql.exec(readFileSync(new URL('./migrations/0003_personal.sql',import.meta.url),'utf8'))
 for(const email of [owner,guest]){
  const digest=Buffer.from(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(email))).toString('hex')
  sql.prepare('INSERT INTO personal_sessions VALUES(?,?)').run(digest,'subject-'+email)
 }
 const read=email=>post(email,{op:'read'},'personal')
 const write=(rev,rows,request=uuid())=>post(owner,{op:'commit',rev,rows,request},'personal')
 const row=(kind,id,parent='',body={id})=>({kind,id,parent,body})
 const rows=[row('list','l'),row('task','t','l'),row('calendar','c'),row('event','e','c'),row('layer','main','',{spaces:{a:{name:'Работа'}},settings:{nickname:{v:'Аня'}}})]
 const key=uuid()
 assert.equal((await write(0,[...rows,row('note','n.md')])).code,400)
 assert.deepEqual((await read(owner)).rows,[])
 assert.equal((await read('invalid')).code,401)
 assert.equal((await write(0,[rows[1]])).code,400)
 assert.equal((await write(0,rows,key)).rev,1)
 assert.equal((await write(0,rows,key)).replay,true)
 assert.deepEqual((await read(owner)).rows,rows)
 assert.deepEqual((await read(guest)).rows,[])
 assert.equal((await write(0,[row('list','l','',null)])).code,409)
 assert.equal((await write(1,[row('list','l','',null)])).rev,2)
 assert.deepEqual((await read(owner)).rows,rows.slice(2))
 assert.equal((await write(2,[row('calendar','c','',null)])).rev,3)
 assert.deepEqual((await read(owner)).rows,rows.slice(4))
})

test('space codes are private, role-bound, single use and independent of Google data', async()=>{
  const project=uuid(),event=uuid()
  const send=(email,data,path)=>post(email,{project,...data},path)
  assert.equal((await send(owner,{type:'create',inviteOnly:true,title:'Code',rev:0})).code,200)
  assert.equal((await send(owner,{type:'member',email:guest,role:'editor',rev:1})).code,400)
  assert.equal((await send(guest,{role:'editor'},'invite')).code,400)
  assert.equal((await send(owner,{role:'admin'},'invite')).code,400)
  const issue=async role=>(await send(owner,{role},'invite')).code
  const expired=await issue('editor')
  sql.exec('UPDATE workspace_invites SET expires=0')
  assert.equal((await send(guest,{code:expired},'join')).code,400)
  const revoked=await issue('editor')
  assert.equal((await send(guest,{},'revoke')).code,400)
  assert.equal((await send(owner,{},'revoke')).revoked,true)
  assert.equal((await send(guest,{code:revoked},'join')).code,400)
  const code=await issue('viewer')
  assert.match(code,/^[a-f0-9]{32}$/)
  assert.equal((await send(guest,{code,role:'admin'},'join')).project,project)
  const add={type:'event',title:'Meeting',date:'2027-01-19',event,rev:2}
  assert.equal((await send(guest,add)).code,400)
  assert.equal((await send(owner,{...add,date:'2027-02-29'})).code,400)
  assert.equal((await send(owner,add)).doc.events.length,1)
  const doc=(await send(guest,{},'sync')).docs.find(d=>d.id===project)
  assert.equal(doc.people[guest],'viewer')
  assert.equal(doc.events[0].title,'Meeting')
  assert.ok(!JSON.stringify(doc).includes(code))
  assert.equal((await send(owner,{type:'member',email:guest,role:'remove',rev:3})).code,200)
  assert.equal((await send(guest,{code},'join')).code,400)
  assert.equal((await send(guest,{code:await issue('editor')},'join')).project,project)
  assert.equal((await send(guest,{type:'removeEvent',event,rev:5})).doc.events.length,0)
})

test('one Sputnik session authorizes personal and shared data and logout revokes both',async()=>{
 const personalDb=new DatabaseSync(':memory:')
 for(const migration of ['0002_workspace','0003_personal','0005_password']){
   personalDb.exec(readFileSync(new URL('./migrations/'+migration+'.sql',import.meta.url),'utf8'))
 }
 const accounts={DB:database(personalDb)}
 const call=async (path, body, token='', team=false)=>{
   const request=new Request('https://test/'+path,{method:'POST',headers:{
     'Content-Type':'application/json',Authorization:'Bearer '+(team?'app:':'')+token
   },body:JSON.stringify(body)})
   const ACCOUNTS={fetch:(url,init)=>personalWorker.fetch(new Request(url,init),accounts)}
   const r=await (team?worker:personalWorker).fetch(request,team?{DB,ACCOUNTS}:accounts)
   return {code:r.status,...await r.json()}
 }
 const account={username:'Example_1',password:uuid()}
 assert.equal((await call('register',{...account,username:owner})).code,400)
 const login=await call('register',account)
 assert.equal(login.code,200)
 assert.equal(personalDb.prepare('SELECT verifier FROM password_accounts').get().verifier.includes(account.password),false)
 assert.equal((await post(login.token,{},'sync')).code,401)
 assert.equal((await call('sync',{},'invented',true)).code,401)
 assert.equal(login.email,'example_1@sputnik.invalid')
 assert.equal((await call('register',{...account,username:'example_1'})).code,409)
 assert.equal((await call('password',{...account,password:uuid()})).code,401)
 assert.equal((await call('personal',{op:'read'},login.token)).code,200)
 const project=uuid()
 const created=await call('apply',{type:'create',rev:0,request:uuid(),project,title:'Team',inviteOnly:true,icon:'cluster'},login.token,true)
 assert.equal(created.code,200)
 assert.equal(created.doc.people[login.email],'owner')
 assert.equal(created.doc.icon,'cluster')
 const member=await call('register',{username:'second',password:uuid()})
 assert.deepEqual((await call('sync',{},member.token,true)).allowed,[])
 const invite=await call('invite',{project,role:'editor'},login.token,true)
 assert.match(invite.code,/^[a-f0-9]{32}$/)
 assert.equal((await call('join',{code:invite.code},member.token,true)).project,project)
 const joined=await call('sync',{},member.token,true)
 assert.equal(joined.docs[0].people[member.email],'editor')
 assert.equal((await call('logout',{},login.token)).code,200)
 assert.equal((await call('sync',{},login.token,true)).code,401)
 assert.equal((await call('personal',{op:'read'},login.token)).code,401)
 const again=await call('password',account)
 assert.equal(again.subject,login.subject)
 assert.deepEqual((await call('sync',{},again.token,true)).allowed,[project])
 personalDb.prepare('UPDATE cloud_sessions SET expires=0').run()
 assert.equal((await call('sync',{},again.token,true)).code,401)
 personalDb.prepare('UPDATE login_attempts SET attempts=10 WHERE bucket=?').run('name:example_1')
 assert.equal((await call('password',account)).code,429)
 personalDb.close()
})

test('only the owner can rename or confirm deletion of the current revision',async()=>{
 const project=uuid()
 const send=(user,data,path)=>post(user,{project,...data},path)
 await send(owner,{type:'create',rev:0,title:'Studio'})
 await send(owner,{type:'member',email:guest,role:'admin',rev:1})
 const rename={type:'renameSpace',rev:2,title:'Studio 2'}
 assert.equal((await send(guest,rename)).code,400)
 assert.equal((await send(owner,rename)).doc.title,'Studio 2')
 await send(owner,{role:'editor'},'invite')
 const remove=(user,rev,confirm)=>send(user,{rev,confirm},'delete-space')
 assert.equal((await remove(guest,3,project)).code,409)
 assert.equal((await remove(owner,2,project)).code,409)
 assert.equal((await remove(owner,3)).code,400)
 assert.equal((await remove(owner,3,project)).deleted,project)
 for(const table of ['workspace_access','workspace_invites','receipts'])
   assert.equal(sql.prepare('SELECT count(*) n FROM '+table+' WHERE workspace=?').get(project).n,0)
})

test('a shared board edit with event links survives sync and rename',async()=>{
 const project=uuid(), list='sh:'+project
 const send=data=>post(owner,{project,...data})
 const surface={lists:[{id:list,title:'Work'}],tasks:{[list]:[{id:uuid(),title:'Draft'}]},
   layer:{lists:{},tasks:{},templates:{},templatesEdit:{},spheres:{},cals:{},eventLinks:{meeting:{sphere:'design'}}},events:[]}
 assert.equal((await send({type:'create',rev:0,title:'Design',inviteOnly:true})).doc.rev,1)
 const edit={type:'surface',rev:1,surface}
 assert.equal((await send({...edit,surface:{...surface,layer:{eventLinks:null}}})).code,400)
 assert.equal((await send(edit)).doc.rev,2)
 assert.equal((await send({type:'renameSpace',rev:2,title:'Studio'})).doc.rev,3)
 const doc=(await post(owner,{},'sync')).docs.find(d=>d.id===project)
 assert.equal(doc.title,'Studio')
 assert.deepEqual(doc.surface,surface)
})
