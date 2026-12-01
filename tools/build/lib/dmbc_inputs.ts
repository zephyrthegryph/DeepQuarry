// The files the shared native compiler binary (dmbc + dmbd) is built from, derived from the build graph instead of a hand list
// (dmbc_cache.ts keys the shared compiler cache on them). Starting at the dmbc package it follows:
// - every path dependency in [dependencies] / [build-dependencies] (also target-specific ones; never [dev-dependencies]);
// - per package: Cargo.toml, build.rs, and every file under src/ except modules only compiled under `#[cfg(test)]`;
// - every directory or file a build.rs names with `cargo:rerun-if-changed=` (it reads it, so it is an input as a whole);
// - every `#[path = ...]` module and every `include_bytes!` / `include_str!` / `include!` target in a non-test source;
// - the workspace manifest and lockfile of the workspace the binary is built in (tools/dmb).
// Paths are repository-relative with forward slashes. Test-only sources, tests/ benches/ examples/ dirs and packages dmbc does
// not depend on (dmb-equiv is a dev-dependency) are not inputs, so editing them does not mint a new compiler identity.

import fs from 'node:fs';
import path from 'node:path';

export const DMBC_PACKAGE = 'tools/dmb/crates/dmbc';
export const DMBC_WORKSPACE_FILES = ['tools/dmb/Cargo.toml', 'tools/dmb/Cargo.lock'];

export type DmbcInputs = {
  /** Repository-relative files that are inputs. */
  files: Set<string>;
  /** Repository-relative directories whose whole subtree is an input (build.rs `rerun-if-changed` dirs). */
  dirs: Set<string>;
  /** Package directories reached (repository-relative). */
  packages: string[];
  /** The smallest set of directories and files that contains every input: pathspecs for git. */
  roots: string[];
};

const norm = (p: string): string => p.split(path.sep).join('/').replace(/\/+$/, '');

function rel(root: string, abs: string): string {
  return norm(path.relative(root, abs));
}

/** Path dependencies of one manifest: `path = "..."` values in dependency tables other than dev-dependencies. */
export function manifestPathDeps(text: string): string[] {
  const out: string[] = [];
  let section = '';
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.replace(/#.*$/, '').trim();
    if (!line) continue;
    const header = /^\[([^\]]+)\]$/.exec(line);
    if (header) {
      section = header[1].trim();
      continue;
    }
    const table = section.replace(/^target\.(?:'[^']*'|"[^"]*"|[^.]+)\./, '');
    const isDeps = /^(dependencies|build-dependencies)(\.|$)/.test(table);
    if (!isDeps) continue;
    const dotted = /^(dependencies|build-dependencies)\./.test(table);
    const m = dotted ? /^path\s*=\s*"([^"]+)"/.exec(line) : /\bpath\s*=\s*"([^"]+)"/.exec(line);
    if (m) out.push(m[1]);
  }
  return out;
}

/** The `#[cfg(test)]`-only check for the attribute run right before a `mod` item. */
const TEST_CFG = /#\s*\[\s*cfg\s*\(\s*(?:test\s*\)|all\s*\(\s*test\b)/;

type ModDecl = { name: string; pathAttr: string | null; testOnly: boolean; inline: string[] };
type Block = { start: number; end: number; name: string; test: boolean };

/** Index just past the brace that closes the one at `open`, skipping strings, raw strings, chars and comments. */
function matchBrace(s: string, open: number): number {
  let depth = 0;
  for (let i = open; i < s.length; i++) {
    const c = s[i];
    if (c === '/' && s[i + 1] === '/') {
      const nl = s.indexOf('\n', i);
      i = nl < 0 ? s.length : nl;
    } else if (c === '/' && s[i + 1] === '*') {
      const end = s.indexOf('*/', i + 2);
      i = end < 0 ? s.length : end + 1;
    } else if (c === 'r' && /^r#*"/.test(s.slice(i, i + 10)) && !/[A-Za-z0-9_]/.test(s[i - 1] ?? '')) {
      const hashes = /^r(#*)"/.exec(s.slice(i, i + 10))?.[1] ?? '';
      const end = s.indexOf(`"${hashes}`, i + 2 + hashes.length);
      i = end < 0 ? s.length : end + hashes.length;
    } else if (c === '"') {
      for (i++; i < s.length && s[i] !== '"'; i++) if (s[i] === '\\') i++;
    } else if (c === "'") {
      const ch = /^'(\\.[^']*|[^\\'])'/.exec(s.slice(i, i + 12));
      if (ch) i += ch[0].length - 1;
    } else if (c === '{') depth++;
    else if (c === '}' && --depth === 0) return i + 1;
  }
  return s.length;
}

const ATTRS = String.raw`((?:#\s*\[[^\]]*(?:\[[^\]]*\][^\]]*)*\]\s*)*)(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*`;

/** Inline modules (`mod x { ... }`) and whether each is `#[cfg(test)]`. */
function inlineBlocks(source: string): Block[] {
  const out: Block[] = [];
  const re = new RegExp(`${ATTRS}\\{`, 'g');
  for (let m = re.exec(source); m; m = re.exec(source)) {
    const open = re.lastIndex - 1;
    out.push({ start: open, end: matchBrace(source, open), name: m[2], test: TEST_CFG.test(m[1] ?? '') });
  }
  return out;
}

/** Out-of-line module declarations (`mod x;`) of a source file, with their attributes; one inside a `#[cfg(test)]` inline module
 * is test-only too, and `inline` names the inline modules it sits in (they add path segments). */
export function moduleDecls(source: string): ModDecl[] {
  const out: ModDecl[] = [];
  const blocks = inlineBlocks(source);
  const re = new RegExp(`${ATTRS};`, 'g');
  for (let m = re.exec(source); m; m = re.exec(source)) {
    const attrs = m[1] ?? '';
    const pathAttr = /#\s*\[\s*path\s*=\s*"([^"]+)"\s*\]/.exec(attrs);
    const around = blocks.filter((b) => b.start < m.index && m.index < b.end);
    out.push({ name: m[2], pathAttr: pathAttr ? pathAttr[1] : null, testOnly: TEST_CFG.test(attrs) || around.some((b) => b.test), inline: around.map((b) => b.name) });
  }
  return out;
}

/** The source with every `#[cfg(test)]` inline module body blanked (its includes are test inputs, not build inputs). */
export function withoutTestBlocks(source: string): string {
  let out = source;
  for (const b of inlineBlocks(source).filter((x) => x.test)) out = out.slice(0, b.start) + ' '.repeat(b.end - b.start) + out.slice(b.end);
  return out;
}

/** File targets of `include_bytes!` / `include_str!` / `include!` in a source; `manifestRelative` when built on CARGO_MANIFEST_DIR. */
export function includeTargets(source: string): { path: string; manifestRelative: boolean }[] {
  const out: { path: string; manifestRelative: boolean }[] = [];
  const re = /\binclude(?:_bytes|_str)?!\s*\(/g;
  for (let m = re.exec(source); m; m = re.exec(source)) {
    // The macro's argument up to its matching parenthesis.
    let depth = 1;
    let i = re.lastIndex;
    let inStr = false;
    for (; i < source.length && depth > 0; i++) {
      const c = source[i];
      if (inStr) {
        if (c === '\\') i++;
        else if (c === '"') inStr = false;
      } else if (c === '"') inStr = true;
      else if (c === '(') depth++;
      else if (c === ')') depth--;
    }
    const arg = source.slice(re.lastIndex, i - 1);
    if (/env!\s*\(\s*"OUT_DIR"/.test(arg)) continue; // generated by build.rs: its inputs are the build.rs reads
    const manifestRelative = /env!\s*\(\s*"CARGO_MANIFEST_DIR"/.test(arg);
    const literals = [...arg.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((x) => x[1]).filter((s) => s !== 'CARGO_MANIFEST_DIR');
    if (!literals.length) continue;
    out.push({ path: literals.join(''), manifestRelative });
  }
  return out;
}

/** `cargo:rerun-if-changed=` targets a build script prints (relative to its package). */
export function buildScriptReads(source: string): string[] {
  return [...source.matchAll(/cargo:rerun-if-changed=([^"\\{}]+)/g)].map((m) => m[1].trim()).filter(Boolean);
}

function walkFiles(dir: string, out: string[]): void {
  let entries: fs.Dirent[];
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return;
  }
  for (const e of entries) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walkFiles(p, out);
    else if (e.isFile()) out.push(p);
  }
}

function isModRsLike(file: string): boolean {
  const base = path.basename(file);
  return base === 'mod.rs' || base === 'lib.rs' || base === 'main.rs' || base === 'build.rs';
}

/** Files and directories a `mod name;` in `file` resolves to (both candidates: the one present is the module). */
function resolveModule(file: string, decl: ModDecl): { files: string[]; dir: string } {
  const here = path.dirname(file);
  if (decl.pathAttr) {
    // Outside an inline module a #[path] is relative to the file's directory; inside one, to the inline module's directory.
    const bases = decl.inline.length ? [here, path.join(isModRsLike(file) ? here : path.join(here, path.basename(file, '.rs')), ...decl.inline)] : [here];
    const targets = bases.map((b) => path.resolve(b, decl.pathAttr as string));
    return { files: targets, dir: path.join(path.dirname(targets[0]), path.basename(targets[0], '.rs')) };
  }
  const base = path.join(isModRsLike(file) ? here : path.join(here, path.basename(file, '.rs')), ...decl.inline);
  return { files: [path.join(base, `${decl.name}.rs`), path.join(base, decl.name, 'mod.rs')], dir: path.join(base, decl.name) };}

/** The compiler's build inputs for the checkout at `root`. */
export function dmbcBuildInputs(root: string, start: string = DMBC_PACKAGE, workspaceFiles: string[] = DMBC_WORKSPACE_FILES): DmbcInputs {
  const absRoot = path.resolve(root);
  const files = new Set<string>(workspaceFiles);
  const dirs = new Set<string>();
  const packages: string[] = [];
  const seen = new Set<string>();
  const queue = [path.resolve(absRoot, start)];
  while (queue.length) {
    const pkg = queue.shift() as string;
    const key = norm(pkg).toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    const manifest = path.join(pkg, 'Cargo.toml');
    let text: string;
    try {
      text = fs.readFileSync(manifest, 'utf8');
    } catch {
      continue;
    }
    packages.push(rel(absRoot, pkg));
    files.add(rel(absRoot, manifest));
    for (const dep of manifestPathDeps(text)) queue.push(path.resolve(pkg, dep));

    // Build script (default build.rs or `build = "..."`) and what it reads.
    const buildDecl = /^\s*build\s*=\s*"([^"]+)"/m.exec(text);
    const buildRs = path.join(pkg, buildDecl ? buildDecl[1] : 'build.rs');
    if (fs.existsSync(buildRs)) {
      files.add(rel(absRoot, buildRs));
      for (const read of buildScriptReads(fs.readFileSync(buildRs, 'utf8'))) {
        const target = path.resolve(pkg, read);
        if (!fs.existsSync(target)) continue;
        if (fs.statSync(target).isDirectory()) dirs.add(rel(absRoot, target));
        else files.add(rel(absRoot, target));
      }
    }

    // Sources: the module tree reachable from the crate roots through non-test `mod` items (a `#[cfg(test)]` module and
    // everything under it is a test input), the non-Rust files under src/ (a build script may read them), and every
    // include_bytes!/include_str!/include! target of a reachable source outside its `#[cfg(test)]` blocks.
    const all: string[] = [];
    walkFiles(path.join(pkg, 'src'), all);
    for (const f of all) if (!f.endsWith('.rs')) files.add(rel(absRoot, f));
    const roots = [path.join(pkg, 'src/lib.rs'), path.join(pkg, 'src/main.rs')];
    for (const f of all) if (/[\\/]src[\\/]bin[\\/][^\\/]+\.rs$/.test(f) || /[\\/]src[\\/]bin[\\/][^\\/]+[\\/]main\.rs$/.test(f)) roots.push(f);
    for (const m of text.matchAll(/^\s*path\s*=\s*"([^"]+\.rs)"/gm)) roots.push(path.resolve(pkg, m[1]));
    const reached = new Set<string>();
    const pending = roots.filter((f) => fs.existsSync(f));
    while (pending.length) {
      const f = pending.pop() as string;
      const id = norm(f).toLowerCase();
      if (reached.has(id)) continue;
      reached.add(id);
      files.add(rel(absRoot, f));
      const source = fs.readFileSync(f, 'utf8');
      for (const decl of moduleDecls(source)) {
        if (decl.testOnly) continue;
        for (const t of resolveModule(f, decl).files) if (fs.existsSync(t)) pending.push(t);
      }
      for (const inc of includeTargets(withoutTestBlocks(source))) {
        const target = inc.manifestRelative ? path.join(pkg, inc.path.replace(/^[/\\]+/, '')) : path.resolve(path.dirname(f), inc.path);
        if (!fs.existsSync(target) || fs.statSync(target).isDirectory()) continue;
        files.add(rel(absRoot, target));
        if (target.endsWith('.rs') && /\binclude!\s*\(/.test(source)) pending.push(target);
      }
    }
  }
  // Files under a whole-directory input are already covered by it.
  const dirList = [...dirs].sort();
  for (const f of [...files]) if (dirList.some((d) => f.startsWith(`${d}/`))) files.delete(f);
  return { files, dirs, packages, roots: inputRoots(files, dirs) };
}

/** Top-level pathspecs that contain every input (package dirs and stray files), to keep git argument lists short. */
function inputRoots(files: Set<string>, dirs: Set<string>): string[] {
  const roots = new Set<string>(dirs);
  for (const f of files) {
    const parts = f.split('/');
    // tools/<tool>/... : group under the first three segments (tools/dmb/crates/x, tools/analyze/src, tools/dmb/fixtures/...)
    roots.add(parts.length > 3 ? parts.slice(0, parts[1] === 'dmb' && parts[2] === 'crates' ? 4 : 3).join('/') : f);
  }
  const sorted = [...roots].sort();
  return sorted.filter((r) => !sorted.some((o) => o !== r && r.startsWith(`${o}/`)));
}

/** Whether a repository-relative path is one of the inputs. */
export function isDmbcInput(inputs: DmbcInputs, file: string): boolean {
  const f = norm(file);
  if (inputs.files.has(f)) return true;
  for (const d of inputs.dirs) if (f === d || f.startsWith(`${d}/`)) return true;
  return false;
}
