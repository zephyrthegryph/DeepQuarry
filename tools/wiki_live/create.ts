// Adding files and folders from the live viewer: a new hand-written page is a /datum/wiki_page type appended to the .dm file of its top-level
// folder (code/content/wiki/pages/<top>.dm), a new folder is an entry of GLOB.wiki_folder_readmes (readmes.dm). Nothing else is writable
// here: the caller names no file, every value is validated, and a dry run returns the exact code that a real call would add.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { idProblem, slug, textProblem, typePath } from './names';
import {
  encodeDmString,
  findListSlots,
  insertEntry,
  README_FILE,
  WIKI_DIR,
  writeAtomic,
} from './source';

export {
  idProblem,
  slug,
  suggestId,
  textProblem,
  typePath,
} from './names';

export type PageRequest = {
  id: string;
  title: string;
  /** The folder the page is filed in. */
  path: string;
  summary?: string;
};

const dmText = (s: string) => `"${encodeDmString(s, false)}"`;

/** The code for one new page. */
export function pageSnippet(r: PageRequest): string {
  const lines = [
    typePath(r.id),
    `\tid = ${dmText(r.id)}`,
    `\ttitle = ${dmText(r.title)}`,
    `\tpath = ${dmText(r.path)}`,
  ];
  if (r.summary?.trim()) lines.push(`\tsummary = ${dmText(r.summary.trim())}`);
  lines.push('\tbody = {""}');
  return `${lines.join('\n')}\n`;
}

/** The file a page goes in: one per top-level folder. */
export const pageFile = (folder: string): string =>
  `${WIKI_DIR}/pages/${slug(folder.split('/')[0] ?? '') || 'home'}.dm`;

function dmFiles(dir: string): string[] {
  const out: string[] = [];
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...dmFiles(p));
    else if (e.name.endsWith('.dm')) out.push(p);
  }
  return out;
}

export type Created =
  | {
      ok: true;
      file: string;
      /** The code that is (or would be) added. */
      code: string;
      newFile: boolean;
      key: string;
      manifest?: string;
    }
  | { ok: false; error: string };

const fail = (error: string): Created => ({ ok: false, error });

/** Adds a page (or only reports what it would add: `dry`). */
export function createPage(
  root: string,
  r: PageRequest,
  dry: boolean,
): Created {
  const bad =
    idProblem(r.id) ??
    textProblem('The title', r.title) ??
    textProblem('The folder', r.path, 200) ??
    (r.summary?.trim() ? textProblem('The summary', r.summary, 300) : null);
  if (bad) return fail(bad);
  const type = typePath(r.id);
  const all = dmFiles(join(root, WIKI_DIR));
  for (const f of all) {
    const src = readFileSync(f, 'utf8');
    if (src.includes(`"${r.id}"`))
      return fail(`The id ${r.id} is already used in ${relative(root, f)}.`);
    if (new RegExp(`^${type.replace(/\//g, '\\/')}\\s*$`, 'm').test(src))
      return fail(`The type ${type} already exists in ${relative(root, f)}.`);
  }
  const rel = pageFile(r.path);
  const file = join(root, rel);
  const newFile = !existsSync(file);
  const code = pageSnippet(r);
  if (dry) return { ok: true, file: rel, code, newFile, key: r.id };
  const head = `// The ${r.path.split('/')[0] || 'Home'} pages written in the wiki editor.\n\n`;
  let src: string;
  if (newFile) src = head + code;
  else {
    const old = readFileSync(file, 'utf8');
    src = `${old.endsWith('\n') ? old : `${old}\n`}\n${code}`;
  }
  writeAtomic(file, src);
  return {
    ok: true,
    file: rel,
    code,
    newFile,
    key: r.id,
    manifest: newFile ? regenerateManifest(root) : undefined,
  };
}

/** Adds a folder: a README entry for its full path (an empty text, for the author to write). */
export function createFolder(
  root: string,
  folder: string,
  dry: boolean,
): Created {
  const bad = textProblem('The folder path', folder, 200);
  if (bad) return fail(bad);
  if (folder.startsWith('/') || folder.endsWith('/') || folder.includes('//'))
    return fail('A folder path is names joined by single slashes.');
  const file = join(root, README_FILE);
  if (!existsSync(file)) return fail(`${README_FILE} does not exist.`);
  const src = readFileSync(file, 'utf8');
  const found = findListSlots(src, 'wiki_folder_readmes', 'readme');
  if (!found)
    return fail(`${README_FILE} has no plain GLOB.wiki_folder_readmes list.`);
  if (found.slots.some((s) => s.key === folder))
    return fail(`${folder} already has a README entry.`);
  const r = insertEntry(src, 'wiki_folder_readmes', folder, '');
  if (!r.ok) return fail(r.error);
  const code = `\t"${folder}" = "",\n`;
  if (!dry) writeAtomic(file, r.src);
  return { ok: true, file: README_FILE, code, newFile: false, key: folder };
}

/** Regenerates fluffstation.dme from the files on disk (a new .dm file has to be in it). Returns a note on what happened. */
export function regenerateManifest(root: string): string {
  const script = join(root, 'tools/build/gen_dme.py');
  if (!existsSync(script)) return 'tools/build/gen_dme.py not found';
  for (const py of ['python3', 'python']) {
    try {
      const p = Bun.spawnSync([py, script], { cwd: root });
      if (p.exitCode === 0) return 'fluffstation.dme regenerated';
    } catch {
      // try the next interpreter
    }
  }
  return 'could not run tools/build/gen_dme.py: run it by hand';
}
