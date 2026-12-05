import { afterEach, describe, expect, it } from 'bun:test';
import { act, cleanup, render } from '@testing-library/react';
import fixture from './__fixtures__/dm_blocks.json';
import { canonBlock, parseDoc, serializeDoc, wikiBlocks } from './blocks';
import {
  applyBlockOp,
  applyTableOp,
  type EditMode,
  normInline,
  readMarkup,
  renderMarkup,
} from './dom';
import {
  CHAT_MARKERS,
  chatDialect,
  dialectFormats,
  inlinePlain,
  parseInline,
  serializeInline,
  WIKI_DIALECT,
} from './inline';
import { searchLinks } from './links';
import { RichEditor } from './RichEditor';

afterEach(cleanup);

const wiki = WIKI_DIALECT;
const chat = chatDialect();

const ADVANCED: EditMode = { tier: 'advanced', multiline: true, dialect: wiki };
const CHAT_LINE: EditMode = { tier: 'basic', multiline: false, dialect: chat };
const CHAT_LINES: EditMode = { tier: 'basic', multiline: true, dialect: chat };
const WIKI_LINE: EditMode = { tier: 'basic', multiline: false, dialect: wiki };

function view(markup: string, mode: EditMode): HTMLElement {
  const root = document.createElement('div');
  renderMarkup(root, markup, mode);
  return root;
}

const roundTrip = (markup: string, mode: EditMode) =>
  readMarkup(view(markup, mode), mode);

describe('inline markup', () => {
  it('wiki dialect: formats, nesting and links', () => {
    const nodes = parseInline(
      'a **b *c* d** ~~e~~ __f__ [[x/y|Label]] [[z]]',
      wiki,
    );
    expect(inlinePlain(nodes)).toBe('a b c d e f Label z');
    expect(nodes.filter((n) => n.t === 'link')).toEqual([
      { t: 'link', id: 'x/y', label: 'Label' },
      { t: 'link', id: 'z', label: null },
    ]);
    expect(nodes.find((n) => n.t === 'fmt')).toMatchObject({ f: 'b' });
  });

  it('wiki dialect: a marker with no partner stays text', () => {
    for (const text of [
      '**open',
      'a * b * c',
      '5 ** 2',
      'snake__',
      '~~',
      '*',
      'a **b',
      '**',
      '[[unclosed',
    ]) {
      expect(inlinePlain(parseInline(text, wiki))).toBe(text);
      expect(serializeInline(parseInline(text, wiki), wiki)).toBe(text);
    }
    expect(serializeInline(parseInline('**a *b**', wiki), wiki)).toBe(
      '**a *b**',
    );
  });

  it('wiki dialect: writes back what it reads', () => {
    for (const text of [
      'plain',
      '**bold**',
      '*italic*',
      '__under__',
      '~~strike~~',
      '***both***',
      '**bold *and italic* text** after',
      'a **b** c *d* e [[id|label]] f',
      '[[a]] and [[b|B]]',
      '**bold [[link|label]]**',
      '',
    ]) {
      expect(serializeInline(parseInline(text, wiki), wiki)).toBe(text);
    }
  });

  it('chat dialect reads the markers the server renders', () => {
    // encode_html_emphasis(): "|" italic, "+" bold, "_" underline, applied in that order, pairs non-greedy.
    const nodes = parseInline('say +loud+ and |soft| and _low_ now', chat);
    expect(
      nodes.filter((n) => n.t === 'fmt').map((n) => (n.t === 'fmt' ? n.f : '')),
    ).toEqual(['b', 'i', 'u']);
    expect(inlinePlain(nodes)).toBe('say loud and soft and low now');
    expect(inlinePlain(parseInline('1 + 2', chat))).toBe('1 + 2');
    for (const text of [
      'say +loud+ now',
      '|a| +b+ _c_',
      '+bold |and italic|+ x',
      'no markers',
      '+unpaired',
      'a_b',
    ]) {
      expect(serializeInline(parseInline(text, chat), chat)).toBe(
        text.replace('a_b', 'a_b'),
      );
    }
  });

  it('chat dialect has no strikethrough and no links, and follows the server marker table', () => {
    expect(dialectFormats(chat)).toEqual(['b', 'i', 'u']);
    expect(dialectFormats(wiki)).toEqual(['b', 'i', 'u', 's']);
    expect(inlinePlain(parseInline('[[x]] ~~y~~', chat))).toBe('[[x]] ~~y~~');
    const custom = chatDialect({ '#': 'b' });
    expect(dialectFormats(custom)).toEqual(['b']);
    expect(serializeInline(parseInline('a #b# c', custom), custom)).toBe(
      'a #b# c',
    );
    expect(CHAT_MARKERS).toEqual({ '|': 'i', '+': 'b', _: 'u' });
  });
});

describe('block markup', () => {
  const SAMPLES = [
    'Just a paragraph.',
    'Two lines\nof one paragraph.\n\nThen another.',
    '## Heading\nText right after.\n- one\n- two\n\n1. first\n2. second\n> a note\n> [!tip] a tip\n> [!warning] careful\n> [!danger] no\n> [!info] fyi',
    ': Dose | 5 u\n: Half-life | 30 s\n\n| Name | Rate |\n| --- | --- |\n| [[chem/a|A]] | 1 |\n| B | 2 |\n---\nAfter the rule',
    '\n\nleading blank lines\n\n\n\nand a gap\n\n',
    '3. a numbered list that starts at three\n4. and goes on',
    '- one\n\n- two after a blank',
    'a | b\n|only one line\n|x|\n|y|\ntext',
    '  indented  \n   - bullet   \n',
    '',
    '\n',
  ];

  it('writes back byte for byte what it reads', () => {
    for (const markup of SAMPLES)
      expect(serializeDoc(parseDoc(markup))).toBe(markup);
  });

  it('reads the blocks the wiki window renders', () => {
    const blocks = wikiBlocks(SAMPLES[2]);
    expect(blocks).toEqual([
      { k: 'h', t: 'Heading' },
      { k: 'p', t: 'Text right after.' },
      { k: 'ul', items: ['one', 'two'] },
      { k: 'ol', items: ['first', 'second'] },
      { k: 'note', t: 'a note', tone: 'label' },
      { k: 'note', t: 'a tip', tone: 'good' },
      { k: 'note', t: 'careful', tone: 'average' },
      { k: 'note', t: 'no', tone: 'bad' },
      { k: 'note', t: 'fyi', tone: 'label' },
    ]);
  });

  it('reads tables, fact tables and rules', () => {
    expect(wikiBlocks(SAMPLES[3])).toEqual([
      {
        k: 'kv',
        rows: [
          ['Dose', '5 u'],
          ['Half-life', '30 s'],
        ],
      },
      {
        k: 'table',
        head: ['Name', 'Rate'],
        rows: [
          ['[[chem/a|A]]', '1'],
          ['B', '2'],
        ],
      },
      { k: 'hr' },
      { k: 'p', t: 'After the rule' },
    ]);
  });

  it('keeps markup it does not know as paragraph text', () => {
    expect(wikiBlocks(SAMPLES[7])).toEqual([
      { k: 'p', t: 'a | b |only one line |x| |y| text' },
    ]);
  });

  it('joins the lines of a paragraph with a space and trims them, as wiki_markup_blocks does', () => {
    expect(wikiBlocks('  one  \n  two\n\nthree')).toEqual([
      { k: 'p', t: 'one two' },
      { k: 'p', t: 'three' },
    ]);
  });

  it('numbers a list from one when it is written again from an edit, and keeps the source until then', () => {
    const doc = parseDoc(SAMPLES[5]);
    expect(canonBlock(doc.blocks[0])).toBe(
      '1. a numbered list that starts at three\n2. and goes on',
    );
    expect(serializeDoc(doc)).toBe(SAMPLES[5]);
    if (doc.blocks[0].k === 'ol') doc.blocks[0].items[1] = 'changed';
    expect(serializeDoc(doc)).toBe(
      '1. a numbered list that starts at three\n2. changed',
    );
  });
});

describe('the TS port of wiki_markup_blocks against the DM parser', () => {
  it('gives the blocks the game made for the real pages and READMEs', () => {
    expect(fixture.samples.length).toBeGreaterThan(10);
    for (const sample of fixture.samples) {
      expect({ id: sample.id, blocks: wikiBlocks(sample.markup) }).toEqual({
        id: sample.id,
        blocks: sample.blocks as ReturnType<typeof wikiBlocks>,
      });
    }
  });

  it('writes every one of those pages back unchanged, through the model and through the editor DOM', () => {
    for (const sample of fixture.samples) {
      expect(serializeDoc(parseDoc(sample.markup))).toBe(sample.markup);
      expect({
        id: sample.id,
        text: roundTrip(sample.markup, ADVANCED),
      }).toEqual({ id: sample.id, text: sample.markup });
    }
  });
});

describe('the editing view', () => {
  it('round trips every tier and dialect without a change', () => {
    const samples: [string, EditMode][] = [
      ['say +loud+ and |soft| _x_', CHAT_LINE],
      ['|+nested+| in a different order +|than|+ the editor writes', CHAT_LINE],
      ['line one\nline +two+\n\nline four', CHAT_LINES],
      ['trailing newline\n', CHAT_LINES],
      ['**bold** and ~~strike~~ in one line', WIKI_LINE],
      [
        '## Title\n*intro* with a [[a/b|link]] and [[c]]\n- **x**\n- y\n> [!warning] mind it\n\n| a | b |\n|---|---|\n| 1 | 2 |',
        ADVANCED,
      ],
      ['x'.repeat(200), ADVANCED],
      ['', ADVANCED],
      ['', CHAT_LINE],
    ];
    for (const [markup, mode] of samples)
      expect(roundTrip(markup, mode)).toBe(markup);
  });

  it('writes an edited block canonically and leaves the others as they were', () => {
    const source =
      'First paragraph,\nwrapped on two lines.\n\n## Heading\n3. odd number\n4. two';
    const root = view(source, ADVANCED);
    const p = root.querySelector('p') as HTMLElement;
    p.appendChild(document.createTextNode(' More.'));
    expect(readMarkup(root, ADVANCED)).toBe(
      'First paragraph, wrapped on two lines. More.\n\n## Heading\n3. odd number\n4. two',
    );
  });

  it('reads what a browser makes of typing: bold tags, styled spans, line breaks, stray divs', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<p>one <b>bold</b> <span style="font-style: italic">it</span> <strong><em>both</em></strong> <u>under</u> <strike>gone</strike></p>' +
      '<div>second<br>third</div><div><br></div><h1>Head</h1><ul><li>a</li><li>b<ul><li>nested</li></ul></li></ul>';
    expect(readMarkup(root, ADVANCED)).toBe(
      'one **bold** *it* ***both*** __under__ ~~gone~~\n\nsecond\n\nthird\n## Head\n- a\n- b\n- nested',
    );
  });

  it('drops formats a dialect cannot write instead of corrupting the text', () => {
    const root = document.createElement('div');
    root.innerHTML = '<div>a <strike>no</strike> <b>yes</b></div>';
    expect(readMarkup(root, CHAT_LINES)).toBe('a no +yes+');
  });

  it('never lets HTML through: tags become their text content', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<p>safe <img src=x onerror=alert(1)><script>alert(1)</script><a href="javascript:alert(1)">click</a> end</p>';
    const out = readMarkup(root, ADVANCED);
    expect(out).toBe('safe click end');
    expect(out).not.toContain('<');
  });

  it('keeps text that merely looks like markup, as text', () => {
    // A typed "**" with no partner is text on the way in and on the way out.
    const root = document.createElement('div');
    renderMarkup(root, 'price is 5 ** 2 and [[unclosed', ADVANCED);
    expect(root.textContent).toBe('price is 5 ** 2 and [[unclosed');
    expect(readMarkup(root, ADVANCED)).toBe('price is 5 ** 2 and [[unclosed');
  });

  it('shows a link as its label, or its target title, and reads it back as a link', () => {
    const mode: EditMode = {
      ...ADVANCED,
      titles: new Map([['a/b', 'Article B']]),
    };
    const root = view('see [[a/b]] and [[a/b|that one]] and [[nope]]', mode);
    expect([...root.querySelectorAll('a')].map((a) => a.textContent)).toEqual([
      'Article B',
      'that one',
      'nope',
    ]);
    expect(root.querySelectorAll('.RichEditor__link--dead').length).toBe(1);
    expect(readMarkup(root, mode)).toBe(
      'see [[a/b]] and [[a/b|that one]] and [[nope]]',
    );
  });

  it('the basic single line has one line however the browser breaks it', () => {
    const root = document.createElement('div');
    root.innerHTML = 'a<br>b<div>c</div>';
    expect(readMarkup(root, CHAT_LINE)).toBe('a b c');
  });

  it('normInline is stable', () => {
    for (const t of ['**a** *b*', '+a+', '']) {
      expect(normInline(normInline(t, wiki), wiki)).toBe(normInline(t, wiki));
    }
  });
});

describe('block operations', () => {
  it('turns a paragraph into a heading, list and callout, and back', () => {
    let doc = parseDoc('Some text\n\nOther');
    doc = applyBlockOp(doc, 0, { type: 'heading' }).doc;
    expect(serializeDoc(doc)).toBe('## Some text\n\nOther');
    doc = applyBlockOp(doc, 0, { type: 'heading' }).doc;
    expect(serializeDoc(doc)).toBe('Some text\n\nOther');
    doc = applyBlockOp(doc, 1, { type: 'list', k: 'ul' }).doc;
    expect(serializeDoc(doc)).toBe('Some text\n\n- Other');
    doc = applyBlockOp(doc, 1, { type: 'list', k: 'ol' }).doc;
    expect(serializeDoc(doc)).toBe('Some text\n\n1. Other');
    doc = applyBlockOp(doc, 0, { type: 'note', tone: 'danger' }).doc;
    expect(serializeDoc(doc)).toBe('> [!danger] Some text\n\n1. Other');
  });

  it('inserts a table, fact rows and a rule after the current block, and grows the table', () => {
    let doc = parseDoc('Intro');
    doc = applyBlockOp(doc, 0, { type: 'table' }).doc;
    expect(serializeDoc(doc)).toBe(
      'Intro\n| Column 1 | Column 2 |\n| --- | --- |\n|  |  |',
    );
    doc = applyTableOp(doc, { block: 1, row: 0, col: 0 }, 'row-below');
    doc = applyTableOp(doc, { block: 1, row: 0, col: 1 }, 'col-right');
    expect(wikiBlocks(serializeDoc(doc))[1]).toEqual({
      k: 'table',
      head: ['Column 1', 'Column 2', 'Column 3'],
      rows: [
        ['', '', ''],
        ['', '', ''],
      ],
    });
    doc = applyBlockOp(doc, 0, { type: 'facts' }).doc;
    doc = applyBlockOp(doc, 0, { type: 'rule' }).doc;
    expect(wikiBlocks(serializeDoc(doc)).map((b) => b.k)).toEqual([
      'p',
      'hr',
      'kv',
      'table',
    ]);
  });

  it('keeps two lists of one kind apart', () => {
    let doc = parseDoc('- a\n- b');
    doc = applyBlockOp(doc, 0, { type: 'list', k: 'ol' }).doc;
    const out = serializeDoc(doc);
    expect(out.startsWith('1. a\n2. b')).toBe(true);
  });
});

describe('link search', () => {
  const index = [
    ['med/index', 'Medical reference', 'Medical', 'How to read the pages'],
    ['chem/purity', 'Purity', 'Game/Chemistry', 'Contaminants and grade'],
    [
      'guide/chemistry/lab',
      'Working the chemistry lab',
      'Departments/Research/Guides',
      'From the dispenser',
    ],
  ] as const;

  it('ranks title matches first, then ids, paths and summaries', () => {
    expect(searchLinks(index, 'chem').map((r) => r[0])).toEqual([
      'guide/chemistry/lab',
      'chem/purity',
    ]);
    expect(searchLinks(index, 'purity')[0][0]).toBe('chem/purity');
    expect(searchLinks(index, 'dispenser')[0][0]).toBe('guide/chemistry/lab');
    expect(searchLinks(index, 'zzz')).toEqual([]);
    expect(searchLinks(index, '').length).toBe(3);
  });
});

describe('RichEditor', () => {
  it('draws the basic tier as a single line with the chat markup, and no toolbar', () => {
    const { container } = render(<RichEditor value="say +loud+ now" />);
    const content = container.querySelector(
      '.RichEditor__content',
    ) as HTMLElement;
    expect(content.querySelector('b')?.textContent).toBe('loud');
    expect(container.querySelector('.RichEditor__toolbar')).toBeNull();
    expect(content.getAttribute('contenteditable')).toBe('true');
  });

  it('draws the advanced tier with its toolbar and blocks', () => {
    const { container } = render(
      <RichEditor
        tier="advanced"
        value={'## Title\n- a\n> [!tip] hint\n---'}
        links={[['x', 'X', 'P', 'S']]}
      />,
    );
    const content = container.querySelector(
      '.RichEditor__content',
    ) as HTMLElement;
    expect(content.querySelector('h3')?.textContent).toBe('Title');
    expect(content.querySelectorAll('li').length).toBe(1);
    expect(content.querySelector('blockquote')?.getAttribute('data-tone')).toBe(
      'tip',
    );
    expect(content.querySelector('hr')).not.toBeNull();
    expect(container.querySelector('.RichEditor__toolbar')).not.toBeNull();
    // bold italic underline strike | heading ul ol | 4 callouts | table facts rule link | help, source
    expect(
      container.querySelectorAll('.RichEditor__toolbar .Button').length,
    ).toBe(4 + 3 + 4 + 4 + 1 + 1);
  });

  it('follows the value from outside and keeps the markup when nothing changed', () => {
    const { container, rerender } = render(
      <RichEditor value="one" tier="advanced" />,
    );
    const content = container.querySelector(
      '.RichEditor__content',
    ) as HTMLElement;
    expect(content.textContent).toBe('one');
    act(() => rerender(<RichEditor value="two **b**" tier="advanced" />));
    expect(content.textContent).toBe('two b');
    expect(
      readMarkup(content, { tier: 'advanced', multiline: true, dialect: wiki }),
    ).toBe('two **b**');
  });

  it('reports a change read from the view', () => {
    const seen: string[] = [];
    const { container } = render(
      <RichEditor value="abc" tier="advanced" onChange={(v) => seen.push(v)} />,
    );
    const content = container.querySelector(
      '.RichEditor__content',
    ) as HTMLElement;
    content.querySelector('p')?.appendChild(document.createTextNode('d'));
    act(() => {
      content.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(seen).toEqual(['abcd']);
  });

  it('turns a typed block marker into that block', () => {
    const seen: string[] = [];
    const { container } = render(
      <RichEditor value="" tier="advanced" onChange={(v) => seen.push(v)} />,
    );
    const content = container.querySelector(
      '.RichEditor__content',
    ) as HTMLElement;
    const p = content.querySelector('p') as HTMLElement;
    p.textContent = '- first';
    act(() => {
      content.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(content.querySelector('ul li')?.textContent).toBe('first');
    expect(seen[seen.length - 1]).toBe('- first');
  });

  it('draws a typed pair of markers or a typed link as what it reads as, and reports the same markup', () => {
    const seen: string[] = [];
    const { container } = render(
      <RichEditor value="" tier="advanced" onChange={(v) => seen.push(v)} />,
    );
    const content = container.querySelector(
      '.RichEditor__content',
    ) as HTMLElement;
    (content.querySelector('p') as HTMLElement).textContent =
      'a *b* and [[x|X]] and 5 * 3 * 2';
    act(() => {
      content.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(content.querySelector('i')?.textContent).toBe('b');
    expect(content.querySelector('a[data-id="x"]')?.textContent).toBe('X');
    expect(seen[seen.length - 1]).toBe('a *b* and [[x|X]] and 5 * 3 * 2');
  });

  it('submits on Enter in a single line and does not add a line', () => {
    const sent: string[] = [];
    const { container } = render(
      <RichEditor value="hello" onEnter={(v) => sent.push(v)} />,
    );
    const content = container.querySelector(
      '.RichEditor__content',
    ) as HTMLElement;
    const event = new KeyboardEvent('keydown', {
      key: 'Enter',
      bubbles: true,
      cancelable: true,
    });
    act(() => {
      content.dispatchEvent(event);
    });
    expect(sent).toEqual(['hello']);
    expect(event.defaultPrevented).toBe(true);
  });

  it('refuses text past maxLength', () => {
    const seen: string[] = [];
    const { container } = render(
      <RichEditor value="abc" maxLength={4} onChange={(v) => seen.push(v)} />,
    );
    const content = container.querySelector(
      '.RichEditor__content',
    ) as HTMLElement;
    content.appendChild(document.createTextNode('defgh'));
    act(() => {
      content.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(seen).toEqual([]);
    expect(content.textContent).toBe('abc');
  });
});
