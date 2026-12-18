// One atomic commit per mutation or initial import. The revision fence and all
// row changes share the same D1 batch, including cascades on list deletion.
const json=(value,status=200)=>Response.json(value,{status,headers:{'Cache-Control':'no-store'}})
const conflict=()=>json({error:'Данные изменились. Обнови Спутник и повтори действие.'},409)
const valid=(s,max=1024)=>typeof s==='string' && s.length<=max && !s.includes('\0')
const kinds=['list','task','calendar','event','layer']
export async function personal(db,q,hash,a,now){
  const login=await q('SELECT subject FROM personal_sessions WHERE digest=?',hash).first()
  if(!login)return json({},401)
  const user=login.subject
  const head=q('SELECT COALESCE(MAX(rev),0) rev FROM personal_commits WHERE subject=?',user)
  if(a.op==='read'){
    const [h,data]=await db.batch([head,q('SELECT kind,parent,id,body FROM personal_records WHERE subject=? ORDER BY rowid',user)])
    return json({rev:h.results[0].rev,rows:data.results.map(r=>({...r,body:JSON.parse(r.body)}))})
  }
  if(a.op!=='commit'||!Number.isSafeInteger(a.rev)||a.rev<0||!valid(a.request,200)||!a.request||
     !Array.isArray(a.rows)||!a.rows.length||a.rows.length>50000)return json({},400)
  const receipt=()=>q('SELECT rev FROM personal_commits WHERE subject=? AND request=?',user,a.request).first()
  const prior=await receipt()
  if(prior)return json({rev:prior.rev,replay:true})
  if((await head.first()).rev!==a.rev)return conflict()
  const rev=a.rev+1
  const batch=[q('INSERT INTO personal_commits VALUES(?,?,?,?)',user,rev,a.request,now)]
  const seen=new Set()
  const puts=[]
  for(const {kind,parent,id,body} of a.rows){
    if(kind==='note')return json({error:'Знания остаются на Drive. Обнови Спутник и повтори вход.'},400)
    const key=JSON.stringify([kind,parent,id])
    if(!kinds.includes(kind)||!valid(id)||!id||!valid(parent)||seen.has(key)||
       Boolean(parent)!==['task','event'].includes(kind))return json({},400)
    seen.add(key)
    if(body===null){
      if(a.rows.length!==1)return json({},400)
      batch.push(q('DELETE FROM personal_records WHERE subject=? AND kind=? AND parent=? AND id=?',user,kind,parent,id))
      if(kind==='list'||kind==='calendar')batch.push(q('DELETE FROM personal_records WHERE subject=? AND kind=? AND parent=?',user,kind==='list'?'task':'event',id))
    }else{
      if(!body||typeof body!=='object'||Array.isArray(body)||body.id!==id&&kind!=='layer')return json({},400)
      puts.push({kind,parent,id,body})
    }
  }
  // Foreign references must exist in the same account or this import.
  const parents=new Set(puts.filter(r=>r.parent).map(r=>JSON.stringify([r.kind==='task'?'list':'calendar','',r.parent])))
  if([...parents].some(k=>!seen.has(k))){
    const {results}=await q("SELECT kind,id FROM personal_records WHERE subject=? AND kind IN ('list','calendar')",user).all()
    for(const r of results)seen.add(JSON.stringify([r.kind,'',r.id]))
    if([...parents].some(k=>!seen.has(k)))return json({error:'Нет списка или календаря'},400)
  }
  // Bound each parameter below D1's row limit.
  let page=[],size=0
  function flush(){
    if(!page.length)return
    batch.push(q(`INSERT INTO personal_records(subject,kind,parent,id,rev,body)
      SELECT ?,json_extract(value,'$.kind'),json_extract(value,'$.parent'),json_extract(value,'$.id'),?,json_extract(value,'$.body')
      FROM json_each(?) WHERE true ON CONFLICT(subject,kind,parent,id)
      DO UPDATE SET rev=excluded.rev,body=excluded.body`,user,rev,JSON.stringify(page)))
    page=[];size=0
  }
  for(const r of puts){
    const n=new TextEncoder().encode(JSON.stringify(r)).length+1
    if(n>1800000)return json({error:'Запись больше 1,8 МБ'},413)
    if(size+n>1800000)flush()
    size+=n;page.push(r)
  }
  flush()
  try{await db.batch(batch)}catch(e){
    if(!String(e).includes('UNIQUE'))throw e
    const saved=await receipt()
    return saved?json({rev:saved.rev,replay:true}):conflict()
  }
  return json({rev})
}
