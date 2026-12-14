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
  switch(a.type){
    case 'member': {
      const email=line(a.email,254).toLowerCase()
      requireThat(manage && /^[^@\s]+@[^@\s]+$/.test(email) && email!==user &&
        d.people[email]!=='owner' && (role==='owner'||(a.role!=='admin'&&d.people[email]!=='admin')))
      if(a.role==='remove') delete d.people[email]
      else {
        requireThat(['admin','editor','viewer'].includes(a.role))
        d.people[email]=a.role
      }
      requireThat(Object.keys(d.people).length<=10,'До 10 участников в пилотной сфере')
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
    case 'done':
      requireThat(t && !t.steps.length)
      t.done=!t.done
      break
    default: throw new Error('Неизвестная команда')
  }
  d.rev++
  return d
}
