import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { spawn, execFileSync } from 'node:child_process'
import { createRequire } from 'node:module'
const require=createRequire(import.meta.url)
try { await fetch('http://127.0.0.1:3100/ready',{signal:AbortSignal.timeout(1000)}); throw new Error('测试端口 3100 已被占用') }
catch(error){if(error.message==='测试端口 3100 已被占用')throw error}
execFileSync('cargo',['build','--locked'],{stdio:'inherit'})
const data=mkdtempSync(join(tmpdir(),'teaching-screen-e2e-'))
const server=spawn(join(process.cwd(),'target','debug',process.platform==='win32'?'teaching-screen-server.exe':'teaching-screen-server'),[],{
  stdio:'ignore',env:{...process.env,HOST:'127.0.0.1',PORT:'3100',APP_ROOT:process.cwd(),DATA_DIR:data,DB_FILE:join(data,'app.db'),ADMIN_PASSWORD:'E2e-only-password-123!',BACKUP_INTERVAL_HOURS:'0'},
})
const stopped=new Promise(resolve=>server.once('exit',resolve))
let runner
const stop=()=>{runner?.kill();server.kill()}
process.on('SIGINT',stop);process.on('SIGTERM',stop)
try {
  let ready=false
  for(let i=0;i<60;i++){
    if(server.exitCode!==null)throw new Error('测试服务启动失败')
    try{if((await fetch('http://127.0.0.1:3100/ready',{signal:AbortSignal.timeout(1000)})).ok){ready=true;break}}catch{}
    await new Promise(resolve=>setTimeout(resolve,500))
  }
  if(!ready)throw new Error('测试服务未就绪')
  runner=spawn(process.execPath,[require.resolve('@playwright/test/cli'),'test',...process.argv.slice(2)],{stdio:'inherit'})
  process.exitCode=await new Promise((resolve,reject)=>{runner.once('error',reject);runner.once('exit',code=>resolve(code??1))})
}finally{
  server.kill();await stopped
  // This unique temporary directory was created by this process, never a business-data path.
  rmSync(data,{recursive:true,force:true})
}
