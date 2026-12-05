import { afterEach, beforeEach, describe, expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { dmbcBuildInputs, includeTargets, isDmbcInput, manifestPathDeps, moduleDecls } from './dmbc_inputs';

const REPO = path.resolve(import.meta.dir, '../../..');

// The shared compiler cache key (dmbc_cache.ts) is keyed on dmbcBuildInputs: a file the binary is built from that the inputs miss
// lets a stale cached compiler be published as current; a file they wrongly include mints a new compiler identity for nothing.
describe('compiler inputs of this repository', () => {
  const inputs = dmbcBuildInputs(REPO);

  test('every path dependency cargo resolves for dmbc is an input package (dev-dependencies excluded)', () => {
    const meta = spawnSync('cargo', ['metadata', '--format-version', '1', '--offline', '--manifest-path', 'tools/dmb/Cargo.toml'], {
      cwd: REPO,
      encoding: 'utf8',
      maxBuffer: 256 * 1024 * 1024,
      windowsHide: true,
    });
    if (meta.status !== 0) {
      console.warn(`cargo metadata unavailable (${meta.stderr?.split('\n')[0]}); checked the manifest walk only`);
      return;
    }
    type Pkg = { id: string; name: string; manifest_path: string; source: string | null };
    type Node = { id: string; deps: { pkg: string; dep_kinds: { kind: string | null }[] }[] };
    const data = JSON.parse(meta.stdout) as { packages: Pkg[]; resolve: { nodes: Node[] } };
    const byId = new Map(data.packages.map((p) => [p.id, p]));
    const nodes = new Map(data.resolve.nodes.map((n) => [n.id, n]));
    const start = data.packages.find((p) => p.name === 'dmbc');
    expect(start).toBeDefined();
    const want = new Set<string>();
    const queue = [start?.id as string];
    while (queue.length) {
      const id = queue.pop() as string;
      const pkg = byId.get(id);
      if (!pkg || pkg.source !== null) continue; // registry crates are keyed by Cargo.lock
      const dir = path.relative(REPO, path.dirname(pkg.manifest_path)).split(path.sep).join('/') || '.';
      if (want.has(dir)) continue;
      want.add(dir);
      for (const dep of nodes.get(id)?.deps ?? []) if (dep.dep_kinds.some((k) => k.kind !== 'dev')) queue.push(dep.pkg);
    }
    expect([...want].sort()).toEqual([...inputs.packages].sort());
  });

  test('the files compiled into the binary outside the crate sources are inputs', () => {
    for (const file of [
      'tools/analyze/hostio/src/lib.rs',
      'tools/dmb/fixtures/native_template.bin',
      'tools/dmb/fixtures/native_template_nativebuiltins_5161687.json',
      'tools/dmb/diagnostic-measurements.json',
      'tools/dmb/Cargo.lock',
      'tools/dmb/crates/dm-codegen-byond/src/lib.rs',
    ])
      expect({ file, input: isDmbcInput(inputs, file) }).toEqual({ file, input: true });
  });

  test('every include_bytes!/include_str! target of a production source is an input', () => {
    const missing: string[] = [];
    for (const file of inputs.files) {
      if (!file.endsWith('.rs')) continue;
      const abs = path.join(REPO, file);
      const pkg = inputs.packages.filter((p) => file.startsWith(`${p}/`)).sort((a, b) => b.length - a.length)[0];
      for (const inc of includeTargets(fs.readFileSync(abs, 'utf8'))) {
        const target = inc.manifestRelative ? path.join(REPO, pkg ?? '', inc.path.replace(/^[/\\]+/, '')) : path.resolve(path.dirname(abs), inc.path);
        const rel = path.relative(REPO, target).split(path.sep).join('/');
        if (!fs.existsSync(target) || /OUT_DIR/.test(inc.path)) continue;
        // test-block includes are allowed to be missing; a production one must be there
        if (!isDmbcInput(inputs, rel) && !/_tests?(_\d+)?\.rs$|\/tests\//.test(file)) missing.push(`${file} -> ${inc.path}`);
      }
    }
    // Only includes that sit inside #[cfg(test)] blocks of production files may be absent: check those are all from test blocks.
    const unexplained = missing.filter((m) => {
      const [file, rel] = m.split(' -> ');
      const text = fs.readFileSync(path.join(REPO, file), 'utf8');
      const at = text.indexOf(rel);
      return at >= 0 && !/#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]/.test(text.slice(0, at));
    });
    expect(unexplained).toEqual([]);
  });

  test('test-only sources and crates dmbc does not build are not inputs', () => {
    expect(isDmbcInput(inputs, 'tools/dmb/crates/dmbc/src/native_macro_receipts.rs')).toBe(false);
    expect(isDmbcInput(inputs, 'tools/dmb/crates/dmbc/src/daemon/service/tests/six_session_contract_tests.rs')).toBe(false);
    expect(isDmbcInput(inputs, 'tools/dmb/crates/dmb-equiv/src/lib.rs')).toBe(false);
    expect(inputs.packages).not.toContain('tools/dmb/crates/dmb-equiv');
  });
});

describe('derivation on a synthetic workspace', () => {
  let root: string;
  const write = (file: string, text: string) => {
    fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    fs.writeFileSync(path.join(root, file), text);
  };
  beforeEach(() => {
    root = fs.mkdtempSync(path.join(os.tmpdir(), 'dmbc-inputs-'));
    write('ws/Cargo.toml', '[workspace]\nmembers = ["crates/*"]\n');
    write('ws/Cargo.lock', '');
    write(
      'ws/crates/top/Cargo.toml',
      '[package]\nname = "top"\n\n[dependencies]\nlib-a = { path = "../lib-a" }\n\n[target.\'cfg(windows)\'.dependencies]\nwin = { path = "../../../win" }\n\n[dev-dependencies]\ndevonly = { path = "../devonly" }\n',
    );
    write(
      'ws/crates/top/src/lib.rs',
      'mod prod;\n#[cfg(test)]\nmod prod_tests;\n#[cfg(test)]\nmod tests {\n    const X: &[u8] = include_bytes!("../../../data/test_only.bin");\n    mod nested;\n}\nconst C: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/embedded.json"));\n',
    );
    write('ws/crates/top/src/prod.rs', 'pub const P: &str = include_str!(\n    "../../../data/text.txt"\n);\n');
    write('ws/crates/top/src/prod_tests.rs', 'const T: &[u8] = include_bytes!("../../../data/prod_tests_only.bin");\n');
    write('ws/crates/top/src/tests/nested.rs', '');
    write('ws/crates/lib-a/Cargo.toml', '[package]\nname = "lib-a"\n');
    write('ws/crates/lib-a/build.rs', 'fn main() { println!("cargo:rerun-if-changed=assets"); }\n');
    write('ws/crates/lib-a/assets/x.txt', 'x');
    write('ws/crates/lib-a/src/lib.rs', '');
    write('win/Cargo.toml', '[package]\nname = "win"\n');
    write('win/src/lib.rs', '');
    write('ws/crates/devonly/Cargo.toml', '[package]\nname = "devonly"\n');
    write('ws/crates/devonly/src/lib.rs', '');
    for (const f of ['embedded.json', 'text.txt', 'test_only.bin', 'prod_tests_only.bin']) write(`ws/data/${f}`, f);
  });
  afterEach(() => fs.rmSync(root, { recursive: true, force: true }));

  test('follows path deps, build.rs reads and include targets; skips dev-deps and test-only code', () => {
    const inputs = dmbcBuildInputs(root, 'ws/crates/top', ['ws/Cargo.toml', 'ws/Cargo.lock']);
    const has = (f: string) => isDmbcInput(inputs, f);
    expect(inputs.packages.sort()).toEqual(['win', 'ws/crates/lib-a', 'ws/crates/top']);
    expect(has('ws/crates/top/src/prod.rs')).toBe(true);
    expect(has('ws/data/embedded.json')).toBe(true);
    expect(has('ws/data/text.txt')).toBe(true);
    expect(has('ws/crates/lib-a/assets/x.txt')).toBe(true);
    expect(has('ws/crates/lib-a/build.rs')).toBe(true);
    expect(has('win/src/lib.rs')).toBe(true);
    expect(has('ws/Cargo.lock')).toBe(true);
    expect(has('ws/crates/top/src/prod_tests.rs')).toBe(false);
    expect(has('ws/crates/top/src/tests/nested.rs')).toBe(false);
    expect(has('ws/data/test_only.bin')).toBe(false);
    expect(has('ws/data/prod_tests_only.bin')).toBe(false);
    expect(has('ws/crates/devonly/src/lib.rs')).toBe(false);
    for (const f of inputs.files) expect(inputs.roots.some((r) => f === r || f.startsWith(`${r}/`))).toBe(true);
  });

  test('parsers', () => {
    expect(manifestPathDeps('[dependencies]\na = { path = "x" }\n[dev-dependencies]\nb = { path = "y" }\n[dependencies.c]\npath = "z"\n')).toEqual(['x', 'z']);
    expect(moduleDecls('#[cfg(test)]\n#[path = "t.rs"]\nmod t;\npub(crate) mod u;').map((d) => [d.name, d.testOnly, d.pathAttr])).toEqual([
      ['t', true, 't.rs'],
      ['u', false, null],
    ]);
    expect(includeTargets('include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/a", "/b.bin"))')).toEqual([{ path: '/a/b.bin', manifestRelative: true }]);
  });
});
