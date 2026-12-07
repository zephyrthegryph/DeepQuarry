#!/usr/bin/env python3
"""Aggregate a `BWORLD_PCSAMPLE` profile (bworld `pcsample.rs`) by function, inlined frames included.

    python3 runtime/tools/pcsym.py <exe> <pcsample.txt> [--top 40] [--depth 3]

Each sampled address is resolved with llvm-symbolizer (LLVM_SYMBOLIZER, default the one on PATH, then D:/Program Files/LLVM)
against the build's `.pdb`; the interpreter inlines most of its work into `run_loop`, so the innermost frame says where the time
went and the next frames out say from where. Prints the top functions by self samples (innermost frame), then the top
`--depth`-frame stacks.
"""
import argparse
import collections
import os
import shutil
import subprocess


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('exe')
    ap.add_argument('samples')
    ap.add_argument('--top', type=int, default=40)
    ap.add_argument('--depth', type=int, default=3)
    a = ap.parse_args()
    rows = []
    for line in open(a.samples):
        parts = line.split()
        if len(parts) >= 2:
            rows.append((int(parts[0]), parts[1]))
    sym = os.environ.get('LLVM_SYMBOLIZER') or shutil.which('llvm-symbolizer') or 'D:/Program Files/LLVM/bin/llvm-symbolizer.exe'
    # Module offsets: the image base of an x64 Windows exe is 0x140000000.
    inp = '\n'.join(hex(int(addr, 16) + 0x140000000) for _, addr in rows) + '\n'
    out = subprocess.run([sym, f'--obj={a.exe}', '--inlining'],
                         input=inp, capture_output=True, text=True).stdout
    blocks = out.split('\n\n')
    total = sum(n for n, _ in rows)
    self_t = collections.Counter()
    stacks = collections.Counter()
    for (n, _), block in zip(rows, blocks):
        lines = [l for l in block.strip().split('\n') if l]
        funcs = [lines[i] for i in range(0, len(lines), 2)]
        if not funcs:
            funcs = ['?']
        self_t[funcs[0]] += n
        stacks[' <- '.join(funcs[:a.depth])] += n
    print(f'{total} samples')
    print('self (innermost frame):')
    for f, n in self_t.most_common(a.top):
        print(f'  {100 * n / total:5.1f} %  {f}')
    print(f'stacks ({a.depth} frames):')
    for f, n in stacks.most_common(a.top):
        print(f'  {100 * n / total:5.1f} %  {f}')


if __name__ == '__main__':
    main()
