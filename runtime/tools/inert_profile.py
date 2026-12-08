#!/usr/bin/env python3
"""Where the inert init path's time goes (runtime/docs/inert_init.md, step 0).

    python3 runtime/tools/inert_profile.py <stacks-dir> [--root InitAtomInert] [--window Atoms] [--types 12]

Reads the boot profile's stacks (BVM_PROFILE_STACKS, bworld stackdump.rs) of the windows up to and including the one named
--window, keeps the samples with the root proc on the stack, and prints per outermost atom type: the samples' sampled
seconds, then per proc below the root (inclusive: every proc on the stack under the root, counted once per sample) its
sampled seconds and microseconds per atom of that type (atoms = calls of the root for that type are not in the profile,
so the type's instance count from the window's objects census is used). Sampled seconds are profiled VM time (x ~0.6 for plain).
"""
import argparse, collections, glob, os, re, sys
sys.path.insert(0, os.path.dirname(__file__))
from boot_profile import load_procs, load_windows, read_stacks

ap = argparse.ArgumentParser()
ap.add_argument('stacks')
ap.add_argument('--root', default='/datum/system/atoms/proc/InitAtomInert')
ap.add_argument('--window', default='Atoms')
ap.add_argument('--types', type=int, default=12)
ap.add_argument('--procs', type=int, default=25)
ap.add_argument('--once', default='/proc/table_build,/datum/shared_cache/proc/miss,/proc/rules_for_type,/proc/type_derive_flags,/proc/type_list',
                help='procs whose samples are per-type work done once (built on first use): counted apart, comma-separated')
a = ap.parse_args()
once_names = set(x for x in a.once.split(',') if x)
procs = load_procs(a.stacks)
root_ids = {i for i, p in procs.items() if p[0] == a.root}
wins = load_windows(a.stacks)
files = []
for n, name, _, _ in wins:
    files += glob.glob(os.path.join(a.stacks, f'{n}-*.stacks.tsv'))
    if a.window in name:
        break
counts = collections.Counter()
for f in glob.glob(os.path.join(a.stacks, '*.objects.tsv')):
    for line in open(f, encoding='utf-8', errors='replace'):
        p = line.rstrip('\n').split('\t')
        if len(p) >= 2 and p[1].isdigit():
            counts[p[0]] = max(counts[p[0]], int(p[1]))
once_ids = {i for i, p in procs.items() if p[0] in once_names}
once = collections.Counter()
by_type = collections.Counter()
incl = collections.defaultdict(collections.Counter)
child = collections.defaultdict(collections.Counter)
leaf_ops = collections.defaultdict(collections.Counter)
total = 0
for f in files:
    for ns, _, atom, stack, leaf in read_stacks(f):
        try:
            at = next(i for i, p in enumerate(stack) if p in root_ids)
        except StopIteration:
            continue
        below = stack[at:]
        # The atom: the outermost atom-src frame names it, which is below the root (the root's src is the atoms system).
        if any(p in once_ids for p in below):
            once[atom] += ns
            continue
        total += ns
        by_type[atom] += ns
        for p in set(below):
            incl[atom][procs[p][0]] += ns
        nxt = procs[below[1]][0] if len(below) > 1 else '(own)'
        child[atom][nxt] += ns
        if len(below) == 1:
            leaf_ops[atom][leaf] += ns
print(f'samples under {a.root}: {total/1e9:.2f} sampled s per-atom work, {sum(once.values())/1e9:.2f} sampled s under the once-per-type builders ({a.once})')
for atom, ns in once.most_common(5):
    print(f'  once-per-type work attributed to {atom}: {ns/1e9:.3f} s')
for atom, ns in by_type.most_common(a.types):
    n = counts.get(atom, 0)
    per = (lambda x: f'{x/1e3/n:.2f}') if n else (lambda x: '-')
    print(f'\n## {atom}: {ns/1e9:.3f} s, instances {n}, {per(ns)} us/atom')
    print('| proc (inclusive, under the root) | s | us/atom |\n|---|---:|---:|')
    for p, x in incl[atom].most_common(a.procs):
        print(f'| `{p}` | {x/1e9:.3f} | {per(x)} |')
    print('\nimmediate children of the root:')
    for p, x in child[atom].most_common(12):
        print(f'  {p}: {x/1e9:.3f} s ({per(x)} us/atom)')
