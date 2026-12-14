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
