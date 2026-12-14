import {apply,create,active,presets} from '/model.mjs'
const $=s=>document.querySelector(s), main=$('main'),nav=$('nav'),status=$('#status'),dialog=$('dialog')
const secret=location.hash.slice(1)
history.replaceState(null,'','/')
const uuid=()=>crypto.randomUUID()
let email,version,state,project,list,busy=false,conflict=null,telegram=false
const say=t=>status.textContent=t
function el(parent,tag,text='',cls=''){
  const node=document.createElement(tag)
  node.textContent=text;node.className=cls;parent.append(node);return node
}
function button(parent,text,fn,cls=''){
  const b=el(parent,'button',text,cls)
  b.type='button'
  b.onclick=async()=>{try{await fn()}catch(e){say(e.message)}}
  return b
}
async function rpc(path,body={}){
  const res=await fetch('/'+path,{method:'POST',headers:{'X-Sputnik':secret,'Content-Type':'application/json'},body:JSON.stringify(body)})
  if(!res.ok)throw Error('Закройте вкладку и откройте сферу из Спутника')
  return res.json()
}
function ask(title,items,submit){
  $('dialog h2').textContent=title
  const fields=$('#fields');fields.replaceChildren()
  for(const [name,label,value='',options] of items){
    const wrapper=el(fields,'label',label)
    const field=el(wrapper,Array.isArray(options)?'select':options==='text'?'textarea':'input')
    field.name=name
    if(Array.isArray(options))for(const [id,title] of options)el(field,'option',title).value=id
    if(value!==''||!Array.isArray(options))field.value=value
    field.required=!name.startsWith('_')
  }
  $('form').onsubmit=async e=>{
    e.preventDefault()
    try{await submit(Object.fromEntries(new FormData(e.target)));dialog.close()}
    catch(e){alert(e.message)}
  }
  dialog.showModal()
}
$('#cancel').onclick=()=>dialog.close()
async function save(next){
  const r=await rpc('save',{version,data:next})
  if(r.error)throw Error(r.error)
  state=next;version=r.version
}
async function change(action){
  if(busy||conflict)throw Error('Дождитесь синхронизации или разрешите конфликт')
  busy=true
  try{
    const id=action.project||project,old=state.docs[id]
    const a={...action,project:id,request:uuid(),rev:old?.rev||0}
    const doc=old?apply(old,a,email,Date.now()):create(id,a.title,email)
    await save({docs:{...state.docs,[id]:doc},queue:[...state.queue,a]})
    project=id;render()
  } finally {busy=false}
  await sync()
}
async function sync(){
  if(!email||busy||conflict)return
  busy=true
  try{
    while(state.queue.length){
      const a=state.queue[0],r=await rpc('apply',a)
      if(!r.doc||r.error){
        if([400,403,409].includes(r.status)){
          conflict={action:a,doc:r.doc,error:r.error};render()
        }
        throw Error(r.error||'Нет ответа от сервера')
      }
      const queue=state.queue.slice(1)
      const docs={...state.docs}
      if(!queue.some(x=>x.project===a.project))docs[a.project]=r.doc
      await save({docs,queue})
    }
    const r=await rpc('sync',{versions:Object.fromEntries(Object.values(state.docs).map(d=>[d.id,d.rev]))})
    if(r.error)throw Error(r.error)
    const docs={...state.docs}
    for(const id of Object.keys(docs))if(!r.allowed.includes(id))delete docs[id]
    for(const d of r.docs)docs[d.id]=d
    if(JSON.stringify(docs)!==JSON.stringify(state.docs)){
      const notifications=[]
      for(const doc of r.docs){
        const prev=state.docs[doc.id]
        if(!prev)continue
        for(const t of doc.tasks){
          const step=t.steps[active(t)],event=t.history.at(-1)
          if(step?.assignee===email && event?.actor!==email && event?.to===email &&
             !prev.tasks.find(old=>old.id===t.id)?.history.some(h=>h.request===event.request)){
            notifications.push({id:event.request,title:t.title+' · '+step.title,telegram})
          }
        }
      }
      await save({docs,queue:[]});render()
      for(const notification of notifications)await rpc('assigned',notification)
    }
    say('Синхронизировано · '+new Date().toLocaleTimeString())
  }catch(e){say((e.message==='offline'?'Нет сети':e.message)+' · в очереди '+state.queue.length)}
  finally{busy=false}
}
function download(data){
  const a=document.createElement('a')
  a.href=URL.createObjectURL(new Blob([JSON.stringify(data,null,2)],{type:'application/json'}))
  a.download='sputnik-'+Date.now()+'.json';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000)
}
const kinds=[['board','Доска'],['pipeline','Конвейер'],['stickers','Стикеры'],['list','Список']]
const typeName=l=>kinds.find(([k])=>k===l.kind)?.[1]||l.kind
const columns=['Запланировано','В работе','Проверка','Готово']
function listTools(d,l,row,manage){
  button(row,'＋ Список',()=>ask('Новый список',[['title','Название'],['kind','Тип','board',kinds]],v=>change({type:'list',list:uuid(),...v})))
  if(manage)button(row,'Преобразовать',()=>ask('Сменить тип · '+l.title,[['kind','Задачи, этапы и позиции сохранятся',l.kind,kinds]],async v=>{
    if(v.kind===l.kind)return
    download(d)
    await change({type:'convert',list:l.id,...v})
  }))
  const other=d.tasks.filter(t=>!(l.id in t.places))
  if(other.length)button(row,'↗ Прикрепить',()=>ask('Показать задачу здесь',[
    ['task','Исходный список и задача','',other.map(t=>[t.id,d.lists.find(x=>x.id===t.source).title+' · '+t.title])]
  ],v=>change({type:'attach',list:l.id,...v})))
}
function render(){
  main.replaceChildren();nav.replaceChildren()
  el(nav,'small',email)
  button(nav,'Обновить',sync)
  button(nav,telegram?'Telegram ✓':'Telegram',()=>{
    telegram=!telegram&&confirm('Отправлять названия новых назначенных вам задач в Telegram, подключённый в Спутнике? Работает до закрытия вкладки при включённых напоминаниях бота.')
    render()
  })
  button(nav,'Экспорт',()=>download(state))
  button(nav,'Выйти',async()=>{if(busy)return;await rpc('logout');email=null;location.replace('/#'+secret);location.reload()})
  if(conflict){
    const box=el(main,'article'),a=conflict.action
    el(box,'h2','Правка требует проверки')
    el(box,'p',conflict.error+' · '+a.type)
    el(box,'p','Локально — '+JSON.stringify(a))
    el(box,'p','На сервере — '+JSON.stringify(conflict.doc?.tasks.find(t=>t.id===a.task)||conflict.doc?.title||'нет доступа'))
    button(box,'Скачать локальную копию',()=>download(state))
    button(box,'Принять серверную версию',async()=>{
      if(!confirm('Снять все ожидающие правки этой сферы? Перед этим будет скачана копия.'))return
      download(state)
      const docs={...state.docs};delete docs[a.project]
      await save({docs,queue:state.queue.filter(x=>x.project!==a.project)})
      conflict=null;render();await sync()
    })
    return
  }
  const tabs=el(main,'div','','row')
  if(!state.docs[project])project=Object.keys(state.docs)[0]
  for(const d of Object.values(state.docs))button(tabs,d.title,()=>{project=d.id;list=null;render()},project===d.id?'active':'')
  button(tabs,'＋ Сфера',()=>ask('Новая сфера',[['title','Название']],v=>change({type:'create',project:uuid(),...v})))
  const d=state.docs[project]
  if(!d){el(main,'h1','Ваши сферы');el(main,'p','Создайте первую сферу или попросите владельца добавить адрес '+email);return}
  const role=d.people[email],edit=role!=='viewer',manage=['owner','admin'].includes(role)
  const head=el(main,'div','','row')
  el(head,'h1',d.title)
  if(edit)button(head,'Шаблоны',()=>processEditor(d,null))
  const mine=d.tasks.filter(t=>t.steps[active(t)]?.assignee===email)
  if(mine.length)button(head,'Мне · '+mine.length,()=>ask('Мои активные этапы',[['task','Открыть исходный список','',mine.map(t=>[t.id,t.title+' · '+t.steps[active(t)].title])]],v=>{const t=mine.find(x=>x.id===v.task);list=t.source;render()}))
  button(head,'Участники · '+Object.keys(d.people).length,()=>people(d,manage))
  if(!d.lists.some(l=>l.id===list))list=d.lists[0].id
  const current=d.lists.find(l=>l.id===list)
  const row=el(main,'div','','row')
  for(const l of d.lists)button(row,typeName(l)+' · '+l.title,()=>{list=l.id;render()},list===l.id?'active':'')
  if(edit)button(row,'＋ Задача',()=>ask('Новая задача',[['title','Название']],v=>change({type:'task',list,task:uuid(),...v})),'primary')
  if(edit)listTools(d,current,row,manage)
  const board=el(main,'div','','board '+current.kind)
  for(const [i,label] of (current.kind==='board'?columns:[typeName(current)]).entries()){
    const col=el(board,'section','','column')
    const tasks=d.tasks.filter(t=>list in t.places && (current.kind!=='board'||(t.done?3:t.places[list])===i))
    el(col,'h3',label+' · '+tasks.length)
    for(const t of tasks){
      const card=el(col,'article')
      el(card,'h2',(t.done?'✓ ':'')+t.title)
      if(Object.keys(t.places).length>1){
        const places=el(card,'div','','row')
        for(const target of d.lists.filter(l=>l.id in t.places)){
          button(places,(target.id===t.source?'◎ ':'↗ ')+target.title,()=>{list=target.id;render()},list===target.id?'active':'')
        }
      }
      processCard(card,d,t,edit,manage)
      const tools=el(card,'div','','row')
      if(edit){
        if(current.kind==='board' && !t.done)button(tools,'Переместить',()=>ask('Колонка на этой доске',[
          ['column','Положение в остальных списках сохранится',String(i),columns.slice(0,3).map((title,j)=>[j,title])]
        ],v=>change({type:'move',task:t.id,list,column:Number(v.column)})))
        if(t.source!==list)button(tools,'Открепить',()=>change({type:'detach',task:t.id,list}))
        button(tools,'Изменить',()=>ask('Задача',[['title','Название',t.title]],v=>change({type:'rename',task:t.id,...v})))
        if(!t.steps.length)button(tools,t.done?'Открыть':'Готово',()=>change({type:'done',task:t.id}))
      }
    }
  }
}
function people(d,manage){
  const title=Object.entries(d.people).map(([m,r])=>m+' · '+r).join('\n')
  if(!manage)return alert(title)
  const roles=[['editor','Редактор'],['viewer','Наблюдатель'],['remove','Отозвать доступ']]
  if(d.people[email]==='owner')roles.push(['admin','Администратор'])
  ask(title,[['email','Адрес Google участника'],['role','Права','editor',roles]],v=>change({type:'member',...v}))
}
$('#login').onclick=async e=>{
  const b=e.currentTarget;b.disabled=true;say('Подтвердите аккаунт Google в новой вкладке')
  try{
    const r=await rpc('login')
    if(!r.email)throw Error(r.error)
    const cache=await rpc('load')
    if(cache.error)throw Error(cache.error)
    email=r.email;version=cache.version;state=cache.data.docs?cache.data:{docs:{},queue:[]}
    render();await sync()
    setInterval(sync,30000)
  }catch(e){say(e.message);b.disabled=false}
}

const assignees=d=>Object.entries(d.people).filter(([,r])=>r!=='viewer').map(([e])=>[e,e])
function processEditor(d,t){
  const templates=[...presets,...d.templates]
  const fields=$('#fields')
  ask(t?'Процесс задачи':'Редактор шаблонов',[],async()=>{
    read()
    await change({type:t?'process':'template',task:t?.id,title:title.value,steps})
  })
  const select=el(fields,'select')
  for(const [i,tpl] of templates.entries())el(select,'option',tpl.title+(i>=presets.length?' · свой':'')).value=i
  el(select,'option','＋ С нуля').value=-1
  const title=el(el(fields,'label','Название процесса'),'input')
  title.required=true
  const holder=el(fields,'div')
  let steps=[]
  function read(){
    steps=Array.from(holder.children,row=>Object.fromEntries(
      Array.from(row.querySelectorAll('input,select'),n=>[n.name,n.type==='checkbox'?n.checked:n.value])))
  }
  function draw(){
    holder.replaceChildren()
    for(const [i,s] of steps.entries()){
      const card=el(holder,'article'),row=el(card,'div','','row')
      el(row,'h3','Этап '+(i+1))
      for(const [text,delta] of [['↑',-1],['↓',1],['Удалить',0]]){
        if(!steps[i+delta])continue
        button(row,text,()=>{read();if(delta===0)steps.splice(i,1)
          else [steps[i],steps[i+delta]]=[steps[i+delta],steps[i]]
          draw()})
      }
      for(const [name,label] of [['title','Название'],['discipline','Направление'],['assignee','Исполнитель'],['due','Срок'],['optional','Можно пропустить']]){
        const wrap=el(card,'label',label)
        const f=el(wrap,name==='assignee'?'select':'input');f.name=name
        if(name==='assignee')for(const [v,k] of [['','Не назначен'],...assignees(d)])el(f,'option',k).value=v
        if(name==='due')f.type='date'
        if(name==='optional'){f.type='checkbox';f.checked=!!s[name]}
        else f.value=s[name]||''
        f.required=['title','discipline'].includes(name)
      }
    }
  }
  select.onchange=()=>{
    const template=templates[Number(select.value)]
    title.value=template?.title||''
    steps=structuredClone(template?.steps||[{title:'',discipline:''}])
    draw()
  }
  select.onchange()
  button(fields,'＋ Этап',()=>{read();steps.push({title:'',discipline:''});draw()})
}
const labels={process:'Процесс назначен',finish:'Завершено',return:'Возвращено',skip:'Пропущено',assign:'Назначение'}
function processCard(card,d,t,edit,manage){
  if(!t.steps.length){
    if(edit&&!t.done)button(card,'＋ Назначить процесс',()=>processEditor(d,t))
    return
  }
  const i=active(t),step=t.steps[i],completed=t.steps.filter(s=>s.finished).length
  el(card,'small',t.process+' · '+completed+' / '+t.steps.length)
  const bar=el(card,'progress');bar.max=t.steps.length;bar.value=completed
  if(step)el(card,'h3',step.title+' · '+(step.assignee===email?'Вы':step.assignee||'Нужен исполнитель'))
  const details=el(card,'details')
  el(details,'summary','Этапы и история')
  for(const [j,s] of t.steps.entries()){
    const item=el(details,'div','','step')
    el(item,'h3',(s.finished?s.finished.skipped?'↷ ':'✓ ':i===j?'● ':'○ ')+s.title)
    const overdue=!s.finished && s.due && new Date(s.due+'T23:59:59')<new Date()
    el(item,'p',[s.discipline,s.assignee||'Нужен исполнитель',s.due,s.optional?'Необязательный':''].filter(Boolean).join(' · '),overdue?'late':'')
    if(edit&&!s.finished&&(manage||s.assignee===email||!s.assignee)){
      if(!manage&&!s.assignee)button(item,'Взять себе',()=>change({type:'assign',task:t.id,index:j,assignee:email}))
      else button(item,'Назначить',()=>ask(s.title,[['assignee','Исполнитель',s.assignee,assignees(d)]],v=>change({type:'assign',task:t.id,index:j,...v})))
    }
  }
  for(const event of [...t.history].reverse()){
    const item=el(details,'div','','step')
    el(item,'small',new Date(event.at).toLocaleString())
    el(item,'p',[labels[event.type],event.stage,event.actor,event.to?'→ '+event.to:'',event.result].filter(Boolean).join(' · '))
    if(event.link&&/^https?:\/\//i.test(event.link)){
      const a=el(item,'a','Результат ↗');a.href=event.link;a.target='_blank';a.rel='noopener noreferrer'
    }
  }
  if(edit&&step?.assignee===email){
    const row=el(card,'div','','row')
    function submit(type){
      const back=type==='return'
      const fields=[ [back?'reason':'_note',back?'Причина возврата':'Комментарий и результат','','text'],['_link','Ссылка на материалы'] ]
      if(back)fields.unshift(['target','Вернуть на этап',String(i-1),t.steps.slice(0,i).map((s,k)=>[k,s.title])])
      ask(back?'Вернуть на доработку':type==='skip'?'Пропустить этап':t.steps[i+1]?'Передать · '+(t.steps[i+1].assignee||'Нужен исполнитель'):'Завершить задачу',fields,
        v=>change({type,task:t.id,index:i,result:v.reason||v._note,link:v._link,target:back?Number(v.target):undefined}))
    }
    button(row,t.steps[i+1]?'Завершить и передать →':'Завершить задачу',()=>submit('finish'),'primary')
    if(i>0)button(row,'Вернуть',()=>submit('return'))
    if(step.optional)button(row,'Пропустить',()=>submit('skip'))
  }
}
