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
import { handleApi, isLocal } from './api';
import { changed, diffLines } from './diff';
import {
  dmLiteral,
  encodeDmString,
  findListSlots,
  findPageSlots,
  insertEntry,
  locatePage,
  readDmString,
  resolve,
  save,
} from './source';

const PAGES = `// Guides.

/datum/wiki_page/guide

/datum/wiki_page/guide/one
	id = "guide/one"
	title = "One"
	path = "Guides"
	body = {"First paragraph with a link \\[\\[guide/two|Two]].
## A heading
- bullet "quoted"
- bullet two"}

/datum/wiki_page/guide/two
	id = "guide/two"
	title = "Two"
	body = "A one line body with \\[\\[guide/one]] in it."

/datum/wiki_page/guide/three
	id = "guide/three"
	title = "Interpolated"
	body = {"Has an [expression] inside."}

/datum/wiki_page/guide/four
	id = "guide/four"
	title = "Joined"
	body = {"Part one"} + {" part two"}
`;

const READMES = `// The READMEs.
GLOBAL_LIST_INIT(wiki_folder_readmes, list(
	"" = {"Home text.
## Section
- a \\[\\[guide/one]]"},
	// A comment between entries.
	"Departments" = "One folder per department.",
	"Departments/*/Jobs" = "Jobs of a department.",
))

GLOBAL_LIST_INIT(wiki_folder_templates, list(
	"Game" = "Template %name",
))
`;

const NOTES = `// Notes.
GLOBAL_LIST_INIT(wiki_notes, list(
))
`;

const dirs: string[] = [];
function worktree(): string {
  const root = mkdtempSync(join(tmpdir(), 'wiki-live-'));
  dirs.push(root);
  mkdirSync(join(root, 'code/content/wiki/pages'), { recursive: true });
  writeFileSync(join(root, 'code/content/wiki/pages/guides.dm'), PAGES);
  writeFileSync(join(root, 'code/content/wiki/readmes.dm'), READMES);
  writeFileSync(join(root, 'code/content/wiki/notes.dm'), NOTES);
  return root;
}
afterEach(() => {
  for (const d of dirs.splice(0)) rmSync(d, { recursive: true, force: true });
});
const read = (root: string, f: string) => readFileSync(join(root, f), 'utf8');

describe('DM string escaping', () => {
  it('escapes the characters a braced string cannot hold', () => {
    expect(encodeDmString('a [[x|y]] b', true)).toBe('a \\[\\[x|y]] b');
    expect(encodeDmString('back\\slash', true)).toBe('back\\\\slash');
    expect(encodeDmString('say "hi"', true)).toBe('say "hi"');
    expect(encodeDmString('ends with a quote"', true)).toBe(
      'ends with a quote"',
    );
    expect(encodeDmString('quote then brace "} here', true)).toBe(
      'quote then brace \\"} here',
    );
    expect(encodeDmString('say "hi" [x]', false)).toBe('say \\"hi\\" \\[x]');
    expect(encodeDmString('two\nlines', false)).toBe('two\\nlines');
  });

  it('reads back what it writes, for any text', () => {
    const texts = [
      'plain',
      '[[a|b]] and [c]',
      'q"}',
      '"}"}',
      'back\\\\slash\\n',
      'a\nb\n\nc',
      '\\[',
      'trailing backslash \\',
      '{" nested "}',
      '',
      '[',
      ']',
      '"',
    ];
    for (const text of texts) {
      for (const braced of [true, false]) {
        if (!braced && text.includes('\n')) continue;
        const literal = dmLiteral(text, braced);
        const read = readDmString(`${literal}\nrest`, 0);
        expect({ text, ok: read?.text }).toEqual({ text, ok: text });
        expect(read?.end).toBe(literal.length);
      }
    }
  });

  it('refuses a string it could not write back exactly', () => {
    expect(readDmString('{"has [expr] inside"}', 0)?.text).toBeNull();
    expect(readDmString('"macro \\the thing"', 0)?.text).toBeNull();
    expect(readDmString('{"fine \\[ok]"}', 0)?.text).toBe('fine [ok]');
  });
});

describe('finding the slots', () => {
  it('finds every page body with its id, including the one line form', () => {
    const slots = findPageSlots(PAGES);
    expect(slots.map((s) => s.key)).toEqual([
      'guide/one',
      'guide/two',
      'guide/three',
      'guide/four',
    ]);
    expect(slots[0].text).toBe(
      'First paragraph with a link [[guide/two|Two]].\n## A heading\n- bullet "quoted"\n- bullet two',
    );
    expect(slots[0].braced).toBe(true);
    expect(slots[1].text).toBe('A one line body with [[guide/one]] in it.');
    expect(slots[1].braced).toBe(false);
    expect(slots[2].text).toBeNull();
    expect(slots[3].text).toBeNull();
  });

  it('finds the README entries and skips the template table', () => {
    const found = findListSlots(READMES, 'wiki_folder_readmes', 'readme');
    expect(found?.slots.map((s) => s.key)).toEqual([
      '',
      'Departments',
      'Departments/*/Jobs',
    ]);
    expect(found?.slots[0].text).toBe(
      'Home text.\n## Section\n- a [[guide/one]]',
    );
    expect(found?.slots[1].text).toBe('One folder per department.');
  });
});

describe('saving', () => {
  it('changes only the edited string and keeps every other byte', () => {
    const root = worktree();
    const before = read(root, 'code/content/wiki/pages/guides.dm');
    const old = (resolve(root, { id: 'guide/one' }) as { text: string }).text;
    const next = old.replace('First paragraph', 'Edited paragraph');
    const r = save(root, {
      kind: 'page',
      key: 'guide/one',
      base: old,
      text: next,
    });
    expect(r.ok).toBe(true);
    const after = read(root, 'code/content/wiki/pages/guides.dm');
    const lines = diffLines(before, after);
    expect(changed(lines)).toBe(2);
    expect(
      lines
        .filter((l) => l.op !== ' ')
        .map((l) => l.text.replace(/ with a link.*$/, '')),
    ).toEqual(['\tbody = {"First paragraph', '\tbody = {"Edited paragraph']);
    // Other pages and the file around it are untouched.
    expect(after.startsWith('// Guides.\n\n/datum/wiki_page/guide\n')).toBe(
      true,
    );
    expect(
      after.endsWith(
        before.slice(before.indexOf('/datum/wiki_page/guide/two')),
      ),
    ).toBe(true);
    expect(locatePage(root, 'guide/one')?.slot.text).toBe(next);
  });

  it('escapes brackets, quotes and backslashes in what is written', () => {
    const root = worktree();
    const old = (resolve(root, { id: 'guide/one' }) as { text: string }).text;
    const text =
      'A [[link|label]] and "quotes" and back\\slash and a "} tail\n> [!tip] done';
    expect(
      save(root, { kind: 'page', key: 'guide/one', base: old, text }).ok,
    ).toBe(true);
    const file = read(root, 'code/content/wiki/pages/guides.dm');
    expect(file).toContain(
      'A \\[\\[link|label]] and "quotes" and back\\\\slash and a \\"} tail',
    );
    expect((resolve(root, { id: 'guide/one' }) as { text: string }).text).toBe(
      text,
    );
    expect((resolve(root, { id: 'guide/two' }) as { text: string }).text).toBe(
      'A one line body with [[guide/one]] in it.',
    );
  });

  it('keeps a one line body one line, and braces it when it gains a line', () => {
    const root = worktree();
    const old = 'A one line body with [[guide/one]] in it.';
    expect(
      save(root, {
        kind: 'page',
        key: 'guide/two',
        base: old,
        text: 'Short "one" [[x]].',
      }).ok,
    ).toBe(true);
    expect(read(root, 'code/content/wiki/pages/guides.dm')).toContain(
      '\tbody = "Short \\"one\\" \\[\\[x]]."\n',
    );
    expect(
      save(root, {
        kind: 'page',
        key: 'guide/two',
        base: 'Short "one" [[x]].',
        text: 'Two\nlines',
      }).ok,
    ).toBe(true);
    expect(read(root, 'code/content/wiki/pages/guides.dm')).toContain(
      '\tbody = {"Two\nlines"}\n',
    );
  });

  it('refuses a stale base and a string that cannot be edited', () => {
    const root = worktree();
    const stale = save(root, {
      kind: 'page',
      key: 'guide/one',
      base: 'not what is there',
      text: 'x',
    });
    expect(stale.ok).toBe(false);
    expect(!stale.ok && stale.current).toContain('First paragraph');
    const locked = save(root, {
      kind: 'page',
      key: 'guide/three',
      base: '',
      text: 'x',
    });
    expect(!locked.ok && locked.error).toContain('cannot be edited');
    expect(read(root, 'code/content/wiki/pages/guides.dm')).toBe(PAGES);
    expect(
      save(root, { kind: 'page', key: 'guide/none', base: '', text: 'x' }).ok,
    ).toBe(false);
  });

  it('writes a folder README, quoted or braced, and the root one', () => {
    const root = worktree();
    expect(
      save(root, {
        kind: 'readme',
        key: 'Departments',
        base: 'One folder per department.',
        text: 'Every department, one folder each.',
      }).ok,
    ).toBe(true);
    const home = (resolve(root, { folder: '' }) as { text: string }).text;
    expect(
      save(root, {
        kind: 'readme',
        key: '',
        base: home,
        text: `${home}\n- [[x]]`,
      }).ok,
    ).toBe(true);
    const file = read(root, 'code/content/wiki/readmes.dm');
    expect(file).toContain(
      '\t"Departments" = "Every department, one folder each.",\n',
    );
    expect(file).toContain('- a \\[\\[guide/one]]\n- \\[\\[x]]"},');
    expect(file).toContain('// A comment between entries.');
    expect(file).toContain('GLOBAL_LIST_INIT(wiki_folder_templates');
    expect(() => resolve(root, { folder: 'Game' })).toThrow();
  });

  it('keeps notes for generated pages: adds, edits and removes an entry', () => {
    const root = worktree();
    const generated = resolve(root, { id: 'med/cond/x' });
    expect(generated).toMatchObject({
      kind: 'generated',
      text: '',
      file: 'code/content/wiki/notes.dm',
    });
    expect(
      save(root, {
        kind: 'generated',
        key: 'med/cond/x',
        base: '',
        text: 'A note with [[guide/one]].\n- point',
      }).ok,
    ).toBe(true);
    expect(read(root, 'code/content/wiki/notes.dm')).toBe(
      `${NOTES.replace('))\n', '')}\t"med/cond/x" = {"A note with \\[\\[guide/one]].\n- point"},\n))\n`,
    );
    expect((resolve(root, { id: 'med/cond/x' }) as { text: string }).text).toBe(
      'A note with [[guide/one]].\n- point',
    );
    expect(
      save(root, { kind: 'generated', key: 'chem/y', base: '', text: 'Second' })
        .ok,
    ).toBe(true);
    expect(
      save(root, {
        kind: 'generated',
        key: 'med/cond/x',
        base: 'A note with [[guide/one]].\n- point',
        text: 'Edited',
      }).ok,
    ).toBe(true);
    expect(
      findListSlots(
        read(root, 'code/content/wiki/notes.dm'),
        'wiki_notes',
        'note',
      )?.slots.map((s) => [s.key, s.text]),
    ).toEqual([
      ['med/cond/x', 'Edited'],
      ['chem/y', 'Second'],
    ]);
    // An emptied note is no entry.
    expect(
      save(root, {
        kind: 'generated',
        key: 'med/cond/x',
        base: 'Edited',
        text: '  ',
      }).ok,
    ).toBe(true);
    expect(
      findListSlots(
        read(root, 'code/content/wiki/notes.dm'),
        'wiki_notes',
        'note',
      )?.slots.map((s) => s.key),
    ).toEqual(['chem/y']);
    expect(
      save(root, { kind: 'generated', key: 'chem/y', base: 'Stale', text: 'x' })
        .ok,
    ).toBe(false);
  });

  it('adds an entry in the layout of the others', () => {
    const r = insertEntry(
      READMES,
      'wiki_folder_readmes',
      'Lore',
      'The setting.',
    );
    expect(r.ok && r.src).toContain(
      '\t"Departments/*/Jobs" = "Jobs of a department.",\n\t"Lore" = "The setting.",\n))',
    );
    expect(
      insertEntry(READMES, 'wiki_folder_readmes', 'Departments', 'x').ok,
    ).toBe(false);
  });

  it('leaves no temporary file behind', () => {
    const root = worktree();
    save(root, {
      kind: 'page',
      key: 'guide/two',
      base: 'A one line body with [[guide/one]] in it.',
      text: 'x',
    });
    const names = new Bun.Glob('**/*.tmp').scanSync({
      cwd: join(root, 'code'),
    });
    expect([...names]).toEqual([]);
  });
});

describe('the endpoint', () => {
  const req = (url: string, init?: RequestInit) => new Request(url, init);

  it('answers loopback only', () => {
    expect(
      isLocal(req('http://localhost:5310/api/source?id=x'), '127.0.0.1'),
    ).toBe(true);
    expect(
      isLocal(req('http://127.0.0.1:5310/api/source?id=x'), '::ffff:127.0.0.1'),
    ).toBe(true);
    expect(
      isLocal(req('http://localhost:5310/api/source?id=x'), '192.168.1.5'),
    ).toBe(false);
    expect(
      isLocal(req('http://example.com:5310/api/source?id=x'), '127.0.0.1'),
    ).toBe(false);
    expect(
      isLocal(
        req('http://localhost:5310/api/save', {
          method: 'POST',
          headers: { origin: 'http://evil.example' },
        }),
        '127.0.0.1',
      ),
    ).toBe(false);
    expect(
      isLocal(
        req('http://localhost:5310/api/save', {
          method: 'POST',
          headers: { origin: 'http://localhost:5310' },
        }),
        '127.0.0.1',
      ),
    ).toBe(true);
  });

  it('reads and saves through the routes, in the worktree it was given', async () => {
    const root = worktree();
    const get = await handleApi(
      req('http://localhost:5310/api/source?id=guide/two'),
      '127.0.0.1',
      root,
    );
    expect(((await get?.json()) as { text: string }).text).toContain(
      'A one line body',
    );
    const post = await handleApi(
      req('http://localhost:5310/api/save', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          kind: 'page',
          key: 'guide/two',
          base: 'A one line body with [[guide/one]] in it.',
          text: 'Saved.',
        }),
      }),
      '127.0.0.1',
      root,
    );
    expect(post?.status).toBe(200);
    expect(read(root, 'code/content/wiki/pages/guides.dm')).toContain(
      'body = "Saved."',
    );
    const refused = await handleApi(
      req('http://localhost:5310/api/source?id=guide/two'),
      '10.0.0.2',
      root,
    );
    expect(refused?.status).toBe(403);
    const bad = await handleApi(
      req('http://localhost:5310/api/save', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ kind: 'file', key: '../x', base: '', text: '' }),
      }),
      '127.0.0.1',
      root,
    );
    expect(bad?.status).toBe(400);
    expect(
      await handleApi(
        req('http://localhost:5310/wiki/x.json'),
        '127.0.0.1',
        root,
      ),
    ).toBeNull();
  });
});

describe('diff', () => {
  it('lists what was removed and added', () => {
    expect(
      diffLines('a\nb\nc', 'a\nB\nc\nd').map((l) => `${l.op}${l.text}`),
    ).toEqual([' a', '-b', '+B', ' c', '+d']);
    expect(changed(diffLines('same', 'same'))).toBe(0);
    expect(diffLines('', 'x').map((l) => l.op)).toEqual(['+']);
  });
});
