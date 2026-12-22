// Compare the original render service with Rust using independent SQLite snapshots.
// Requires the retained backend/node_modules and a built Rust debug executable.
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const net = require('node:net');
const root = path.resolve(__dirname, '..');
const backend = path.join(root, 'backend');
require(path.join(backend, 'node_modules/reflect-metadata'));
require(path.join(backend, 'node_modules/ts-node')).register({ project: path.join(backend, 'tsconfig.json'), transpileOnly: true });
const { DataSource } = require(path.join(backend, 'node_modules/typeorm'));
const sqlite = require(path.join(backend, 'node_modules/sqlite3'));
const load = name => require(path.join(backend, 'src', name));
const entities = fs.readdirSync(path.join(backend, 'src/entities')).filter(f => f.endsWith('.entity.ts')).flatMap(f => Object.values(load(`entities/${f}`)).filter(v => typeof v === 'function'));
const entity = name => entities.find(e => e.name === name);
function snapshot(source, target) {
  return new Promise((resolve, reject) => {
    const db = new sqlite.Database(source, sqlite.OPEN_READONLY);
    db.run('VACUUM INTO ?', [target], error => db.close(closeError => error || closeError ? reject(error || closeError) : resolve()));
  });
}
function compare(a, b, key = '', differences = []) {
  if (JSON.stringify(a) === JSON.stringify(b)) return differences;
  if (a && b && typeof a === 'object' && typeof b === 'object' && Array.isArray(a) === Array.isArray(b)) {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) compare(a[k], b[k], `${key}/${k}`, differences);
  } else differences.push({ path: key, old: a, rust: b });
  return differences;
}
async function main() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'teaching-screen-compat-'));
  let child, ds, stopped;
  try {
    await snapshot(path.join(backend, 'data/app.db'), path.join(dir, 'legacy.db'));
    await snapshot(path.join(backend, 'data/app.db'), path.join(dir, 'rust.db'));
    ds = await new DataSource({ type: 'sqlite', database: path.join(dir, 'legacy.db'), entities, synchronize: false }).initialize();
    const repo = name => ds.getRepository(entity(name));
    const classes = new (load('class.service').ClassService)(repo('ClassEntity'));
    const config = new (load('config.service').ConfigService)(repo('ConfigKVEntity'), repo('CalendarOverrideEntity'));
    const projects = new (load('projects.service').ProjectsService)(repo('ProjectEntity'), classes);
    const banner = new (load('announcement.service').AnnouncementService)(repo('BannerEntity'));
    const render = new (load('render.service').RenderService)(repo('LabEntity'), repo('SessionEntity'), projects, banner, config, classes);
    const probe = net.createServer(); probe.listen(0, '127.0.0.1'); await once(probe, 'listening');
    const port = probe.address().port; await new Promise(resolve => probe.close(resolve));
    const executable = path.join(root, 'target/debug', process.platform === 'win32' ? 'teaching-screen-server.exe' : 'teaching-screen-server');
    child = spawn(executable, [], { cwd: root, windowsHide: true, env: { ...process.env, TZ: 'Asia/Shanghai', HOST: '127.0.0.1', PORT: String(port), APP_ROOT: root, DATA_DIR: dir, DB_FILE: path.join(dir, 'rust.db') }, stdio: ['ignore', 'ignore', 'pipe'] });
    let output = ''; child.stderr.on('data', b => output += b);
    stopped = once(child, 'exit');
    const base = `http://127.0.0.1:${port}`;
    let ready = false;
    for (let i = 0; i < 100; i++) {
      if (child.exitCode !== null) throw new Error(`Rust server exited: ${output}`);
      try { if ((await fetch(`${base}/health`)).ok) { ready = true; break; } } catch {}
      await new Promise(resolve => setTimeout(resolve, 50));
    }
    if (!ready) throw new Error(`Rust server did not start: ${output}`);
    const sample = await ds.query('SELECT max(date) AS date FROM sessions');
    const date = sample[0]?.date || '2026-12-22';
    const cases = [
      { date, scope: 'week', lab: 'all', showDone: true },
      { date, scope: 'semester', lab: 1, showDone: false },
      { date: '2026-12-22', scope: 'week', lab: 'all', showDone: false },
      { date, scope: 'week', lab: 'all', dataAnalysisConfig: { middleSection: { dataAnalysis: { selected: [{ filters: { labId: 1 } }] } } } },
    ];
    let failed = 0;
    for (const params of cases) {
      const log = console.log; let old;
      try { console.log = () => {}; old = JSON.parse(JSON.stringify(await render.buildRender(params))); } finally { console.log = log; }
      const query = new URLSearchParams(Object.entries(params).map(([k,v]) => [k, typeof v === 'object' ? JSON.stringify(v) : String(v)]));
      const response = await fetch(`${base}/api/render?${query}`); if (!response.ok) throw new Error(await response.text());
      const actual = await response.json();
      // Rust intentionally respects banner.visible, which the original service ignores.
      if (old.banner && actual.banner === null && !(await banner.get())?.visible) old.banner = null;
      const differences = compare(old, actual);
      if (differences.length) { failed++; console.error(JSON.stringify({ params, differences: differences.slice(0, 20), totalDifferences: differences.length }, null, 2)); }
      else console.log(`PASS render ${query}`);
    }
    const labs = new (load('labs.service').LabsService)(repo('LabEntity'), repo('SessionEntity'), classes);
    const reservations = new (load('reservation.service').ReservationService)(repo('ReservationActivity'), repo('TimeSlot'), repo('StudentVote'), repo('ReservationRecord'), repo('Student'));
    const getters = [
      ['/api/projects', () => projects.listByYearSorted()],
      ['/api/classes', () => classes.findAll()],
      ['/api/labs', () => labs.listLabs()],
      [`/api/labs/1/timetable?date=${date}`, () => labs.getWeekTimetable(1, date)],
      ['/api/config/visualization', () => config.getVisualizationConfig()],
      ['/api/announcement/banner', () => banner.get()],
      ['/api/reservations/current', async () => ({ success: true, data: await reservations.getCurrentActivity() })],
      ['/api/reservations/scramble/slots', async () => ({ success: true, data: await reservations.getScrambleSlots() })],
    ];
    for (const [url, get] of getters) {
      const old = JSON.parse(JSON.stringify(await get()));
      const response = await fetch(base + url); if (!response.ok) throw new Error(await response.text());
      const differences = compare(old, await response.json());
      if (differences.length) { failed++; console.error(JSON.stringify({ url, differences: differences.slice(0,20), totalDifferences: differences.length }, null, 2)); }
      else console.log(`PASS ${url}`);
    }
    for (const url of ['/admin/', '/admin/projects', '/screen/', '/api/user-guide']) {
      const response = await fetch(base + url);
      if (!response.ok) throw new Error(`Built frontend/user guide smoke test failed: ${url} ${response.status}`);
    }
    if (failed) throw new Error(`${failed} compatibility comparisons failed`);
    console.log(`All ${cases.length + getters.length} original/Rust comparisons and built frontend HTTP checks passed; source database was read-only.`);
  } finally {
    if (child && child.exitCode === null) { child.kill(); await stopped; }
    if (ds?.isInitialized) await ds.destroy();
    const tempRoot = path.resolve(os.tmpdir());
    if (path.dirname(path.resolve(dir)) === tempRoot && path.basename(dir).startsWith('teaching-screen-compat-')) fs.rmSync(dir, { recursive: true, force: true });
  }
}
process.env.TZ = 'Asia/Shanghai';
main().catch(error => { console.error(error); process.exitCode = 1; });
