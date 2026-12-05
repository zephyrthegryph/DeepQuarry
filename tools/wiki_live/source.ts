// Reading and writing the wiki's hand-written text in the game source: the exact string slots the live editor may touch, and nothing else.
//
//   page    a /datum/wiki_page subtype's `body = {"..."}` (or `body = "..."`) in any .dm file under code/content/wiki
//   readme  a folder README entry of GLOB.wiki_folder_readmes (code/content/wiki/readmes.dm): "Folder/Path" = {"..."},
//   note    an entry of GLOB.wiki_notes (code/content/wiki/notes.dm): "article/id" = {"..."},   (extra markup for a generated page)
//
// A slot is the delimited string plus its decoded text. Saving replaces that one string and writes the file back with every other byte as
// it was, so a git diff shows only the edited text. A string that holds anything this module cannot write back exactly (a `[expr]`
// interpolation, a macro like \the) is reported as not editable instead of being guessed at. Pure functions on text, so they are tested on
// temp copies; the server (server.ts) owns the file I/O and the rules about who may call it.

import {
  existsSync,
  readdirSync,
  readFileSync,
  renameSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { join, relative } from 'node:path';

export type SlotKind = 'page' | 'readme' | 'note';

export type Slot = {
  kind: SlotKind;
  /** A page's id, a folder's path or an article id. */
  key: string;
  /** Index of the opening delimiter, and of the character after the closing one. */
  from: number;
  to: number;
  braced: boolean;
  /** The text the string holds, or null when it holds something that cannot be edited as text. */
  text: string | null;
  /** Why `text` is null. */
  reason?: string;
};

// ---- the DM string forms ----

/** Reads the string literal that opens at `at` (`{"` or `"`). Returns where it ends and its decoded text. */
export function readDmString(
  src: string,
  at: number,
): {
  end: number;
  braced: boolean;
  text: string | null;
  reason?: string;
} | null {
  const braced = src.startsWith('{"', at);
  if (!braced && src[at] !== '"') return null;
  let i = at + (braced ? 2 : 1);
  let out = '';
  let bad: string | undefined;
  for (; i < src.length; i++) {
    const c = src[i];
    if (c === '\\') {
      const n = src[i + 1];
      if (n === '\\' || n === '"' || n === '[' || n === ']') out += n;
      else if (n === 'n') out += '\n';
      else if (n === '\n' && braced) {
        // A line continuation: DM drops the break and the next line's indent.
        bad ??= 'a line continuation';
      } else bad ??= `the escape \\${n ?? ''}`;
      i += 1;
      continue;
    }
    if (braced ? c === '"' && src[i + 1] === '}' : c === '"') {
      return {
        end: i + (braced ? 2 : 1),
        braced,
        text: bad ? null : out,
        reason: bad,
      };
    }
    if (c === '[') bad ??= 'an interpolation, [...]';
    if (c === '\n' && !braced) return null;
    out += c;
  }
  return null;
}

/** Encodes text as the contents of a DM string: a backslash, `[` and (in the quoted form) `"` are escaped; in the braced form only `"` followed by `}`. */
export function encodeDmString(text: string, braced: boolean): string {
  let out = '';
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === '\\') out += '\\\\';
    else if (c === '[') out += '\\[';
    else if (c === '"' && (!braced || text[i + 1] === '}')) out += '\\"';
    else if (c === '\n' && !braced) out += '\\n';
    else out += c;
  }
  return out;
}

/** The string literal for `text`: braced when it has a line break or the old one was braced. */
export function dmLiteral(text: string, wasBraced: boolean): string {
  const braced = wasBraced || text.includes('\n');
  return braced
    ? `{"${encodeDmString(text, true)}"}`
    : `"${encodeDmString(text, false)}"`;
}

// ---- finding the slots ----

const lineEnd = (src: string, from: number) => {
  const nl = src.indexOf('\n', from);
  return nl < 0 ? src.length : nl;
};

/** True when only whitespace, a comma or a comment follows on the line. */
const restIsBlank = (src: string, from: number) =>
  /^\s*,?\s*(\/\/.*)?$/.test(
    src.slice(from, lineEnd(src, from)).replace(/\r$/, ''),
  );

/** Every authored page's body slot in one file: the `body =` of a `/datum/wiki_page` type that also has an `id =`. */
export function findPageSlots(src: string): Slot[] {
  const slots: Slot[] = [];
  const header = /^\/datum\/wiki_page[^\n]*$/gm;
  const starts: number[] = [];
  for (let m = header.exec(src); m; m = header.exec(src)) starts.push(m.index);
  starts.forEach((start, n) => {
    const stop = n + 1 < starts.length ? starts[n + 1] : src.length;
    // The type's block ends at the next unindented line that is not a continuation of a braced string.
    const block = src.slice(start, stop);
    const id = /^\tid = "([^"\\]*)"/m.exec(block);
    const body = /^\tbody = /m.exec(block);
    if (!id || !body) return;
    const at = start + body.index + body[0].length;
    const str = readDmString(src, at);
    if (!str) return;
    if (!restIsBlank(src, str.end)) {
      slots.push({
        kind: 'page',
        key: id[1],
        from: at,
        to: str.end,
        braced: str.braced,
        text: null,
        reason: 'the body is more than one string',
      });
      return;
    }
    slots.push({
      kind: 'page',
      key: id[1],
      from: at,
      to: str.end,
      braced: str.braced,
      text: str.text,
      reason: str.reason,
    });
  });
  return slots;
}

/** The entries of one `GLOBAL_LIST_INIT(<name>, list(...))` whose values are strings. */
export function findListSlots(
  src: string,
  name: string,
  kind: SlotKind,
): { slots: Slot[]; close: number } | null {
  const head = new RegExp(`GLOBAL_LIST_INIT\\(${name},\\s*list\\(`).exec(src);
  if (!head) return null;
  let i = head.index + head[0].length;
  const slots: Slot[] = [];
  for (;;) {
    while (i < src.length && /[\s,]/.test(src[i])) i += 1;
    if (src.startsWith('//', i)) {
      i = lineEnd(src, i);
      continue;
    }
    if (i >= src.length) return null;
    if (src[i] === ')') return { slots, close: i };
    const key = readDmString(src, i);
    if (!key || key.braced || key.text === null) return null;
    i = key.end;
    while (src[i] === ' ' || src[i] === '\t') i += 1;
    if (src[i] !== '=') return null;
    i += 1;
    while (src[i] === ' ' || src[i] === '\t') i += 1;
    const val = readDmString(src, i);
    if (!val) return null;
    slots.push({
      kind,
      key: key.text,
      from: i,
      to: val.end,
      braced: val.braced,
      text: val.text,
      reason: val.reason,
    });
    i = val.end;
  }
}

// ---- editing ----

export type SaveResult =
  | { ok: true; src: string; text: string }
  | { ok: false; error: string; current?: string };

/** The file text with this slot's string replaced. Refuses when the slot's current text is not `base`. */
export function replaceSlot(
  src: string,
  slot: Slot,
  base: string,
  text: string,
): SaveResult {
  if (slot.text === null)
    return {
      ok: false,
      error: `This text cannot be edited here: it holds ${slot.reason}.`,
    };
  if (slot.text !== base)
    return {
      ok: false,
      error: 'The source changed since this page was opened.',
      current: slot.text,
    };
  if (text.includes('\0'))
    return { ok: false, error: 'The text holds a null character.' };
  const literal = dmLiteral(text, slot.braced);
  const next = src.slice(0, slot.from) + literal + src.slice(slot.to);
  return { ok: true, src: next, text };
}

/** Adds a new `"key" = {"..."},` entry at the end of a list, in the layout of the existing ones. */
export function insertEntry(
  src: string,
  name: string,
  key: string,
  text: string,
): SaveResult {
  const found = findListSlots(src, name, 'note');
  if (!found)
    return {
      ok: false,
      error: `The list ${name} was not found, or is not a plain list of strings.`,
    };
  if (found.slots.some((s) => s.key === key))
    return { ok: false, error: `${name} already has an entry for ${key}.` };
  if (/["\\\n]/.test(key))
    return {
      ok: false,
      error: 'The key holds a character that cannot go in a list key.',
    };
  const entry = `\t"${key}" = ${dmLiteral(text, text.includes('\n'))},\n`;
  // Entries each end with a comma and a line break; the closing parenthesis is on a line of its own.
  const lineStart = src.lastIndexOf('\n', found.close) + 1;
  const insertAt =
    src.slice(lineStart, found.close).trim() === '' ? lineStart : found.close;
  return {
    ok: true,
    src: src.slice(0, insertAt) + entry + src.slice(insertAt),
    text,
  };
}

// ---- the files ----

export const WIKI_DIR = 'code/content/wiki';
export const README_FILE = `${WIKI_DIR}/readmes.dm`;
export const NOTES_FILE = `${WIKI_DIR}/notes.dm`;

function dmFiles(dir: string): string[] {
  const out: string[] = [];
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...dmFiles(p));
    else if (e.name.endsWith('.dm')) out.push(p);
  }
  return out;
}

export type Located = { file: string; src: string; slot: Slot } | null;

/** Where a hand-written page's body lives. */
export function locatePage(root: string, id: string): Located {
  for (const file of dmFiles(join(root, WIKI_DIR))) {
    const src = readFileSync(file, 'utf8');
    if (!src.includes(`"${id}"`)) continue;
    const slot = findPageSlots(src).find((s) => s.key === id);
    if (slot) return { file, src, slot };
  }
  return null;
}

export function locateList(
  root: string,
  relFile: string,
  name: string,
  kind: SlotKind,
  key: string,
): Located {
  const file = join(root, relFile);
  if (!existsSync(file)) return null;
  const src = readFileSync(file, 'utf8');
  const slot = findListSlots(src, name, kind)?.slots.find((s) => s.key === key);
  return slot ? { file, src, slot } : null;
}

export const locateReadme = (root: string, folder: string) =>
  locateList(root, README_FILE, 'wiki_folder_readmes', 'readme', folder);
export const locateNote = (root: string, id: string) =>
  locateList(root, NOTES_FILE, 'wiki_notes', 'note', id);

/** Writes through a temporary file in the same folder, so a crash never leaves half a source file. */
export function writeAtomic(file: string, text: string) {
  const tmp = `${file}.wiki-save.tmp`;
  writeFileSync(tmp, text);
  renameSync(tmp, file);
}

export type Resolved =
  | {
      kind: SlotKind;
      file: string;
      key: string;
      text: string | null;
      reason?: string;
      mtime: number;
    }
  | {
      kind: 'generated';
      file: string;
      key: string;
      text: string;
      mtime: number;
    };

/** What the editor needs for a page: where it lives and what it holds. `target` is an article id, or {folder} for a README. */
export function resolve(
  root: string,
  target: { id: string } | { folder: string },
): Resolved {
  const rel = (f: string) => relative(root, f).replace(/\\/g, '/');
  const stamp = (f: string) => (existsSync(f) ? statSync(f).mtimeMs : 0);
  if ('folder' in target) {
    const hit = locateReadme(root, target.folder);
    if (!hit)
      throw new Error(
        `No README entry for "${target.folder}" in ${README_FILE}: that folder's text is generated.`,
      );
    return {
      kind: 'readme',
      file: rel(hit.file),
      key: target.folder,
      text: hit.slot.text,
      reason: hit.slot.reason,
      mtime: stamp(hit.file),
    };
  }
  const page = locatePage(root, target.id);
  if (page)
    return {
      kind: 'page',
      file: rel(page.file),
      key: target.id,
      text: page.slot.text,
      reason: page.slot.reason,
      mtime: stamp(page.file),
    };
  const note = locateNote(root, target.id);
  const file = join(root, NOTES_FILE);
  return {
    kind: 'generated',
    file: NOTES_FILE,
    key: target.id,
    text: note?.slot.text ?? '',
    mtime: stamp(file),
  };
}

export type SaveRequest = {
  kind: SlotKind | 'generated';
  key: string;
  base: string;
  text: string;
};

/** Saves one slot in the worktree at `root`. Never writes anything but the slot's own string (or a new notes entry). */
export function save(
  root: string,
  req: SaveRequest,
): SaveResult & { file?: string } {
  const text = req.text.replace(/\r\n?/g, '\n');
  if (req.kind === 'page' || req.kind === 'readme') {
    const hit =
      req.kind === 'page'
        ? locatePage(root, req.key)
        : locateReadme(root, req.key);
    if (!hit)
      return {
        ok: false,
        error: `${req.kind} ${req.key} was not found in the source.`,
      };
    const r = replaceSlot(hit.src, hit.slot, req.base, text);
    if (!r.ok) return r;
    const again = (
      req.kind === 'page'
        ? findPageSlots(r.src)
        : (findListSlots(r.src, 'wiki_folder_readmes', 'readme')?.slots ?? [])
    ).find((s) => s.key === req.key);
    if (!again || again.text !== text)
      return {
        ok: false,
        error:
          'The saved string did not read back the same; nothing was written.',
      };
    writeAtomic(hit.file, r.src);
    return { ...r, file: relative(root, hit.file).replace(/\\/g, '/') };
  }
  if (req.kind === 'generated') {
    const file = join(root, NOTES_FILE);
    if (!existsSync(file))
      return { ok: false, error: `${NOTES_FILE} does not exist.` };
    const src = readFileSync(file, 'utf8');
    const found = findListSlots(src, 'wiki_notes', 'note');
    if (!found)
      return {
        ok: false,
        error: `${NOTES_FILE} has no GLOB.wiki_notes list of strings.`,
      };
    const slot = found.slots.find((s) => s.key === req.key);
    let r: SaveResult;
    if (slot)
      r =
        text.trim() === ''
          ? removeEntry(src, slot, req.base)
          : replaceSlot(src, slot, req.base, text);
    else if (req.base !== '')
      r = {
        ok: false,
        error: 'The note was removed from the file since this page was opened.',
        current: '',
      };
    else
      r =
        text.trim() === ''
          ? { ok: true, src, text }
          : insertEntry(src, 'wiki_notes', req.key, text);
    if (!r.ok) return r;
    const back = findListSlots(r.src, 'wiki_notes', 'note')?.slots.find(
      (s) => s.key === req.key,
    );
    if (text.trim() !== '' && back?.text !== text)
      return {
        ok: false,
        error:
          'The saved string did not read back the same; nothing was written.',
      };
    if (r.src !== src) writeAtomic(file, r.src);
    return { ...r, file: NOTES_FILE };
  }
  return { ok: false, error: 'Unknown kind.' };
}

/** Deletes an entry's line(s); an emptied note is no entry. */
function removeEntry(src: string, slot: Slot, base: string): SaveResult {
  if (slot.text !== base)
    return {
      ok: false,
      error: 'The source changed since this page was opened.',
      current: slot.text ?? '',
    };
  const start = src.lastIndexOf('\n', slot.from) + 1;
  let end = slot.to;
  if (src[end] === ',') end += 1;
  if (src[end] === '\r') end += 1;
  if (src[end] === '\n') end += 1;
  return { ok: true, src: src.slice(0, start) + src.slice(end), text: '' };
}
