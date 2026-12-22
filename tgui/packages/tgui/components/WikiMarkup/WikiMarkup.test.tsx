import { describe, expect, it } from 'bun:test';
import fixture from './__fixtures__/dm_blocks.json';
import { canonBlock, parseDoc, serializeDoc, wikiBlocks } from './blocks';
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

const wiki = WIKI_DIALECT;
const chat = chatDialect();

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

  it('wiki dialect: a folder link keeps its trailing slash', () => {
    const text = 'Open [[Departments/Medical/Drugs/|drugs]] now';
    const nodes = parseInline(text, wiki);
    expect(nodes.filter((n) => n.t === 'link')).toEqual([
      { t: 'link', id: 'Departments/Medical/Drugs/', label: 'drugs' },
    ]);
    expect(inlinePlain(nodes)).toBe('Open drugs now');
    expect(serializeInline(nodes, wiki)).toBe(text);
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
      { k: 'p', t: 'a | b\n|only one line\n|x|\n|y|\ntext' },
    ]);
  });

  it('keeps the line breaks of a paragraph and trims each line, as wiki_markup_blocks does', () => {
    expect(wikiBlocks('  one  \n  two\n\nthree')).toEqual([
      { k: 'p', t: 'one\ntwo' },
      { k: 'p', t: 'three' },
    ]);
  });

  it('adds a blank line of space for each blank line past the first', () => {
    expect(wikiBlocks('a\n\n\n\nb')).toEqual([
      { k: 'p', t: 'a' },
      { k: 'sp' },
      { k: 'sp' },
      { k: 'p', t: 'b' },
    ]);
    expect(wikiBlocks('a\n\nb\n- x\n\n\n## H')).toEqual([
      { k: 'p', t: 'a' },
      { k: 'p', t: 'b' },
      { k: 'ul', items: ['x'] },
      { k: 'sp' },
      { k: 'h', t: 'H' },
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

  it('writes every one of those pages back unchanged', () => {
    for (const sample of fixture.samples) {
      expect(serializeDoc(parseDoc(sample.markup))).toBe(sample.markup);
    }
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
