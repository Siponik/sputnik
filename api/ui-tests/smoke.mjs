import {JSDOM} from 'jsdom'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {create,apply} from '../model.mjs'
const read=name=>readFileSync(new URL('../client/'+name,import.meta.url),'utf8')
const {window}=new JSDOM(read('index.html'),{url:'http://127.0.0.1:8898/#test'})
const {document}=window
let doc,version=0
const email='owner@example.com'
const rpc=async(url,{body})=>{
  const a=JSON.parse(body)
  let result
  switch(url){
    case '/login':result={email};break
    case '/load':result={version,data:{}};break
    case '/sync':result={allowed:doc?[doc.id]:[],docs:[]};break
    case '/save':result={version:++version};break
    case '/apply':
      doc=doc?apply(doc,a,email,Date.now()):create(a.project,a.title,email)
      result={doc}
  }
  return {ok:true,json:async()=>result}
}
window.HTMLDialogElement.prototype.showModal=function(){this.open=true}
window.HTMLDialogElement.prototype.close=function(){this.open=false}
const failures=[]
const model=await import('../model.mjs')
const app=read('app.js').replace(/^import .*$/m,'const {apply,create,active,presets}=model')
Function('model','document','history','location','FormData','fetch','setInterval','alert',app)(
  model,document,window.history,window.location,window.FormData,rpc,()=>{},m=>failures.push(m))
const click=async text=>{
 const b=[...document.querySelectorAll('button')].find(x=>x.textContent.startsWith(text))
 assert.ok(b,text);await b.onclick({currentTarget:b})
}
const submit=async title=>{
 const form=document.querySelector('form')
 if(title)form.elements.namedItem('title').value=title
 await form.onsubmit({target:form,preventDefault(){}})
 assert.deepEqual(failures,[])
}
await click('Войти через')
await click('＋ Сфера');await submit('Test')
await click('＋ Задача');await submit('Mine')
await click('＋ Назначить процесс')
document.querySelector('select[name=assignee]').value=email
await submit()
assert.equal(doc.tasks[0].steps.length,7)
await click('Завершить и передать');await submit()
assert.equal(doc.tasks[0].history.length,2)
assert.equal(document.querySelector('progress').value,1)
await click('＋ Список');await submit('Board')
await click('Доска · Board')
await click('↗ Прикрепить');await submit()
await click('Переместить')
document.querySelector('select[name=column]').value='2'
await submit()
assert.equal(doc.tasks[0].places[doc.lists[1].id],2)
await click('Открепить')
assert.equal(doc.tasks.length,1)
assert.equal(Object.keys(doc.tasks[0].places).length,1)
console.log('Cloud UI flow OK')
