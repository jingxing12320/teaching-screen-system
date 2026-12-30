import { execFileSync } from 'node:child_process'
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import assert from 'node:assert/strict'

const name = `teaching-smoke-${Date.now()}-${process.pid}`
const restored = `${name}-restored`
const helper = `${name}-helper`
const volume = `${name}-data`
const restoreVolume = `${name}-restore-data`
const image = process.env.SMOKE_IMAGE || 'teaching-screen-test'
const temp = mkdtempSync(join(tmpdir(), 'teaching-docker-smoke-'))
const media = '%PDF-1.4\nDocker restore media fixture\n%%EOF\n'
const password = 'Smoke-only-password-123!'
const docker = (...args) => execFileSync('docker', args, {
  encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 120000,
}).trim()
const curl = (container, path, ...args) => docker('exec', container, 'curl', '--max-time', '10', '-sS', ...args, `http://127.0.0.1:3000${path}`)
const json = (container, path, ...args) => JSON.parse(curl(container, path, '-f', ...args))
const post = (container, path, body) => json(container, path, '-b', '/tmp/session', '-H', 'Content-Type: application/json', '-d', JSON.stringify(body))
const login = container => json(container, '/api/auth/login', '-c', '/tmp/session', '-H', 'Content-Type: application/json', '-d', JSON.stringify({username: 'admin', password}))
const wait = async container => {
  for (let i = 0; i < 60; i++) {
    try { if (json(container, '/ready').status === 'ready') return } catch {}
    await new Promise(resolve => setTimeout(resolve, 1000))
  }
  throw new Error(`${container} did not become ready`)
}
const run = (container, data) => docker('run', '-d', '--name', container, '--network', 'none', '-v', `${data}:/data`, '-e', 'BACKUP_INTERVAL_HOURS=0', '-e', `ADMIN_PASSWORD=${password}`, image)
try {
  docker('volume', 'create', volume)
  docker('volume', 'create', restoreVolume)
  run(name, volume)
  await wait(name)
  assert.equal(login(name).success, true)
  post(name, '/api/classes', {name: 'restart-persistence', student_count: 20, major: 'smoke'})
  const project = post(name, '/api/projects', {title: 'restore-media', mentor: 'smoke', member_count: 1, year: 2026})
  assert.ok(project.id)
  writeFileSync(join(temp, 'fixture.pdf'), media)
  docker('cp', join(temp, 'fixture.pdf'), `${name}:/tmp/fixture.pdf`)
  json(name, `/api/projects/${project.id}/papers`, '-f', '-b', '/tmp/session', '-F', 'paper=@/tmp/fixture.pdf;type=application/pdf')
  docker('cp', `${name}:/tmp/session`, join(temp, 'session'))
  docker('restart', name)
  await wait(name)
  assert.ok(json(name, '/api/classes').some(row => row.name === 'restart-persistence'))
  console.log('PASS readiness, authentication, upload and restart persistence')

  // Stop the writer before a separate CLI process snapshots DB and media.
  docker('stop', name)
  docker('run', '--rm', '--name', helper, '--network', 'none', '-v', `${volume}:/data`, image, 'backup')
  const markers = docker('run', '--rm', '--name', helper, '--network', 'none', '-v', `${volume}:/data:ro`, '--entrypoint', 'find', image, '/data/backups', '-name', 'COMPLETE').split(/\r?\n/)
  assert.equal(markers.length, 1)
  const source = markers[0].replace(/\/COMPLETE$/, '').replace('/data/', '/source/')
  // Fresh named volumes are root-owned: grant the image's unprivileged user access.
  docker('run', '--rm', '--name', helper, '--network', 'none', '--user', '0', '-v', `${restoreVolume}:/restore`, '--entrypoint', 'chown', image, '10001:10001', '/restore')
  const mounts = ['-v', `${volume}:/source:ro`, '-v', `${restoreVolume}:/restore`]
  docker('run', '--rm', '--name', helper, '--network', 'none', ...mounts, image, 'verify-backup', `${source}/app.db`)
  docker('run', '--rm', '--name', helper, '--network', 'none', ...mounts, image, 'restore', source, '/restore')
  console.log('PASS stopped backup, integrity check and restore into a separate empty volume')

  // This server has only the restored volume; source data cannot mask missing media.
  run(restored, restoreVolume)
  await wait(restored)
  const rows = json(restored, '/api/classes')
  assert.ok(rows.some(row => row.name === 'restart-persistence' && row.student_count === 20))
  assert.ok(json(restored, '/api/projects').some(row => row.id === project.id && row.title === 'restore-media'))
  const download = execFileSync('docker', ['exec', restored, 'curl', '--max-time', '10', '-fsS',
    `http://127.0.0.1:3000/api/projects/${project.id}/paper`], {timeout: 15000})
  assert.deepEqual(download, Buffer.from(media))
  const range = curl(restored, `/api/projects/${project.id}/paper`, '-H', 'Range: bytes=0-4', '-w', '\n%{http_code}')
  assert.equal(range, '%PDF-\n206')
  docker('cp', join(temp, 'session'), `${restored}:/tmp/old-session`)
  assert.equal(curl(restored, '/api/auth/me', '-b', '/tmp/old-session', '-o', '/dev/null', '-w', '%{http_code}'), '401')
  assert.equal(login(restored).success, true)
  assert.equal(json(restored, '/api/auth/me', '-b', '/tmp/session').role, 'admin')
  console.log('PASS restored records, full media download, HTTP Range 206, expired old session and fresh login')
} catch (error) {
  // Avoid dumping curl arguments, cookies or credentials from child-process errors.
  console.error(`Docker smoke failed: ${error.code || error.name}; ${error instanceof assert.AssertionError ? error.message : 'check container diagnostics below'}`)
  for (const container of [name, restored]) {
    try { console.error(docker('logs', '--tail', '20', container)) } catch {}
  }
  process.exitCode = 1
} finally {
  for (const container of [helper, restored, name]) { try { docker('rm', '-f', container) } catch {} }
  for (const data of [restoreVolume, volume]) { try { docker('volume', 'rm', data) } catch {} }
  rmSync(temp, {recursive: true, force: true})
}
