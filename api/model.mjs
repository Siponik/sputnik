export function requireThat(ok,message='Действие недоступно') {
  if(!ok) throw new Error(message)
}
export function line(value,max=160) {
  requireThat(typeof value==='string' && value.trim() && value.length<=max,'Проверьте текст и длину поля')
  return value.trim()
}
export function key(id) {
  requireThat(typeof id==='string' && /^[a-f0-9-]{36}$/.test(id),'Неверный идентификатор')
  return id
}
export function create(id,title,user) {
  return {id:key(id),title:line(title),rev:1,people:{[user]:'owner'},
    lists:[{id,title:'Основная доска',kind:'board'}],tasks:[],templates:[]}
}
export function apply(original,a,user,now) {
  const d=structuredClone(original)
  const role=d.people[user]
  requireThat(['owner','admin','editor'].includes(role),'Недостаточно прав')
  const manage=['owner','admin'].includes(role)
  const t=d.tasks.find(x=>x.id===a.task)
  const l=d.lists.find(x=>x.id===a.list)
  if(d.surface && !['surface','member','renameSpace'].includes(a.type))
    throw new Error('Обнови Спутник для работы с этой доской')
  switch(a.type){
    case 'renameSpace':
      requireThat(role==='owner','Только владелец может изменить название')
      d.title=line(a.title,80)
      requireThat([...d.title].length<=40 && !/[\x00-\x1f\x7f-\x9f]/u.test(d.title))
      break
    case 'surface': {
      const board=a.surface
      const record=x=>x && typeof x==='object' && !Array.isArray(x)
      requireThat(record(board) && Array.isArray(board.lists) && Array.isArray(board.events)
        && record(board.tasks) && record(board.layer))
      const allowed=['tasks','lists','spheres','cals','templates','templatesEdit','eventLinks']
      requireThat(Object.keys(board).every(k=>['lists','tasks','layer','events'].includes(k))
        && Object.keys(board.layer).every(k=>allowed.includes(k) && record(board.layer[k])))
      const lists=new Set(), tasks=new Set()
      for(const list of board.lists){
        requireThat(typeof list.id==='string' && /^sh:[a-f0-9-]{36}$/.test(list.id)
          && !lists.has(list.id) && typeof list.title==='string')
        lists.add(list.id)
      }
      for(const [list,rows] of Object.entries(board.tasks)){
        requireThat(lists.has(list) && Array.isArray(rows))
        for(const row of rows){
          requireThat(typeof row.id==='string' && row.id && !tasks.has(row.id) && typeof row.title==='string')
          tasks.add(row.id)
        }
      }
      for(const e of board.events)requireThat(e.calId===d.id && typeof e.id==='string' && record(e.start) && record(e.end))
      d.surface=structuredClone(board)
      break
    }
    case 'member': {
      const email=line(a.email,254).toLowerCase()
      requireThat(manage && /^[^@\s]+@[^@\s]+$/.test(email) && email!==user &&
        d.people[email]!=='owner' && (role==='owner'||(a.role!=='admin'&&d.people[email]!=='admin')))
      if(a.role==='remove') delete d.people[email]
      else {
        requireThat(['admin','editor','viewer'].includes(a.role))
        d.people[email]=a.role
      }
      if(['remove','viewer'].includes(a.role)){
        for(const item of [...d.tasks,...d.templates])for(const step of item.steps)
          if(step.assignee===email&&!step.finished)step.assignee=''
      }
      requireThat(Object.keys(d.people).length<=10,'До 10 участников в пространстве')
      break
    }
    case 'event': {
      const id=key(a.event), date=a.date
      requireThat(typeof date==='string' && /^\d{4}-\d{2}-\d{2}$/.test(date) &&
        Number.isFinite(Date.parse(date)) && new Date(date).toISOString().slice(0,10)===date,'Неверная дата')
      d.events??=[]
      requireThat(!d.events.some(e=>e.id===id))
      d.events.push({id,date,title:line(a.title)})
      break
    }
    case 'removeEvent': {
      const id=key(a.event)
      requireThat(d.events?.some(e=>e.id===id))
      d.events=d.events.filter(e=>e.id!==id)
      break
    }
    case 'list':
      requireThat(!l && ['board','pipeline','list','stickers'].includes(a.kind))
      d.lists.push({id:key(a.list),title:line(a.title),kind:a.kind})
      break
    case 'convert':
      requireThat(manage && l && ['board','pipeline','list','stickers'].includes(a.kind))
      l.previous=l.kind
      l.kind=a.kind
      break
    case 'attach':
      requireThat(t && l && !Object.hasOwn(t.places,l.id))
      t.places[l.id]=0
      break
    case 'detach':
      requireThat(t && l && t.source!==l.id && Object.hasOwn(t.places,l.id))
      delete t.places[l.id]
      break
    case 'move':
      requireThat(t && l && !t.done && Object.hasOwn(t.places,l.id) && [0,1,2].includes(a.column))
      t.places[l.id]=a.column
      break
    case 'task':
      requireThat(l && !t)
      d.tasks.push({id:key(a.task),source:l.id,title:line(a.title),places:{[l.id]:0},steps:[],history:[],done:false})
      break
    case 'rename':
      requireThat(t)
      t.title=line(a.title)
      break
    case 'template': {
      const title=line(a.title,80), steps=validateSteps(a.steps,d)
      const idx=d.templates.findIndex(x=>x.title===title)
      if(idx>=0) d.templates[idx]={title,steps}
      else d.templates.push({title,steps})
      break
    }
    case 'process':
      requireThat(t && !t.done && !t.steps.length)
      t.steps=validateSteps(a.steps,d)
      t.process=line(a.title,80)
      record(t,a,user,now,0)
      break
    case 'assign':
      requireThat(t && !t.done && Number.isInteger(a.index) && t.steps[a.index] && !t.steps[a.index].finished)
      requireThat(manage||t.steps[a.index].assignee===user||(!t.steps[a.index].assignee&&a.assignee===user))
      requireThat(['editor','owner','admin'].includes(d.people[a.assignee]))
      t.steps[a.index].assignee=a.assignee
      record(t,a,user,now,a.index)
      break
    case 'finish':
    case 'skip':
    case 'return': {
      requireThat(t && t.steps.length)
      const i=active(t)
      requireThat(i>=0 && a.index===i && t.steps[i].assignee===user,'Действие доступно только исполнителю текущего этапа')
      if(a.link)requireThat(/^https?:\/\//i.test(a.link),'Нужна ссылка http или https')
      if(a.type==='return'){
        requireThat(Number.isInteger(a.target)&&a.target>=0&&a.target<i && a.result?.trim(),'Укажите причину возврата')
        for(let j=a.target;j<i;j++)delete t.steps[j].finished
      }else{
        requireThat(a.type==='finish'||t.steps[i].optional,'Обязательный этап нельзя пропустить')
        t.steps[i].finished={at:now,by:user,skipped:a.type==='skip'}
        t.done=active(t)<0
      }
      record(t,a,user,now,i)
      break
    }
    case 'done':
      requireThat(t && !t.steps.length)
      t.done=!t.done
      break
    default: throw new Error('Неизвестная команда')
  }
  d.rev++
  return d
}

export const presets=[
  ['3D-ассет','Арт','Блокинг','High Poly','Low Poly','UV','Bake','Текстуры','Экспорт'],
  ['Программирование','Код','Анализ','Разработка','Ревью','Тестирование'],
  ['Интерфейс','UI','Прототип','Дизайн','Согласование','Вёрстка','Проверка'],
  ['Игровая механика','Дизайн','Геймдизайн','Модель','Интеграция','Программирование','QA'],
  ['Исправление бага','Код','Воспроизведение','Исправление','Проверка']
].map(([title,discipline,...names])=>({title,steps:names.map((name,i)=>({
  title:name,discipline:title==='Игровая механика'?['Дизайн','Арт','Код','Код','QA'][i]:discipline,
  assignee:'',due:'',optional:false
}))}))
export const active=t=>t.steps.findIndex(s=>!s.finished)
function validateSteps(steps,d){
  requireThat(Array.isArray(steps)&&steps.length>0&&steps.length<=32,'Укажите от 1 до 32 этапов')
  return steps.map(s=>{
    requireThat(!s.assignee||['editor','owner','admin'].includes(d.people[s.assignee]),'Проверьте исполнителя')
    requireThat(!s.due||(/^\d{4}-\d{2}-\d{2}$/.test(s.due)&&Number.isFinite(Date.parse(s.due))),'Неверный срок')
    return {title:line(s.title,80),discipline:line(s.discipline,48),assignee:s.assignee||'',due:s.due||'',optional:!!s.optional}
  })
}
function record(t,a,user,now,i){
  const next=active(t)
  t.history.push({type:a.type,actor:user,at:now,stage:t.steps[i]?.title||'',
    result:a.result?line(a.result,2000):'',link:a.link?line(a.link,1000):'',
    to:t.steps[next]?.assignee||'',request:a.request})
}
