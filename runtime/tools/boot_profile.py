#!/usr/bin/env python3
"""Boot profile tables (runtime/docs/boot_profile.md) from one profiled bworld boot and one DreamDaemon boot.

    python3 runtime/tools/boot_profile.py <stacks dir> --ours <explore stderr+stdout log> --dd <DreamDaemon log dir> [--out tables.md]

<stacks dir> is what `BVM_PROFILE=1 BVM_PROFILE_STACKS=<dir>` wrote (bworld `stackdump.rs`). The DreamDaemon log dir is a focused
run's `data/logs/<run>` (its `world.log` / `runtime.log` hold the `System X initialized in` lines; `boot_profile.json` is the
`world.Profile` dump the harness writes at suite start when the world param `boot_profile=1` is set).

Self time is the innermost proc's own instructions: the decoded forms (`interp`) and the generic-path core opcodes. Built-in time
(host-class opcodes, `new` included, nested DM calls taken out) is a separate column. Total time is every sample with the proc
anywhere on the stack (counted once per sample). Estimated ns: one instruction in 64 is timed, times 64.
"""
import argparse
import collections
import glob
import json
import os
import re
import sys

HOST_OPS = None


def load_windows(d):
    rows = []
    for line in open(os.path.join(d, 'windows.tsv'), encoding='utf-8'):
        n, name, wall, at = line.rstrip('\n').split('\t')
        rows.append((n, name, float(wall), float(at)))
    return rows


def load_procs(d):
    procs = {}
    for line in open(os.path.join(d, 'procs.tsv'), encoding='utf-8', errors='replace'):
        p = line.rstrip('\n').split('\t')
        procs[int(p[0])] = (p[1], p[2], int(p[3] or 0))
    return procs


TIMER_BIAS_NS = 32


def read_stacks(path):
    """Yield (ns, samples, atom_type, [frames], leaf). The timer's bias (one clock read inside every timed interval,
    `--timer-bias-ns`) is taken off each sample: est_ns - samples * bias * 64."""
    for line in open(path, encoding='utf-8', errors='replace'):
        ns, samples, atom, frames = line.rstrip('\n').split('\t')
        parts = re.split(r'[;>]', frames)
        leaf = parts[-1]
        procs = [int(x) for x in parts[:-1] if x]
        ns, samples = int(ns), int(samples)
        yield max(0, ns - samples * TIMER_BIAS_NS * 64), samples, atom, procs, leaf


def host_op_names(d):
    names = set()
    for f in glob.glob(os.path.join(d, '*.host.tsv')):
        for line in open(f, encoding='utf-8'):
            names.add(line.split('\t')[1])
    return names


def window_files(d, windows, upto):
    out = []
    for n, name, _, _ in windows:
        out.append((n, name, os.path.join(d, f'{n}-{re.sub(r"[^A-Za-z0-9]", "_", name)}')))
        if name == upto:
            break
    return out


def sys_times(text):
    out = collections.OrderedDict()
    for m in re.finditer(r'System (.+?) initialized in ([\d.]+)s', text):
        out.setdefault(m.group(1), float(m.group(2)))
    return out


def median_times(texts):
    runs = [sys_times(t) for t in texts]
    out = collections.OrderedDict()
    for r in runs:
        for n in r:
            vals = sorted(x[n] for x in runs if n in x)
            out[n] = vals[len(vals) // 2]
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('stacks')
    ap.add_argument('--ours', required=True)
    ap.add_argument('--ours-plain', help='unprofiled boot logs of the same binary, comma-separated (medians per system)')
    ap.add_argument('--dd', required=True, help='DreamDaemon log dirs, comma-separated (medians per system)')
    ap.add_argument('--dd-profile', help='the DreamDaemon log dir holding boot_profile.json (default: the first --dd)')
    ap.add_argument('--timer-bias-ns', type=int, default=32, help='clock-read bias per timed instruction (half the measured now()+elapsed() pair; the profile prints the pair)')
    ap.add_argument('--out')
    a = ap.parse_args()
    global TIMER_BIAS_NS
    TIMER_BIAS_NS = a.timer_bias_ns
    d = a.stacks
    windows = load_windows(d)
    procs = load_procs(d)
    hostnames = host_op_names(d)
    label = lambda p: procs.get(p, (f'#{p}', '', 0))[0]
    out = []
    w = out.append

    # ---- 1. per system
    ours = sys_times(open(a.ours, encoding='utf-8', errors='replace').read())
    plain = median_times([open(f, encoding='utf-8', errors='replace').read() for f in a.ours_plain.split(',')]) if a.ours_plain else {}
    texts = []
    for dd_dir in a.dd.split(','):
        t = ''
        for f in ('world.log', 'runtime.log'):
            p = os.path.join(dd_dir, f)
            if os.path.exists(p):
                t += open(p, encoding='utf-8', errors='replace').read()
        texts.append(t)
    dd = median_times(texts)
    a.dd = a.dd.split(',')[0] if not a.dd_profile else a.dd_profile
    names = list(dict.fromkeys(list(ours) + list(dd) + list(plain)))
    key = (lambda n: -plain.get(n, ours.get(n, 0))) if plain else (lambda n: -ours.get(n, 0))
    names.sort(key=key)
    w(f'### 1. Per system ({len(names)} systems)\n')
    if plain:
        w('| # | System | ours s | ours profiled s | DreamDaemon s | ours / DD |')
        w('|---:|---|---:|---:|---:|---:|')
    else:
        w('| # | System | ours s | DreamDaemon s | ours / DD |')
        w('|---:|---|---:|---:|---:|')
    tot = [0.0, 0.0, 0.0]
    for i, n in enumerate(names, 1):
        o, p_, dv = plain.get(n) if plain else ours.get(n), ours.get(n), dd.get(n)
        r = f'{o / dv:.2f}' if o is not None and dv else '-'
        f = lambda x: '-' if x is None else f'{x:.2f}'
        tot[0] += o or 0
        tot[1] += p_ or 0
        tot[2] += dv or 0
        if plain:
            w(f'| {i} | {n} | {f(o)} | {f(p_)} | {f(dv)} | {r} |')
        else:
            w(f'| {i} | {n} | {f(o)} | {f(dv)} | {r} |')
    if plain:
        w(f'| | **sum** | {tot[0]:.2f} | {tot[1]:.2f} | {tot[2]:.2f} | {tot[0] / max(tot[2], 1e-9):.2f} |')
    else:
        w(f'| | **sum** | {tot[0]:.2f} | {tot[2]:.2f} | {tot[0] / max(tot[2], 1e-9):.2f} |')
    w('')

    # ---- 2. per proc, whole boot (to init complete)
    files = window_files(d, windows, '_init_complete')
    self_ns = collections.Counter()
    bi_ns = collections.Counter()
    total_ns = collections.Counter()
    calls = collections.Counter()
    leaf_ns = collections.Counter()
    leaf_samples = collections.Counter()
    all_ns = 0
    atoms_rows = []
    for n, name, base in files:
        if os.path.exists(base + '.calls.tsv'):
            for line in open(base + '.calls.tsv'):
                p, c = line.split('\t')
                calls[int(p)] += int(c)
        if not os.path.exists(base + '.stacks.tsv'):
            continue
        for ns, smp, atom, fr, leaf in read_stacks(base + '.stacks.tsv'):
            all_ns += ns
            leaf_ns[leaf] += ns
            leaf_samples[leaf] += smp
            if fr:
                inner = fr[-1]
                if leaf.split(':', 1)[-1] in hostnames:
                    bi_ns[inner] += ns
                else:
                    self_ns[inner] += ns
                for p in set(fr):
                    total_ns[p] += ns
            if name == 'Atoms':
                atoms_rows.append((ns, smp, atom, fr, leaf))
    w(f'### 2. Per DM proc, whole boot to "Initializations complete" ({all_ns / 1e9:.2f} s sampled in the VM)\n')
    w('Top 60 by self time (own instructions; built-ins it ran in their own column):\n')
    w('| # | Proc | self s | built-ins s | total s | calls | self us/call |')
    w('|---:|---|---:|---:|---:|---:|---:|')
    for i, (p, ns) in enumerate(self_ns.most_common(60), 1):
        c = calls.get(p, 0)
        w(f'| {i} | `{label(p)}` | {ns / 1e9:.3f} | {bi_ns[p] / 1e9:.3f} | {total_ns[p] / 1e9:.3f} | {c} | {ns / 1e3 / c if c else 0:.2f} |')
    w('\nTop 60 by total time (every sample with the proc on the stack):\n')
    w('| # | Proc | total s | self s | calls | total us/call |')
    w('|---:|---|---:|---:|---:|---:|')
    for i, (p, ns) in enumerate(total_ns.most_common(60), 1):
        c = calls.get(p, 0)
        w(f'| {i} | `{label(p)}` | {ns / 1e9:.3f} | {self_ns[p] / 1e9:.3f} | {c} | {ns / 1e3 / c if c else 0:.1f} |')
    # Spread: how much self time is in procs with under 1 % / 0.1 % of the boot each.
    tot_self = sum(self_ns.values()) + sum(bi_ns.values())
    own = collections.Counter()
    for p in set(self_ns) | set(bi_ns):
        own[p] = self_ns[p] + bi_ns[p]
    ranked = [v for _, v in own.most_common()]
    def share(k):
        return sum(ranked[:k]) / max(tot_self, 1)
    small = sum(v for v in ranked if v < 0.001 * tot_self) / max(tot_self, 1)
    w(f'\nSpread: the top 10 procs hold {100 * share(10):.1f} % of own time (self + built-ins), the top 60 {100 * share(60):.1f} %, '
      f'the top 200 {100 * share(200):.1f} %; procs each under 0.1 % of the boot hold {100 * small:.1f} % ({len(ranked)} procs sampled).\n')

    # DreamDaemon profile
    bp = os.path.join(a.dd, 'boot_profile.json')
    if os.path.exists(bp):
        rows = json.load(open(bp, encoding='utf-8', errors='replace'))
        w('DreamDaemon `world.Profile` at suite start (`boot_profile=1`; includes the boot, profiler on from launch):\n')
        w('| # | Proc | self s | total s | calls |')
        w('|---:|---|---:|---:|---:|')
        for i, r in enumerate(sorted(rows, key=lambda r: -float(r.get('self', 0)))[:60], 1):
            w(f'| {i} | `{r.get("name")}` | {float(r.get("self", 0)):.3f} | {float(r.get("total", 0)):.3f} | {r.get("calls")} |')
        w('\nDreamDaemon top 60 by total:\n')
        w('| # | Proc | total s | self s | calls |')
        w('|---:|---|---:|---:|---:|')
        for i, r in enumerate(sorted(rows, key=lambda r: -float(r.get('total', 0)))[:60], 1):
            w(f'| {i} | `{r.get("name")}` | {float(r.get("total", 0)):.3f} | {float(r.get("self", 0)):.3f} | {r.get("calls")} |')
        w('')
    else:
        w('DreamDaemon profile: missing (no boot_profile.json in the run).\n')

    # ---- 3. built-ins and host operations
    host = collections.defaultdict(lambda: [0, 0, 0])
    gen = collections.Counter()
    ext = collections.defaultdict(lambda: [0, 0, 0])
    for n, name, base in files:
        for suf, tgt in (('.host.tsv', host),):
            if os.path.exists(base + suf):
                for line in open(base + suf):
                    op, nm, o, c, al = line.rstrip('\n').split('\t')
                    host[nm][0] += int(o)
                    host[nm][1] += int(c)
                    host[nm][2] += int(al)
        if os.path.exists(base + '.generic.tsv'):
            for line in open(base + '.generic.tsv'):
                op, nm, runs = line.rstrip('\n').split('\t')
                gen[nm] += int(runs)
        if os.path.exists(base + '.ext.tsv'):
            for line in open(base + '.ext.tsv'):
                f, c, cv, cl = line.rstrip('\n').split('\t')
                ext[f][0] += int(c)
                ext[f][1] += int(cv)
                ext[f][2] += int(cl)
    rows = []
    for nm, (o, c, al) in host.items():
        rows.append((o, nm, c, al, 'host, timed every run'))
    for leaf, ns in leaf_ns.items():
        kind, _, nm = leaf.partition(':')
        if nm in host:
            continue
        if kind == 'op':
            rows.append((ns, nm, gen.get(nm, 0), ns, 'core, generic path, sampled'))
        elif kind == 'fast':
            rows.append((ns, nm + ' (decoded)', leaf_samples[leaf] * 64, ns, 'decoded form, sampled; runs estimated'))
    rows.sort(reverse=True)
    w('### 3. Built-ins and host operations, whole boot to init complete\n')
    w('| # | Operation | own s | calls / runs | with nested DM s | how measured |')
    w('|---:|---|---:|---:|---:|---|')
    for i, (o, nm, c, al, how) in enumerate(rows[:40], 1):
        w(f'| {i} | `{nm}` | {o / 1e9:.3f} | {c} | {al / 1e9:.3f} | {how} |')
    w('\nNative library calls (FFI crossing = argument and result conversion; work = inside the bind):\n')
    w('| # | Function | calls | crossing s | work s | crossing us/call |')
    w('|---:|---|---:|---:|---:|---:|')
    for i, (f, (c, cv, cl)) in enumerate(sorted(ext.items(), key=lambda e: -(e[1][1] + e[1][2]))[:30], 1):
        w(f'| {i} | `{f}` | {c} | {cv / 1e9:.4f} | {cl / 1e9:.4f} | {cv / 1e3 / c:.2f} |')
    w('')

    # ---- 4. Atoms split
    if atoms_rows:
        atoms_ns = sum(r[0] for r in atoms_rows)
        cat = collections.Counter()
        cat_proc = collections.defaultdict(collections.Counter)
        by_type = collections.Counter()
        for ns, smp, atom, fr, leaf in atoms_rows:
            c = classify(fr, leaf, procs, hostnames)
            cat[c] += ns
            if fr:
                cat_proc[c][fr[-1]] += ns
            by_type[atom] += ns
        w(f'### 4. Atoms phase split ({atoms_ns / 1e9:.2f} s sampled in the VM)\n')
        w('| Part | s | % | top procs (self) |')
        w('|---|---:|---:|---|')
        for c, ns in cat.most_common():
            tops = ', '.join(f'`{label(p)}` {v / 1e9:.2f}' for p, v in cat_proc[c].most_common(4))
            w(f'| {c} | {ns / 1e9:.2f} | {100 * ns / atoms_ns:.1f} | {tops} |')
        roots = collections.Counter()
        for t, ns in by_type.items():
            roots['(no atom on the stack)' if t == '-' else '/' + t.split('/')[1] + ('/' + t.split('/')[2] if t.startswith('/obj/') or t.startswith('/turf/') and len(t.split('/')) > 2 else '')] += ns
        w('\nBy the atom being set up (outermost frame whose `src` is an atom), grouped by root type:\n')
        w('| Root | s | % |')
        w('|---|---:|---:|')
        for r, ns in roots.most_common(15):
            w(f'| `{r}` | {ns / 1e9:.2f} | {100 * ns / atoms_ns:.1f} |')
        counts = {}
        for f in glob.glob(os.path.join(d, '*-Atoms.objects.tsv')):
            for line in open(f, encoding='utf-8', errors='replace'):
                t, c = line.rstrip('\n').split('\t')
                counts[t] = int(c)
        w('\nPer atom type (samples under a frame whose `src` is an atom, outermost such frame; instances = live objects of the exact type at the window end):\n')
        w('| # | Type | total s | instances | mean us |')
        w('|---:|---|---:|---:|---:|')
        for i, (t, ns) in enumerate(by_type.most_common(41), 1):
            c = counts.get(t, 0)
            w(f'| {i} | `{t}` | {ns / 1e9:.3f} | {c} | {ns / 1e3 / c if c else 0:.1f} |')
        w('')
    text = '\n'.join(out)
    if a.out:
        open(a.out, 'w', encoding='utf-8').write(text)
    print(text)


TYPE_BUILD = re.compile(r'(_type_build|table_build|build_own_table|compiled_entries|_type_enrols|plan_of$|type_trait|table_compile|table_hook_flags|stat_table_needs_init|link_entries_for|own_validate_table|xform_compile|entry_make|entry_signature|entry_value_signature|entry_flatten|static_)')
LOOK = re.compile(r'(look|draw|appearance|overlay|icon|glow|sprite)', re.I)


def category(lab, f):
    """The Atoms-split part one frame belongs to, or None. Checked innermost frame first: the first hit names the sample."""
    if f.startswith('code/tests/'):
        return 'test-build checks (UNIT_TESTS code, absent in production)'
    if f.startswith('code/engine/present/') or f.endswith('look_stamp.dm') or f.endswith('draw_queue.dm') or LOOK.search(lab.split('/')[-1] if '/' in lab else lab):
        return 'appearance and look'
    if f.startswith(('code/engine/', 'code/library/capabilities/', 'code/library/lifecycle/')):
        name = lab.split(' #')[0].split('/')[-1]
        if TYPE_BUILD.search(name):
            return 'declare layer: per-type tables (built on first use)'
        return 'declare layer: per-instance entry setup and change tracking'
    if f.endswith('atoms_init.dm'):
        return 'atoms loop itself (InitAtom, CreateAtoms, ctor rows)'
    return None


def classify(fr, leaf, procs, hostnames):
    if leaf in ('op:New', 'fast:New'):
        return 'object creation (`new` itself)'
    for p in reversed(fr):
        lab, f, _ = procs.get(p, ('', '', 0))
        c = category(lab, f.replace('\\', '/'))
        if c:
            return c
    for p in fr:
        lab = procs.get(p, ('', '', 0))[0]
        if lab.split(' #')[0].endswith(('/Initialize', '/New')):
            root = lab.split('/')[1] if lab.count('/') > 1 else '?'
            return f'game Initialize/New chains, root /{root}'
    return 'other'


if __name__ == '__main__':
    main()
