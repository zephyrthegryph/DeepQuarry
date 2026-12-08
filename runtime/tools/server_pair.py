#!/usr/bin/env python3
"""DreamDaemon against RustyDream as a server: one compiled world (the production .dmb), booted on a loopback port.

  python runtime/tools/server_pair.py pair  --tag <tag> [--pairs 3] [--first 1] [--port 47811] [--idle 120] [--off]  DD, RD, DD, RD, ... in turn
  python runtime/tools/server_pair.py one   --host dd|rd|rd0 --tag <tag> --label <run> [--port N] [--idle 120]   one boot (used by `pair`)
  python runtime/tools/server_pair.py table data/server-pair/<tag>                                    medians and spread

Run from the worktree root after `tools/build/build.sh dm` (fluffstation.dmb/.rsc) and a release build of the RustyDream examples
(`cd runtime && cargo build --release -p rustydream-bworld --example explore`). RustyDream boots the same .dmb (explore.exe
decodes it at start, as DreamDaemon loads it), in its default configuration (replacements and generated bodies as the
environment leaves them: BWORLD_REPLACE and BWORLD_AOT unset). Host `rd0` is RustyDream with the replacements off
(BWORLD_REPLACE=0); `pair --off` boots it too in each round (DD, RD, RD0), and `table` adds its column. RD_EXAMPLES names
another examples directory (a lane-profile build: runtime/target-lane/lane/examples).

`one` holds a test-world machine slot (`pair` runs each `one` under `tools/machine_slots.sh run test_world`), starts the server
itself (DreamDaemon: `dd.exe <dmb> <port> -trusted -invisible -logself`; RustyDream: `explore.exe <dmb>` with BWORLD_PORT), and
samples that one process every 100 ms (process CPU = user + kernel of all its threads, working set, private bytes, their peaks;
Win32 GetProcessTimes / GetProcessMemoryInfo). Marks, in seconds from the process creation time:
  boot    the world log line `World loaded at` (first statement of /world/New: the .dmb load, global initializers and the
          compiled map are done)
  init    the line `Initializations complete within` (every system initialized)
  serve   the first text reply to a `0x83` world/Topic query (SERVE_QUERY) on the port: the world thread answers the network.
          `connect` is when the TCP connect first succeeded (the OS accepts before the world answers).
A mark's time is the earliest of every copy of its line (world.log, the round's runtime.log and its JSON twin): the
timestamp the game wrote on a copy (`[YYYY-MM-DD HH:MM:SS.mmm]`, `"ts":"..."`), or a copy's arrival (polled every 100 ms).
The stamp of a line logged before the round's logs open is the time they open, so it can be later than the arrival. CPU at a mark is the sample at or before that time. After `init` the run waits --idle seconds with no
clients and reads: process CPU over the window, the game's per-tick usage from the kernel flight recorder (localhost probe
`kmticks`, polled every 10 s; the ring holds about 30 s), working set and private bytes at both ends. Then it kills the
process it started (by its PID and tree) and writes <out>/<run>.json.
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import datetime
import glob
import json
import os
import re
import shutil
import socket
import statistics
import struct
import subprocess
import sys
import threading
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BASH = shutil.which('bash') or 'bash'
DD = os.environ.get('DD_EXE', 'D:/Program Files (x86)/BYOND516/bin/dd.exe')
RD_EX = os.environ.get('RD_EXAMPLES') or os.path.join(ROOT, 'runtime', 'target', 'release', 'examples')
DMB = os.path.join(ROOT, 'fluffstation.dmb')
RESERVED_PORT = 1337

BOOT_MARK = 'World loaded at'
INIT_MARK = 'Initializations complete within'
SYSTEM_RE = re.compile(r'System (.+?) initialized in ([\d.]+)s')
STAMP_RE = re.compile(r'(?:^\[|"ts":")(\d{4}-\d\d-\d\d[ T]\d\d:\d\d:\d\d\.\d{3})')

# --- Win32 process counters -----------------------------------------------------------------------------------------------
k32 = ctypes.WinDLL('kernel32', use_last_error=True)
psapi = ctypes.WinDLL('psapi', use_last_error=True)


class PMC(ctypes.Structure):
    _fields_ = [('cb', wt.DWORD), ('PageFaultCount', wt.DWORD), ('PeakWorkingSetSize', ctypes.c_size_t),
                ('WorkingSetSize', ctypes.c_size_t), ('QuotaPeakPagedPoolUsage', ctypes.c_size_t),
                ('QuotaPagedPoolUsage', ctypes.c_size_t), ('QuotaPeakNonPagedPoolUsage', ctypes.c_size_t),
                ('QuotaNonPagedPoolUsage', ctypes.c_size_t), ('PagefileUsage', ctypes.c_size_t),
                ('PeakPagefileUsage', ctypes.c_size_t), ('PrivateUsage', ctypes.c_size_t)]


def ft(f):
    return (f.dwHighDateTime << 32 | f.dwLowDateTime) / 1e7


class Proc:
    def __init__(self, pid):
        self.h = k32.OpenProcess(0x1000 | 0x0010, False, pid)  # QUERY_LIMITED_INFORMATION | VM_READ
        if not self.h:
            raise OSError(f'OpenProcess({pid}) failed: {ctypes.get_last_error()}')
        c, e, kt, ut = wt.FILETIME(), wt.FILETIME(), wt.FILETIME(), wt.FILETIME()
        k32.GetProcessTimes(self.h, ctypes.byref(c), ctypes.byref(e), ctypes.byref(kt), ctypes.byref(ut))
        # FILETIME counts from 1601; to Unix seconds.
        self.created = ft(c) - 11644473600

    def sample(self):
        c, e, kt, ut = wt.FILETIME(), wt.FILETIME(), wt.FILETIME(), wt.FILETIME()
        k32.GetProcessTimes(self.h, ctypes.byref(c), ctypes.byref(e), ctypes.byref(kt), ctypes.byref(ut))
        m = PMC()
        m.cb = ctypes.sizeof(PMC)
        psapi.GetProcessMemoryInfo(self.h, ctypes.byref(m), m.cb)
        mb = 1 / 1048576
        return {'t': time.time() - self.created, 'cpu': ft(kt) + ft(ut), 'ws_mb': m.WorkingSetSize * mb,
                'peak_ws_mb': m.PeakWorkingSetSize * mb, 'private_mb': m.PrivateUsage * mb, 'peak_private_mb': m.PeakPagefileUsage * mb}


# --- BYOND topic ----------------------------------------------------------------------------------------------------------
def topic_packet(query):
    body = b'\x00' * 5 + ('?' + query).encode('utf-8') + b'\x00'
    return b'\x00\x83' + struct.pack('>H', len(body)) + body


def read_reply(s):
    head = b''
    while len(head) < 4:
        chunk = s.recv(4 - len(head))
        if not chunk:
            raise ConnectionError('closed before header')
        head += chunk
    size = struct.unpack('>H', head[2:4])[0]
    data = b''
    while len(data) < size:
        chunk = s.recv(size - len(data))
        if not chunk:
            break
        data += chunk
    kind, payload = data[:1], data[1:]
    if kind == b'\x2a':
        return str(struct.unpack('<f', payload[:4])[0])
    return payload.rstrip(b'\x00').decode('utf-8', 'replace')


def topic(port, query, timeout=20.0):
    with socket.create_connection(('127.0.0.1', port), timeout=timeout) as s:
        s.sendall(topic_packet(query))
        return read_reply(s)


# The serve probe: a localhost status query whose answer is text on both hosts once the world thread runs world/Topic.
# Not `?ping`: its answer is a number, which DreamDaemon sends but RustyDream (bworld net.rs) answered with no reply in the
# first measurement (the connection closed), so it would never mark RustyDream as serving.
SERVE_QUERY = 'kmticks&since=1000000000'


def serve_probe(port, created, result, stop):
    """Connect until the OS accepts, send SERVE_QUERY and wait for the reply however long the world takes; an empty or
    missing reply (a null answer, a closed connection) is tried again until the answer is text."""
    while not stop.is_set():
        try:
            s = socket.create_connection(('127.0.0.1', port), timeout=0.5)
        except OSError:
            time.sleep(0.1)
            continue
        result.setdefault('connect', time.time() - created)
        try:
            s.settimeout(None)
            s.sendall(topic_packet(SERVE_QUERY))
            reply = read_reply(s)
            if reply:
                result['serve'] = time.time() - created
                result['serve_reply'] = reply[:200]
                return
            result['empty_replies'] = result.get('empty_replies', 0) + 1
            time.sleep(0.1)
        except OSError as e:
            errors = result.setdefault('probe_errors', [])
            if len(errors) < 20:
                errors.append(f'{time.time() - created:.2f}: {e}')
            result['probe_error_count'] = result.get('probe_error_count', 0) + 1
            time.sleep(0.1)
        finally:
            s.close()


# --- log tailing ----------------------------------------------------------------------------------------------------------
class Tail:
    """Every new complete line of the files matching the globs, with the time it was first seen."""

    def __init__(self, globs):
        self.globs, self.pos, self.part = globs, {}, {}

    def poll(self):
        out = []
        for g in self.globs:
            for f in glob.glob(g, recursive=True):
                if os.path.isdir(f):
                    continue
                try:
                    with open(f, 'rb') as fh:
                        fh.seek(self.pos.get(f, 0))
                        data = fh.read()
                except OSError:
                    continue
                if not data:
                    continue
                self.pos[f] = self.pos.get(f, 0) + len(data)
                text = self.part.get(f, b'') + data
                *lines, rest = text.split(b'\n')
                self.part[f] = rest
                out += [(os.path.basename(f), l.decode('utf-8', 'replace').rstrip('\r')) for l in lines]
        return out


def line_time(line, seen, created):
    m = STAMP_RE.search(line)
    if m:
        try:
            # rust-g's formatted timestamp is local time.
            return datetime.datetime.fromisoformat(m.group(1).replace(' ', 'T')).timestamp() - created, 'stamp'
        except ValueError:
            pass
    return seen, 'arrival'


def cpu_at(samples, t):
    best = None
    for s in samples:
        if s['t'] <= t:
            best = s
        else:
            break
    return best


def kill_tree(pid):
    subprocess.run(['taskkill', '/PID', str(pid), '/T', '/F'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def machine_load():
    """CPU busy % of the whole machine over 1 s (GetSystemTimes)."""
    def times():
        i, k, u = wt.FILETIME(), wt.FILETIME(), wt.FILETIME()
        k32.GetSystemTimes(ctypes.byref(i), ctypes.byref(k), ctypes.byref(u))
        return ft(i), ft(k) + ft(u)
    i0, b0 = times()
    time.sleep(1)
    i1, b1 = times()
    return round(100 * (1 - (i1 - i0) / max(b1 - b0, 1e-9)), 1)


def one(a):
    if a.port == RESERVED_PORT:
        sys.exit('port 1337 is the user\'s server')
    out = os.path.join(ROOT, 'data', 'server-pair', a.tag)
    os.makedirs(out, exist_ok=True)
    logdir = f'server-pair-{a.tag}-{a.label}'
    shutil.rmtree(os.path.join(ROOT, 'data', 'logs', logdir), ignore_errors=True)
    params = f'log-directory={logdir}'
    if a.config_dir:
        params += f'&config-directory={a.config_dir}'
    stacks = os.path.join(out, f'{a.label}.stacks')
    if a.host == 'rd' and (a.profile_idle or a.init_profile):
        shutil.rmtree(stacks, ignore_errors=True)
    stdout_path = os.path.join(out, f'{a.label}.stdout')
    if a.host == 'dd':
        selflog = DMB[:-4] + '.log'
        try:
            os.remove(selflog)
        except FileNotFoundError:
            pass
        cmd = [DD, DMB, str(a.port), '-trusted', '-invisible', '-logself'] + (['-profile'] if a.init_profile else []) + ['-params', params]
        env = dict(os.environ)
        globs = [stdout_path, selflog]
    else:
        cmd = [os.path.join(RD_EX, 'explore.exe'), DMB]
        env = dict(os.environ, BWORLD_PORT=str(a.port), BWORLD_PARAMS=params, BWORLD_RSC=DMB[:-4] + '.rsc',
                   BWORLD_TIMEOUT=str(a.cap_s - 10))
        for k in ('BWORLD_REPLACE', 'BWORLD_AOT', 'BVM_PROFILE', 'BWORLD_MAX_TICK'):
            env.pop(k, None)
        if a.host == 'rd0':
            env['BWORLD_REPLACE'] = '0'
        if a.profile_idle or a.init_profile:
            # The sampled stack profiler (bvm stackprof.rs): from the start with --init-profile, else from world.Profile(PROFILE_START).
            env.update(BVM_PROFILE_STACKS=stacks, BVM_PROFILE_CENSUS='Profile' if a.profile_idle else 'Atoms', BWORLD_LIVE_EVERY='10')
            if a.init_profile:
                env['BVM_PROFILE'] = '1'
        globs = [stdout_path]
    globs.append(os.path.join(ROOT, 'data', 'logs', logdir, '**', '*'))
    load_before = machine_load()
    print('+', ' '.join(cmd), f'(params {params})', flush=True)
    with open(stdout_path, 'wb') as so:
        p = subprocess.Popen(cmd, env=env, stdout=so, stderr=subprocess.STDOUT, cwd=ROOT)
    proc = Proc(p.pid)
    created = proc.created
    print(f'{a.host}: pid {p.pid}', flush=True)
    tail = Tail(globs)
    samples, lines, marks, systems = [], [], {}, {}
    probe, stop = {}, threading.Event()
    threading.Thread(target=serve_probe, args=(a.port, created, probe, stop), daemon=True).start()
    window = None
    ticks, last_tick, tick_errors = {}, 0, []
    try:
        while True:
            s = proc.sample()
            samples.append(s)
            for name, l in tail.poll():
                t, how = line_time(l, s['t'], created)
                lines.append((round(t, 3), how, name, l[:300]))
                # A mark is the earliest time any copy of its line gives: the logger's stamp can be later than the event (lines
                # logged before the round's logs open are written, and stamped, when they open), the arrival is later by the poll.
                for key, text in (('boot', BOOT_MARK), ('init', INIT_MARK)):
                    if text in l and (key not in marks or t < marks[key]['t']):
                        marks[key] = {'t': t, 'how': how, 'line': l[:200]}
                m = SYSTEM_RE.search(l)
                if m and m.group(1) not in systems:
                    systems[m.group(1)] = float(m.group(2))
            if p.poll() is not None:
                print(f'{a.host}: the process exited ({p.returncode}) at {s["t"]:.1f} s', flush=True)
                break
            if a.init_profile and a.host == 'rd' and 'init' not in marks and s['t'] > a.cap_s - 90 and 'partial' not in probe:
                # A profiled production boot outlasts the cap: close the running window (the system being initialised, Atoms) through
                # world.Profile() so its samples are kept, then stop.
                probe['partial'] = s['t']
                print(f'{a.host}: no init by {s["t"]:.0f} s; dumping the open window', flush=True)
                save_topic(out, a, 'partial_mcprof', 'mcprof_dump')
                wait_windows(stacks, None, limit=75)
                break
            if s['t'] > a.cap_s:
                print(f'{a.host}: cap {a.cap_s} s', flush=True)
                break
            if 'init' in marks and window is None:
                window = {'start': s, 'boot_peak_ws_mb': s['peak_ws_mb'], 'boot_peak_private_mb': s['peak_private_mb'], 'last_poll': 0}
                print(f'{a.host}: init complete at {marks["init"]["t"]:.1f} s; idle window {a.idle} s', flush=True)
                if a.init_profile:
                    # The whole boot's profile: DreamDaemon writes <log dir>/profiler/mcprof-*.json, RustyDream a `Profile` window.
                    save_topic(out, a, 'init_mcprof', 'mcprof_dump')
                if a.profile_idle or a.systems_idle:
                    save_topic(out, a, 'idle_kmsystems_reset', 'kmsystems&reset=1')
                if a.profile_idle:
                    save_topic(out, a, 'idle_mcprof_start', 'mcprof_start')
                    # RustyDream: an empty window whose object census is the window's start.
                    save_topic(out, a, 'idle_mcprof_open', 'mcprof_dump')
            if window and s['t'] - window['last_poll'] >= 10:
                window['last_poll'] = s['t']
                try:
                    r = json.loads(topic(a.port, f'kmticks&since={last_tick}'))
                    for tid, u in zip(r.get('ticks', []), r.get('usage', [])):
                        if tid > window.get('first_tick_floor', -1):
                            ticks[tid] = u
                    if 'first_tick_floor' not in window:
                        # Ticks recorded before the window opened belong to the boot.
                        window['first_tick_floor'] = max(r.get('ticks') or [0])
                        for tid in list(ticks):
                            if tid <= window['first_tick_floor']:
                                del ticks[tid]
                        window['world_time_start'] = r.get('world_time_ds')
                    window['world_time_end'] = r.get('world_time_ds')
                    window['dd_cpu'] = r.get('cpu')
                    last_tick = max([last_tick] + list(r.get('ticks', [])))
                except (OSError, ValueError) as e:
                    tick_errors.append(f'{s["t"]:.1f}: {e}')
            if window and s['t'] - window['start']['t'] >= a.idle:
                window['end'] = s
                if a.profile_idle or a.systems_idle:
                    save_topic(out, a, 'idle_kmsystems', 'kmsystems')
                if a.profile_idle:
                    save_topic(out, a, 'idle_mcprof', 'mcprof_dump')
                    if a.host == 'rd':
                        wait_windows(stacks, 'Profile')
                break
            time.sleep(0.1)
    finally:
        stop.set()
        if p.poll() is None:
            kill_tree(p.pid)
        p.wait()
    load_after = machine_load()
    for k, m in marks.items():
        c = cpu_at(samples, m['t'])
        m['cpu'] = c['cpu'] if c else None
    for k in ('connect', 'serve'):
        if k in probe:
            c = cpu_at(samples, probe[k])
            marks[k] = {'t': probe[k], 'how': 'probe', 'cpu': c['cpu'] if c else None}
    res = {'host': a.host, 'label': a.label, 'cmd': cmd, 'params': params, 'port': a.port, 'machine_load_before_pct': load_before,
           'machine_load_after_pct': load_after, 'marks': marks, 'systems': systems, 'probe': probe,
           'boot_peak_ws_mb': samples[-1]['peak_ws_mb'] if samples else None}
    if window and 'end' in window and window['end']['t'] > window['start']['t']:
        st, en = window['start'], window['end']
        dt = en['t'] - st['t']
        usage = list(ticks.values())
        ntick = len(usage)
        # The world time the window covered, from the probe's first and last reads (deciseconds).
        wt_span = (window.get('world_time_end') or 0) - (window.get('world_time_start') or 0)
        lag_ms = (wt_span * 100 / ntick) if ntick and wt_span else None
        res['idle'] = {
            'seconds': dt, 'cpu_pct_one_core': 100 * (en['cpu'] - st['cpu']) / dt, 'ticks': ntick,
            'world_time_s': wt_span / 10 if wt_span else None, 'tick_lag_ms': lag_ms,
            'mean_usage_pct': statistics.mean(usage) if usage else None,
            'mean_tick_ms': statistics.mean(usage) * lag_ms / 100 if usage and lag_ms else None,
            'overruns': sum(1 for u in usage if u > 100), 'game_cpu_last': window.get('dd_cpu'),
            'ws_start_mb': st['ws_mb'], 'ws_end_mb': en['ws_mb'], 'private_start_mb': st['private_mb'], 'private_end_mb': en['private_mb'],
            'boot_peak_ws_mb': window['boot_peak_ws_mb'], 'boot_peak_private_mb': window['boot_peak_private_mb'], 'kmticks_errors': tick_errors,
        }
        res['boot_peak_ws_mb'] = window['boot_peak_ws_mb']
    with open(os.path.join(out, f'{a.label}.json'), 'w', encoding='utf-8') as f:
        json.dump(res, f, indent=1)
    with open(os.path.join(out, f'{a.label}.lines.tsv'), 'w', encoding='utf-8') as f:
        for row in lines:
            f.write('\t'.join(map(str, row)) + '\n')
    with open(os.path.join(out, f'{a.label}.samples.jsonl'), 'w', encoding='utf-8') as f:
        for s in samples[::10]:
            f.write(json.dumps(s) + '\n')
    print(json.dumps({k: res[k] for k in ('marks', 'idle') if k in res}, indent=1), flush=True)


def wait_windows(stacks, census, limit=240):
    """RustyDream writes a window after the slice that asked for it, the object census last: wait until every window listed in
    windows.tsv has its files (a large window takes a minute to write)."""
    t0 = time.time()
    while time.time() - t0 < limit:
        try:
            names = [l.split('\t')[:2] for l in open(os.path.join(stacks, 'windows.tsv'), encoding='utf-8')]
        except OSError:
            names = []
        done = all(os.path.exists(os.path.join(stacks, f'{n}-{w}.ext.tsv')) and
                   (w != census or os.path.exists(os.path.join(stacks, f'{n}-{w}.objects.tsv'))) for n, w in names)
        if names and done:
            time.sleep(1)
            return
        time.sleep(1)


def save_topic(out, a, name, query):
    """Ask the world a localhost diagnostic probe (code/world/world.dm) and keep the answer as <out>/<label>.<name>.txt."""
    try:
        reply = topic(a.port, query, timeout=120)
    except OSError as e:
        reply = f'error: {e}'
    with open(os.path.join(out, f'{a.label}.{name}.txt'), 'w', encoding='utf-8') as f:
        f.write(reply)


def pair(a):
    for i in range(a.first, a.first + a.pairs):
        for host, side in (('dd', 'DD'), ('rd', 'RD')) + ((('rd0', 'RD0'),) if a.off else ()):
            label = f'{side}{i}'
            cmd = [BASH, 'tools/machine_slots.sh', 'run', 'test_world', '--label', f'server-pair {a.tag} {label}', '--',
                   sys.executable, os.path.abspath(__file__), 'one', '--host', host, '--label', label, '--tag', a.tag,
                   '--port', str(a.port), '--idle', str(a.idle), '--cap-s', str(a.cap_s)]
            cmd += (['--config-dir', a.config_dir] if a.config_dir else []) + (['--profile-idle'] if a.profile_idle else []) + (['--systems-idle'] if a.systems_idle else []) \
                + (['--init-profile'] if a.init_profile else [])
            print('+', ' '.join(cmd), flush=True)
            subprocess.run(cmd, cwd=ROOT)


def table(a):
    runs = {'dd': [], 'rd': [], 'rd0': []}
    for f in sorted(glob.glob(os.path.join(a.dir, '*.json'))):
        r = json.load(open(f, encoding='utf-8'))
        runs[r['host']].append(r)

    def vals(host, fn):
        out = []
        for r in runs[host]:
            try:
                v = fn(r)
            except (KeyError, TypeError):
                v = None
            if v is not None:
                out.append(v)
        return out

    def cell(v):
        if not v:
            return 'n/a'
        return f'{statistics.median(v):.2f} ({min(v):.2f}-{max(v):.2f}, n={len(v)})'

    def ratio(d, r):
        return f'{statistics.median(r) / statistics.median(d):.2f}' if d and r and statistics.median(d) else 'n/a'

    rows = [
        ('boot wall s', lambda r: r['marks']['boot']['t']), ('boot CPU s', lambda r: r['marks']['boot']['cpu']),
        ('init wall s', lambda r: r['marks']['init']['t']), ('init CPU s', lambda r: r['marks']['init']['cpu']),
        ('serve wall s', lambda r: r['marks']['serve']['t']), ('serve CPU s', lambda r: r['marks']['serve']['cpu']),
        ('TCP connect wall s', lambda r: r['marks']['connect']['t']),
        ('idle CPU % of a core', lambda r: r['idle']['cpu_pct_one_core']), ('idle ticks', lambda r: r['idle']['ticks']),
        ('idle world time s', lambda r: r['idle']['world_time_s']),
        ('idle tick lag ms', lambda r: r['idle']['tick_lag_ms']), ('idle mean usage %', lambda r: r['idle']['mean_usage_pct']),
        ('idle mean tick ms', lambda r: r['idle']['mean_tick_ms']), ('idle overruns', lambda r: r['idle']['overruns']),
        ('working set start MB', lambda r: r['idle']['ws_start_mb']), ('working set end MB', lambda r: r['idle']['ws_end_mb']),
        ('private start MB', lambda r: r['idle']['private_start_mb']), ('private end MB', lambda r: r['idle']['private_end_mb']),
        ('peak working set in boot MB', lambda r: r['idle']['boot_peak_ws_mb']),
        ('peak private in boot MB', lambda r: r['idle']['boot_peak_private_mb']),
        ('machine load before %', lambda r: r['machine_load_before_pct']), ('machine load after %', lambda r: r['machine_load_after_pct']),
    ]
    off = bool(runs['rd0'])
    print('| row | DreamDaemon | RustyDream | RD/DD |' + (' RustyDream, replacements off | RD/RD0 |' if off else ''))
    print('|---|---:|---:|---:|' + ('---:|---:|' if off else ''))
    for name, fn in rows:
        d, r = vals('dd', fn), vals('rd', fn)
        extra = f' {cell(vals("rd0", fn))} | {ratio(vals("rd0", fn), r)} |' if off else ''
        print(f'| {name} | {cell(d)} | {cell(r)} | {ratio(d, r)} |' + extra)
    names = {}
    for r in runs['dd']:
        for k, v in r['systems'].items():
            names.setdefault(k, []).append(v)
    top = sorted(names, key=lambda k: -statistics.median(names[k]))[:a.top]
    print('\n| system (s) | DreamDaemon | RustyDream | RD/DD |' + (' RustyDream, replacements off | RD/RD0 |' if off else ''))
    print('|---|---:|---:|---:|' + ('---:|---:|' if off else ''))
    for k in top:
        d, r = vals('dd', lambda x: x['systems'][k]), vals('rd', lambda x: x['systems'][k])
        r0 = vals('rd0', lambda x: x['systems'][k])
        extra = f' {cell(r0)} | {ratio(r0, r)} |' if off else ''
        print(f'| {k} | {cell(d)} | {cell(r)} | {ratio(d, r)} |' + extra)


def leaf_group(leaf, hostnames):
    """The cause a sampled leaf belongs to: what kind of instruction ran (the window's leaves are `fast:<op>` / `op:<op>`)."""
    op = leaf.split(':', 1)[-1]
    if op in hostnames:
        return 'host built-in'
    if op in ('New', 'NewArgList', 'NewImageArgs', 'Del', 'DelObj'):
        return 'object new/del'
    if re.search(r'List|Index|Append|Remove|Iter|Length|Copy|In$|Assoc', op):
        return 'list ops'
    if re.search(r'Format|Text|Str|Concat|Add.*Str|Append.*Str', op):
        return 'string ops'
    if re.search(r'Call|Ret|End|Parent|Spawn|Sleep', op):
        return 'calls/returns'
    if re.search(r'GetVar|SetVar|Field|Dot|Arg|Local|Global|Src', op):
        return 'var read/write'
    return 'other interpreter ops'


def profile(a):
    """Self/total time by proc and time by cause for the named windows of a stack-profile dir (bworld stackdump.rs), the object
    census difference between two windows, and the DreamDaemon world.Profile() JSON beside it."""
    d = a.stacks
    procs = {}
    for line in open(os.path.join(d, 'procs.tsv'), encoding='utf-8', errors='replace'):
        p = line.rstrip('\n').split('\t')
        procs[int(p[0])] = p[1]
    windows = [l.rstrip('\n').split('\t') for l in open(os.path.join(d, 'windows.tsv'), encoding='utf-8')]
    pick = [w for w in windows if (not a.windows or w[1] in a.windows.split(',') or w[0] in a.windows.split(','))]
    hostnames = set()
    for f in glob.glob(os.path.join(d, '*.host.tsv')):
        for line in open(f, encoding='utf-8'):
            hostnames.add(line.split('\t')[1])
    # Host built-ins are timed on every run (<window>.host.tsv), the rest one instruction in 64 and scaled: a rare long built-in
    # (a Verdigris frame) caught by a sample is charged 64 times its run. Each host op's sampled time is scaled to its exact time.
    exact = {}
    paths = []
    for n, name, w_s, _ in pick:
        base = os.path.join(d, f'{n}-{re.sub(r"[^A-Za-z0-9]", "_", name)}')
        paths.append(base + '.stacks.tsv')
        if os.path.exists(base + '.host.tsv'):
            for line in open(base + '.host.tsv', encoding='utf-8'):
                f = line.rstrip('\n').split('\t')
                exact[f[1]] = exact.get(f[1], 0) + int(f[2])
    paths = [x for x in paths if os.path.exists(x)]

    def rows():
        for path in paths:
            for line in open(path, encoding='utf-8', errors='replace'):
                ns, smp, atom, frames = line.rstrip('\n').split('\t')
                parts = re.split(r'[;>]', frames)
                yield max(0, int(ns) - int(smp) * 32 * 64), parts[-1], parts[:-1]
    sampled_host = {}
    for ns, leaf, _ in rows():
        op = leaf.split(':', 1)[-1]
        if op in exact:
            sampled_host[op] = sampled_host.get(op, 0) + ns
    scale = {op: exact[op] / v for op, v in sampled_host.items() if v}
    self_ns, total_ns, groups, leaves = {}, {}, {}, {}
    all_ns = 0
    wall = sum(float(w[2]) for w in pick)
    print(f'host built-ins: {sum(sampled_host.values()) / 1e9:.2f} s sampled, {sum(exact.values()) / 1e9:.2f} s exact '
          f'(scaled to exact below); largest: ' + ', '.join(f'{op} {exact[op] / 1e9:.2f} s exact / {sampled_host.get(op, 0) / 1e9:.2f} sampled'
                                                           for op in sorted(exact, key=lambda o: -exact[o])[:6]))
    for ns, leaf, fr in rows():
        op = leaf.split(':', 1)[-1]
        if op in scale:
            ns = int(ns * scale[op])
        fr = [int(x) for x in fr if x]
        all_ns += ns
        g = leaf_group(leaf, hostnames)
        groups[g] = groups.get(g, 0) + ns
        leaves[leaf] = leaves.get(leaf, 0) + ns
        if fr:
            self_ns[fr[-1]] = self_ns.get(fr[-1], 0) + ns
            for p in set(fr):
                total_ns[p] = total_ns.get(p, 0) + ns
    print(f'windows {[w[0] + " " + w[1] for w in pick]}: {wall:.1f} s wall, {all_ns / 1e9:.2f} s in the VM (sampled, host built-ins exact)\n')
    print('| cause | sampled s | share |\n|---|---:|---:|')
    for g, ns in sorted(groups.items(), key=lambda x: -x[1]):
        print(f'| {g} | {ns / 1e9:.2f} | {100 * ns / max(all_ns, 1):.1f} % |')
    print('\n| leaf | sampled s |\n|---|---:|')
    for l, ns in sorted(leaves.items(), key=lambda x: -x[1])[:a.top // 2]:
        print(f'| `{l}` | {ns / 1e9:.2f} |')
    dd = {}
    if a.dd:
        for row in json.load(open(a.dd, encoding='utf-8')):
            dd[row['name']] = row
    print(f'\nTop {a.top} by self time (RustyDream sampled s; DreamDaemon world.Profile self/total s of the same proc):\n')
    print('| # | proc | RD self | RD total | DD self | DD total |\n|---:|---|---:|---:|---:|---:|')
    for i, (p, ns) in enumerate(sorted(self_ns.items(), key=lambda x: -x[1])[:a.top], 1):
        name = procs.get(p, f'#{p}').split(' #')[0]
        r = dd.get(name, {})
        print(f'| {i} | `{name}` | {ns / 1e9:.2f} | {total_ns.get(p, 0) / 1e9:.2f} | {r.get("self", "-")} | {r.get("total", "-")} |')
    print(f'\nTop {a.top} by total time:\n')
    print('| # | proc | RD total | RD self | DD total | DD self |\n|---:|---|---:|---:|---:|---:|')
    for i, (p, ns) in enumerate(sorted(total_ns.items(), key=lambda x: -x[1])[:a.top], 1):
        name = procs.get(p, f'#{p}').split(' #')[0]
        r = dd.get(name, {})
        print(f'| {i} | `{name}` | {ns / 1e9:.2f} | {self_ns.get(p, 0) / 1e9:.2f} | {r.get("total", "-")} | {r.get("self", "-")} |')
    if dd:
        print(f'\nDreamDaemon top {a.top} by self:\n')
        print('| # | proc | DD self | DD total | calls |\n|---:|---|---:|---:|---:|')
        for i, r in enumerate(sorted(dd.values(), key=lambda r: -r.get('self', 0))[:a.top], 1):
            print(f'| {i} | `{r["name"]}` | {r.get("self")} | {r.get("total")} | {r.get("calls")} |')
    if a.covered:
        # The DM bodies the Rust replacements cover (`runtime/crates/game-fast/replacements.lock` `body` and `body@<build>` lines):
        # their self time is what the replacements take over when they install (an upper bound on the gain: the Rust still costs
        # something).
        names = {l.split()[1] for l in open(a.covered, encoding='utf-8') if l.startswith(('  body ', '  body@'))}
        rd_cov = sum(ns for p, ns in self_ns.items() if procs.get(p, '').split(' #')[0] in names)
        dd_cov = sum(r.get('self', 0) for n, r in dd.items() if n in names)
        print(f'\nReplacement-covered bodies ({len(names)}): RustyDream self {rd_cov / 1e9:.2f} s of {all_ns / 1e9:.2f} s sampled; '
              f'DreamDaemon self {dd_cov:.2f} s\n')
        print('| body | RD self | DD self |\n|---|---:|---:|')
        rows = {}
        for p, ns in self_ns.items():
            n = procs.get(p, '').split(' #')[0]
            if n in names:
                rows[n] = rows.get(n, 0) + ns
        for n, ns in sorted(rows.items(), key=lambda x: -x[1]):
            print(f'| `{n}` | {ns / 1e9:.2f} | {dd.get(n, {}).get("self", "-")} |')
    census = [os.path.join(d, f'{w[0]}-{w[1]}.objects.tsv') for w in windows]
    census = [c for c in census if os.path.exists(c)]
    if len(census) >= 2:
        def load(c):
            out = {}
            for line in open(c, encoding='utf-8', errors='replace'):
                t, n = line.rstrip('\n').rsplit('\t', 1)
                out[t] = int(n)
            return out
        c0, c1 = load(census[0]), load(census[-1])
        diff = sorted(((t, c1.get(t, 0) - c0.get(t, 0)) for t in set(c0) | set(c1)), key=lambda x: -abs(x[1]))
        print(f'\nObjects: {sum(c0.values())} -> {sum(c1.values())} ({os.path.basename(census[0])} -> {os.path.basename(census[-1])}); '
              f'largest changes:\n\n| type | start | end | change |\n|---|---:|---:|---:|')
        for t, dv in diff[:a.top // 2]:
            print(f'| `{t}` | {c0.get(t, 0)} | {c1.get(t, 0)} | {dv:+d} |')


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest='cmd', required=True)
    for name in ('one', 'pair'):
        p = sub.add_parser(name)
        p.add_argument('--tag', required=True)
        p.add_argument('--port', type=int, default=47811)
        p.add_argument('--idle', type=int, default=120)
        p.add_argument('--cap-s', type=int, default=590)
        p.add_argument('--config-dir', help='the world param config-directory (e.g. a config.txt with RESUME_AFTER_INITIALIZATIONS: '
                       'DreamDaemon then stays awake with no client, as a production config does)')
        p.add_argument('--systems-idle', action='store_true', help='the idle window\'s per-system kernel accounting only '
                       '(kmsystems reset at its start, read at its end), no profiler')
        p.add_argument('--profile-idle', action='store_true', help='profile the idle window: kmsystems reset/read and '
                       'mcprof_start/mcprof_dump probes at its ends (RustyDream: stack windows in <out>/<label>.stacks)')
        p.add_argument('--init-profile', action='store_true', help='profile the boot: DreamDaemon -profile, RustyDream BVM_PROFILE=1; '
                       'mcprof_dump at init complete (needs AUTO_PROFILE in --config-dir, else the game stops the profiler)')
        if name == 'one':
            p.add_argument('--host', choices=['dd', 'rd', 'rd0'], required=True)
            p.add_argument('--label', required=True)
        else:
            p.add_argument('--pairs', type=int, default=3)
            p.add_argument('--first', type=int, default=1, help='number of the first pair (to run the pairs in several calls)')
            p.add_argument('--off', action='store_true', help='also boot RustyDream with the replacements off (host rd0) each round')
    pr = sub.add_parser('profile', help='tables of a RustyDream stack-profile dir, beside a DreamDaemon world.Profile JSON')
    pr.add_argument('stacks')
    pr.add_argument('--windows', help='window numbers or names, comma-separated (default all)')
    pr.add_argument('--dd', help='DreamDaemon world.Profile(PROFILE_REFRESH, format = "json") file')
    pr.add_argument('--top', type=int, default=40)
    pr.add_argument('--covered', help='the replacement lock: the self time of the DM bodies it covers')
    t = sub.add_parser('table')
    t.add_argument('dir')
    t.add_argument('--top', type=int, default=6)
    a = ap.parse_args()
    if getattr(a, 'cap_s', 0) > 600:
        sys.exit('--cap-s is at most 600')
    {'one': one, 'pair': pair, 'table': table, 'profile': profile}[a.cmd](a)


if __name__ == '__main__':
    main()
