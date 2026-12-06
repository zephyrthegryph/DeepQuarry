#!/usr/bin/env node
// Run one headless DreamDaemon world with a hard cap; kill exactly the PID this script started.
//   node runtime/tools/run_dd.js <file.dmb> <log-file> [--cap-s N] [--dd <path to dd.exe>]
// The world must exit by itself (del(world)); success = the process exited and <log-file> (the -logself log,
// <dmb without extension>.log) holds the line `# end`. The pid is the one this script spawned; it is killed
// by that exact pid (and its tree) only at the cap or when the world does not exit after finishing.
// Wrap with `bash tools/machine_slots.sh run test_world --label conformance -- node ...` to hold a test-world slot.
'use strict';
const { spawn, spawnSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const a = process.argv.slice(2);
const opt = (n, d) => { const i = a.indexOf(n); return i >= 0 ? a[i + 1] : d; };
const dmb = path.resolve(a[0]);
const done = path.resolve(a[1]);
const capMs = Number(opt('--cap-s', '300')) * 1000;
const dd = opt('--dd', process.env.DD_EXE || 'D:/Program Files (x86)/BYOND516/bin/dd.exe');
try { fs.rmSync(done, { force: true }); } catch {}
const finished = () => { try { return /^# end\r?$/m.test(fs.readFileSync(done, 'utf8')); } catch { return false; } };
const child = spawn(dd, [dmb, '-trusted', '-logself', '-cd', path.dirname(dmb)], { stdio: 'ignore', windowsHide: true, detached: process.platform !== 'win32' });
console.log(`run_dd: started pid ${child.pid}`);
try { require('node:os').setPriority(child.pid, require('node:os').constants.priority.PRIORITY_BELOW_NORMAL); } catch {}
const kill = (why) => {
	console.log(`run_dd: killing pid ${child.pid} (${why})`);
	if (process.platform === 'win32') spawnSync('taskkill', ['/PID', String(child.pid), '/T', '/F']);
	else try { process.kill(child.pid, 'SIGKILL'); } catch {}
};
let exited = false, code = null;
child.on('exit', (c) => { exited = true; code = c; });
const t0 = Date.now();
const timer = setInterval(() => {
	if (exited) { clearInterval(timer); console.log(`run_dd: exited code ${code} after ${Date.now() - t0} ms`); process.exit(finished() ? 0 : 3); }
	if (finished() && !exited) {
		// the world finished its output; give it a few seconds to exit by itself, then kill as the backstop
		if (!timer.doneAt) timer.doneAt = Date.now();
		if (Date.now() - timer.doneAt > 8000) { kill('did not exit after the result file was complete'); }
	}
	if (Date.now() - t0 > capMs) { kill('hard cap'); }
}, 250);
