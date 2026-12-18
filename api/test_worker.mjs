import test from 'node:test'
import assert from 'node:assert/strict'
import {DatabaseSync} from 'node:sqlite'
import {readFileSync} from 'node:fs'
import worker from './worker.mjs'
import personalWorker from './personal-worker.mjs'
const sql=new DatabaseSync(':memory:')
sql.exec(readFileSync(new URL('./migrations/0002_workspace.sql',import.meta.url),'utf8'))
const DB={
 prepare(text){
  const stmt=sql.prepare(text)
  return {bind(...args){return {first:()=>stmt.get(...args)??null,all:()=>({results:stmt.all(...args)}),run:()=>stmt.run(...args)}}}
 },
 batch(stmts){
   sql.exec('BEGIN')
   try{const r=stmts.map(s=>s.all());sql.exec('COMMIT');return r}
   catch(e){sql.exec('ROLLBACK');throw e}
 }
}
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
 assert.equal((await post(guest,{type:'done',rev:3,task})).code,400)
 assert.equal((await post(owner,{...member,rev:3,role:'remove'})).doc.rev,4)
 assert.deepEqual((await post(guest,{},'sync')).allowed,[])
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
