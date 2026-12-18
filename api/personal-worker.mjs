// Separate deployment and database. Do not expose team endpoints here.
import worker from './worker.mjs'
export default {
  fetch(req,env){
    if(!['/login','/register','/password','/me','/personal','/logout','/health'].includes(new URL(req.url).pathname))
      return Response.json({}, {status:404})
    return worker.fetch(req,{DB:env.DB,PERSONAL:true})
  }
}
