import { execFileSync } from 'node:child_process'
const name=`teaching-smoke-${Date.now()}`
const volume=`${name}-data`
const image=process.env.SMOKE_IMAGE || 'teaching-screen-test'
const docker=(...args)=>execFileSync('docker',args,{encoding:'utf8',stdio:['ignore','pipe','pipe']}).trim()
const wait=async()=>{for(let i=0;i<60;i++){try{if(JSON.parse(docker('exec',name,'curl','-fsS','http://127.0.0.1:3000/ready')).status==='ready')return}catch{}await new Promise(r=>setTimeout(r,1000))}throw new Error('Container did not become ready')}
try{
  docker('volume','create',volume)
  docker('run','-d','--name',name,'--network','none','-v',`${volume}:/data`,'-e','BACKUP_INTERVAL_HOURS=0','-e','ADMIN_PASSWORD=Smoke-only-password-123!',image)
  await wait()
  docker('exec',name,'curl','-fsS','-c','/tmp/session','-H','Content-Type: application/json','-d',JSON.stringify({username:'admin',password:'Smoke-only-password-123!'}),'http://127.0.0.1:3000/api/auth/login')
  docker('exec',name,'curl','-fsS','-b','/tmp/session','-H','Content-Type: application/json','-d',JSON.stringify({name:'restart-persistence',student_count:20,major:'smoke'}),'http://127.0.0.1:3000/api/classes')
  docker('restart',name);await wait()
  const classes=JSON.parse(docker('exec',name,'curl','-fsS','http://127.0.0.1:3000/api/classes'))
  if(!classes.some(row=>row.name==='restart-persistence'))throw new Error('Persistence failed')
  docker('exec',name,'teaching-screen-server','backup')
  console.log('Docker readiness, authentication, restart persistence and backup passed.')
}finally{
  try{docker('rm','-f',name)}catch{}
  try{docker('volume','rm',volume)}catch{}
}
