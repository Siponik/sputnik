import test from 'node:test'
import assert from 'node:assert/strict'
import {apply,create} from './model.mjs'
const uuid=()=>crypto.randomUUID(),id=uuid(),task=uuid(),list=uuid(),user='art@example.com'
const initial=()=>apply(create(id,'Game',user),{type:'task',task,list:id,title:'Mine'},user,1)
test('one task, independent placements, conversion and safe detach',()=>{
 let d=initial()
 const run=a=>d=apply(d,{task,list,...a},user,2)
 run({type:'list',kind:'board',title:'Art'})
 run({type:'attach'})
 run({type:'move',column:2})
 assert.equal(d.tasks[0].places[id],0)
 assert.equal(d.tasks[0].places[list],2)
 run({type:'convert',kind:'pipeline'})
 run({type:'rename',title:'Mine II'})
 assert.throws(()=>run({type:'detach',list:id}))
 run({type:'detach'})
 assert.equal(d.tasks.length,1)
 assert.equal(d.tasks[0].title,'Mine II')
 assert.deepEqual(d.tasks[0].places,{[id]:0})
})
test('handoff, return, optional steps, history, completion',()=>{
 const dev='dev@example.com'
 let d=initial()
 const run=(a,actor=user)=>d=apply(d,{task,request:uuid(),...a},actor,d.rev)
 run({type:'member',email:dev,role:'editor'})
 const steps=[{title:'Model',discipline:'Art',assignee:user},{title:'Import',discipline:'Code',assignee:dev},{title:'QA',discipline:'Test',assignee:dev,optional:true}]
 run({type:'template',title:'Game',steps})
 run({type:'process',title:'Game',steps:d.templates[0].steps})
 run({type:'template',title:'Game',steps:steps.slice(0,1)})
 assert.equal(d.tasks[0].steps.length,3)
 assert.throws(()=>run({type:'skip',index:0}))
 assert.throws(()=>run({type:'finish',index:0},dev))
 run({type:'finish',index:0,result:'Ready'})
 assert.throws(()=>run({type:'finish',index:0}))
 assert.equal(d.tasks[0].history.at(-1).to,dev)
 assert.throws(()=>run({type:'return',index:1,target:0},dev))
 run({type:'return',index:1,target:0,result:'Fix UV'},dev)
 assert.equal(d.tasks[0].history.at(-1).to,user)
 run({type:'finish',index:0})
 run({type:'finish',index:1},dev)
 assert.equal(d.tasks[0].done,false)
 run({type:'skip',index:2},dev)
 assert.equal(d.tasks[0].done,true)
 assert.equal(d.tasks[0].history.length,6)
 assert.throws(()=>run({type:'done'}))
})

test('native board uses workspace roles and cannot replace membership or send private settings',()=>{
 const d=initial()
 d.people.guest='viewer'
 d.people.artist='editor'
 const key='sh:'+id
 const surface={lists:[{id:key,title:'Work'}],tasks:{[key]:[{id:task,title:'Draft'}]},events:[],layer:{eventLinks:{},lists:{[key]:{view:'pipe'}}}}
 const cmd={type:'surface',surface}
 assert.throws(()=>apply(d,cmd,'guest',3))
 const saved=apply(d,cmd,'artist',3)
 assert.deepEqual(saved.surface,surface)
 assert.deepEqual(saved.people,d.people)
 assert.equal(saved.rev,d.rev+1)
 assert.throws(()=>apply(d,{...cmd,surface:{...surface,people:{artist:'owner'}}},'artist',3))
 assert.throws(()=>apply(d,{...cmd,surface:{...surface,layer:{settings:{private:true}}}},'artist',3))
})
