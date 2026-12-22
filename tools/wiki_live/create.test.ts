import { afterEach, describe, expect, it } from 'bun:test';
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  createFolder,
  createPage,
  idProblem,
  pageFile,
  pageSnippet,
  slug,
  suggestId,
  typePath,
} from './create';
import { findListSlots, findPageSlots } from './source';

const dirs: string[] = [];
function worktree(): string {
  const root = mkdtempSync(join(tmpdir(), 'wiki-create-'));
  dirs.push(root);
  mkdirSync(join(root, 'code/content/wiki/pages'), { recursive: true });
  writeFileSync(
    join(root, 'code/content/wiki/pages/departments.dm'),
    '// Existing.\n\n/datum/wiki_page/guide/a\n\tid = "guide/a"\n\ttitle = "A"\n\tpath = "Departments"\n\tbody = {"x"}\n',
  );
  writeFileSync(
    join(root, 'code/content/wiki/readmes.dm'),
    'GLOBAL_LIST_INIT(wiki_folder_readmes, list(\n\t"" = "Home",\n))\n',
  );
  return root;
}
afterEach(() => {
  for (const d of dirs.splice(0)) rmSync(d, { recursive: true, force: true });
});
const read = (root: string, f: string) => readFileSync(join(root, f), 'utf8');

describe('ids, slugs and type paths', () => {
  it('slugs a title and suggests an id from the folder and title', () => {
    expect(slug('  Hello, World! 2 ')).toBe('hello_world_2');
    expect(suggestId('Departments/Cargo/Guides', 'Using the Dock')).toBe(
      'departments/cargo/guides/using_the_dock',
    );
    expect(suggestId('', 'Home thing')).toBe('home_thing');
  });
  it('checks an id and builds a valid DM type path', () => {
    expect(idProblem('a/b_c')).toBeNull();
    expect(idProblem('A/b')).not.toBeNull();
    expect(idProblem('a//b')).not.toBeNull();
    expect(idProblem('')).not.toBeNull();
    expect(typePath('guide/cargo/x')).toBe(
      '/datum/wiki_page/written/guide/cargo/x',
    );
    expect(typePath('a/2nd')).toBe('/datum/wiki_page/written/a/p_2nd');
  });
  it('picks one file per top-level folder', () => {
    expect(pageFile('Departments/Cargo')).toBe(
      'code/content/wiki/pages/departments.dm',
    );
    expect(pageFile('')).toBe('code/content/wiki/pages/home.dm');
  });
});

describe('the page snippet', () => {
  it('writes the datum in the style of the existing pages and reads back', () => {
    const code = pageSnippet({
      id: 'departments/x/new',
      title: 'New "page"',
      path: 'Departments/X',
      summary: 'A [summary]',
    });
    expect(code).toBe(
      '/datum/wiki_page/written/departments/x/new\n\tid = "departments/x/new"\n\ttitle = "New \\"page\\""\n\tpath = "Departments/X"\n\tsummary = "A \\[summary]"\n\tbody = {""}\n',
    );
    const slot = findPageSlots(code).find((s) => s.key === 'departments/x/new');
    expect(slot?.text).toBe('');
  });
});

describe('creating pages and folders on a temp copy', () => {
  it('a dry run writes nothing; a real one appends to the top folder file', () => {
    const root = worktree();
    const req = {
      id: 'departments/x/new',
      title: 'New',
      path: 'Departments/X',
    };
    const before = read(root, 'code/content/wiki/pages/departments.dm');
    const dry = createPage(root, req, true);
    expect(dry.ok && dry.newFile).toBe(false);
    expect(read(root, 'code/content/wiki/pages/departments.dm')).toBe(before);
    const done = createPage(root, req, false);
    expect(done.ok).toBe(true);
    const after = read(root, 'code/content/wiki/pages/departments.dm');
    expect(after.startsWith(before)).toBe(true);
    expect(after).toContain('/datum/wiki_page/written/departments/x/new');
    expect(findPageSlots(after).map((s) => s.key)).toContain(
      'departments/x/new',
    );
  });
  it('makes the file when the top folder has none, and refuses a used id or type', () => {
    const root = worktree();
    const a = createPage(
      root,
      { id: 'lore/one', title: 'One', path: 'Lore' },
      false,
    );
    expect(a.ok && a.newFile).toBe(true);
    expect(read(root, 'code/content/wiki/pages/lore.dm')).toContain(
      '// The Lore pages',
    );
    expect(
      createPage(root, { id: 'lore/one', title: 'Two', path: 'Lore' }, false)
        .ok,
    ).toBe(false);
    expect(
      createPage(root, { id: 'guide/a', title: 'Two', path: 'Lore' }, true).ok,
    ).toBe(false);
  });
  it('refuses bad values', () => {
    const root = worktree();
    for (const r of [
      { id: 'Bad Id', title: 'T', path: 'P' },
      { id: 'ok/id', title: 'say "x"', path: 'P' },
      { id: 'ok/id', title: 'T', path: 'P\nQ' },
      { id: 'ok/id', title: '', path: 'P' },
    ])
      expect(createPage(root, r, true).ok).toBe(false);
  });
  it('adds a folder README entry once', () => {
    const root = worktree();
    const r = createFolder(root, 'Departments/New', false);
    expect(r.ok).toBe(true);
    const src = read(root, 'code/content/wiki/readmes.dm');
    expect(
      findListSlots(src, 'wiki_folder_readmes', 'readme')?.slots.map(
        (s) => s.key,
      ),
    ).toEqual(['', 'Departments/New']);
    expect(createFolder(root, 'Departments/New', false).ok).toBe(false);
    expect(createFolder(root, 'bad"name', true).ok).toBe(false);
    expect(createFolder(root, '/x', true).ok).toBe(false);
  });
});
