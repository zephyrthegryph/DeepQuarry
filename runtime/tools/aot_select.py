#!/usr/bin/env python3
"""The procs to generate, by self time in a profiled boot (runtime/docs/aot.md, design section 5).

    python3 runtime/tools/aot_select.py <stacks dir> [--top N] [--share 0.95] [--out procs.txt]

<stacks dir> is what `BVM_PROFILE=1 BVM_PROFILE_STACKS=<dir>` wrote (runtime/tools/boot_profile_run.sh ... profile). Self time
is the innermost proc's own instructions (host built-ins excluded, as boot_profile.py counts it), summed over the boot to
"Initializations complete". Writes one proc path a line (`--procs list:<file>` of aot-gen), heaviest first, the top N or as many
as reach the cumulative share, and prints the ranking with seconds and cumulative share.
"""
import argparse
import collections
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import boot_profile as bp  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('stacks')
    ap.add_argument('--top', type=int, default=0)
    ap.add_argument('--share', type=float, default=0.0)
    ap.add_argument('--out')
    a = ap.parse_args()
    d = a.stacks
    windows = bp.load_windows(d)
    procs = bp.load_procs(d)
    hostnames = bp.host_op_names(d)
    self_ns = collections.Counter()
    for n, name, base in bp.window_files(d, windows, '_init_complete'):
        if not os.path.exists(base + '.stacks.tsv'):
            continue
        for ns, smp, atom, fr, leaf in bp.read_stacks(base + '.stacks.tsv'):
            if fr and leaf.split(':', 1)[-1] not in hostnames:
                self_ns[fr[-1]] += ns
    total = sum(self_ns.values()) or 1
    # Definitions sharing a path are one entry (aot-gen selects by path).
    by_path = collections.Counter()
    for p, ns in self_ns.items():
        by_path[procs.get(p, ('?', '?', 0))[0].split(' #')[0]] += ns
    out = []
    cum = 0
    for path, ns in by_path.most_common():
        if not path.startswith('/'):
            continue
        cum += ns
        out.append((path, ns, cum / total))
        if a.top and len(out) >= a.top:
            break
        if a.share and cum / total >= a.share:
            break
    for i, (path, ns, c) in enumerate(out[:40], 1):
        print(f'{i:4} {ns / 1e9:8.3f} s  {100 * c:5.1f} %  {path}')
    print(f'{len(out)} procs, {100 * (out[-1][2] if out else 0):.1f} % of sampled self time ({total / 1e9:.1f} s)')
    if a.out:
        with open(a.out, 'w') as f:
            f.write('\n'.join(p for p, _, _ in out) + '\n')


if __name__ == '__main__':
    sys.exit(main())
