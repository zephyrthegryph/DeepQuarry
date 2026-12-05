import { afterEach, describe, expect, it } from 'bun:test';
import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { useState } from 'react';
import { parseDoc, serializeDoc } from './blocks';
import type { LinkRow } from './links';
import {
  inlineRule,
  markdownToWiki,
  resolveTarget,
  typedBlock,
} from './markdown';
import { RichEditor } from './RichEditor';

afterEach(cleanup);

const ROWS: LinkRow[] = [
  ['med/cond/burns', 'Burns', 'Medical', 'Heat injuries'],
  ['dept/security', 'Security department', 'Departments', ''],
];

describe('markdown rules (pure)', () => {
  it('resolves a link target by id, by title, or leaves it', () => {
    expect(resolveTarget('med/cond/burns', ROWS)).toBe('med/cond/burns');
    expect(resolveTarget('burns', ROWS)).toBe('med/cond/burns');
    expect(resolveTarget('Security Department', ROWS)).toBe('dept/security');
    expect(resolveTarget('nowhere', ROWS)).toBe('nowhere');
  });
  it('_i_ becomes *i* once the closing underscore is typed, not inside words', () => {
    expect(inlineRule('say _hi_', ROWS)).toEqual({
      from: 4,
      to: 8,
      text: '*hi*',
    });
    expect(inlineRule('snake_case_', ROWS)).toBeNull();
    expect(inlineRule('__u_', ROWS)).toBeNull();
    expect(inlineRule('_ x_', ROWS)).toBeNull();
  });
  it('[label](page) becomes a wiki link; a title resolves; unknown stays a link', () => {
    expect(inlineRule('see [heat](Burns)', ROWS)?.text).toBe(
      '[[med/cond/burns|heat]]',
    );
    expect(inlineRule('[Burns](med/cond/burns)', ROWS)?.text).toBe(
      '[[med/cond/burns]]',
    );
    expect(inlineRule('[x](nowhere)', ROWS)?.text).toBe('[[nowhere|x]]');
  });
  it('a chunk typed or inserted at once converts everything it completes', () => {
    const before = 'x _a_ y [l](Burns) z';
    expect(inlineRule(before, ROWS, before.length)?.text).toBe(
      '*a* y [[med/cond/burns|l]] z',
    );
    // Text typed earlier is left alone.
    expect(inlineRule('_a_ b', ROWS, 1)).toBeNull();
  });
  it('knows each block marker', () => {
    expect(typedBlock('# a')).toEqual({ k: 'h', t: 'a' });
    expect(typedBlock('### a')).toEqual({ k: 'h', t: 'a' });
    expect(typedBlock('## ')).toEqual({ k: 'h', t: '' });
    expect(typedBlock('- a')).toEqual({ k: 'ul', items: ['a'] });
    expect(typedBlock('* a')).toEqual({ k: 'ul', items: ['a'] });
    expect(typedBlock('1. a')).toEqual({ k: 'ol', items: ['a'] });
    expect(typedBlock('> a')).toEqual({ k: 'note', t: 'a', tone: 'info' });
    for (const tone of ['tip', 'warning', 'danger', 'info'] as const)
      expect(typedBlock(`> [!${tone}] a`)).toEqual({ k: 'note', t: 'a', tone });
    expect(typedBlock('plain')).toBeNull();
  });
  it('pasted markdown becomes wiki markup, and writes back as such', () => {
    const md = '# Title\n* one\n* two _x_\n[b](Burns)';
    const wiki = markdownToWiki(md, ROWS);
    expect(wiki).toBe('## Title\n- one\n- two *x*\n[[med/cond/burns|b]]');
    expect(serializeDoc(parseDoc(wiki))).toBe(wiki);
  });
});

function Harness(props: { value: string; onChange: (v: string) => void }) {
  const [value, setValue] = useState(props.value);
  return (
    <RichEditor
      value={value}
      tier="advanced"
      links={ROWS}
      onChange={(v) => {
        setValue(v);
        props.onChange(v);
      }}
    />
  );
}

function setup(value = '', onChange: (v: string) => void = () => {}) {
  const r = render(<Harness value={value} onChange={onChange} />);
  const content = r.container.querySelector(
    '.RichEditor__content',
  ) as HTMLElement;
  return { ...r, content };
}

/** Sets the caret's paragraph text, puts the caret at its end and fires the input the browser would. */
function typeInto(content: HTMLElement, text: string, selector = 'p') {
  const p = content.querySelector(selector) as HTMLElement;
  p.textContent = text;
  const t = p.firstChild as Text;
  const range = document.createRange();
  range.setStart(t, text.length);
  range.collapse(true);
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
  act(() => {
    content.dispatchEvent(new Event('input', { bubbles: true }));
  });
}

describe('markdown typing in the editor', () => {
  const seen: string[] = [];
  const last = () => seen[seen.length - 1];
  const make = (value = '') => {
    seen.length = 0;
    return setup(value, (v) => seen.push(v));
  };

  for (const [typed, tag, written] of [
    ['# Hi', 'h3', '## Hi'],
    ['## Hi', 'h3', '## Hi'],
    ['### Hi', 'h3', '## Hi'],
    ['- Hi', 'ul li', '- Hi'],
    ['* Hi', 'ul li', '- Hi'],
    ['1. Hi', 'ol li', '1. Hi'],
    ['> Hi', 'blockquote', '> Hi'],
    ['> [!tip] Hi', 'blockquote', '> [!tip] Hi'],
    ['> [!warning] Hi', 'blockquote', '> [!warning] Hi'],
    ['> [!danger] Hi', 'blockquote', '> [!danger] Hi'],
    ['> [!info] Hi', 'blockquote', '> Hi'],
  ] as const) {
    it(`block rule: ${typed}`, () => {
      const { content } = make();
      typeInto(content, typed);
      expect(content.querySelector(tag)).not.toBeNull();
      expect(last()).toBe(written);
    });
  }

  it('block rule: a bare marker makes an empty block at once', () => {
    const { content } = make();
    typeInto(content, '## ');
    expect(content.querySelector('h3')).not.toBeNull();
  });

  it('a converted block keeps its own line apart from the next one', () => {
    const { content } = make();
    typeInto(content, '> n');
    typeInto(content, '- item', 'p');
    expect(last()).toBe('> n\n- item');
  });

  it('block rule: --- makes a rule', () => {
    const { content } = make();
    typeInto(content, '---');
    expect(content.querySelector('hr')).not.toBeNull();
    expect(last()).toBe('---');
  });

  it('block rule: a fact row', () => {
    const { content } = make();
    typeInto(content, ': Pay | 100');
    expect(content.querySelector('[data-k="kv"], table')).not.toBeNull();
    expect(last()).toBe(': Pay | 100');
  });

  it('block rule: a typed table row and Enter make a table', () => {
    const { content } = make();
    typeInto(content, '| a | b |');
    expect(content.querySelector('table')).toBeNull();
    const enter = new KeyboardEvent('keydown', {
      key: 'Enter',
      bubbles: true,
      cancelable: true,
    });
    act(() => {
      content.dispatchEvent(enter);
    });
    expect(enter.defaultPrevented).toBe(true);
    expect(content.querySelectorAll('th').length).toBe(2);
    expect(last()).toBe('| a | b |\n| --- | --- |\n|  |  |');
  });

  for (const [typed, tag, written] of [
    ['x **b**', 'b, strong', 'x **b**'],
    ['x *i*', 'i, em', 'x *i*'],
    ['x _i_', 'i, em', 'x *i*'],
    ['x __u__', 'u', 'x __u__'],
    ['x ~~s~~', 's, strike, del', 'x ~~s~~'],
  ] as const) {
    it(`inline rule: ${typed}`, () => {
      const { content } = make();
      typeInto(content, typed);
      expect(content.querySelector(tag)?.textContent).toMatch(/^[bius]$/);
      expect(last()).toBe(written);
    });
  }

  it('inline rule: [[id]] and [[id|label]] make links', () => {
    const { content } = make();
    typeInto(
      content,
      'see [[med/cond/burns]] and [[dept/security|the office]]',
    );
    const links = content.querySelectorAll('a[data-id]');
    expect(links.length).toBe(2);
    expect(links[0].textContent).toBe('Burns');
    expect(links[1].textContent).toBe('the office');
    expect(last()).toBe(
      'see [[med/cond/burns]] and [[dept/security|the office]]',
    );
  });

  it('inline rule: [label](id), [label](Title) and an unknown target', () => {
    const { content } = make();
    typeInto(content, 'a [x](med/cond/burns)');
    expect(
      content.querySelector('a[data-id="med/cond/burns"]')?.textContent,
    ).toBe('x');
    expect(last()).toBe('a [[med/cond/burns|x]]');
    const b = make();
    typeInto(b.content, 'a [x](security department)');
    expect(
      b.content.querySelector('a[data-id="dept/security"]'),
    ).not.toBeNull();
    const c = make();
    typeInto(c.content, 'a [x](ghost)');
    const dead = c.content.querySelector('a[data-id="ghost"]');
    expect(dead?.classList.contains('RichEditor__link--dead')).toBe(true);
    expect(last()).toBe('a [[ghost|x]]');
  });

  it('typing [[ opens the page search', () => {
    const { content, container } = make();
    typeInto(content, 'go [[');
    expect(container.querySelector('.RichEditor__picker')).not.toBeNull();
    expect(content.textContent).toBe('go ');
  });

  const key = (content: HTMLElement, init: KeyboardEventInit) => {
    const e = new KeyboardEvent('keydown', {
      bubbles: true,
      cancelable: true,
      ...init,
    });
    act(() => {
      content.dispatchEvent(e);
    });
    return e;
  };

  it('Backspace right after a conversion puts the typed text back, and it stays text', () => {
    const { content } = make();
    typeInto(content, 'x **b**');
    expect(content.querySelector('b, strong')).not.toBeNull();
    const e = key(content, { key: 'Backspace' });
    expect(e.defaultPrevented).toBe(true);
    expect(content.querySelector('b, strong')).toBeNull();
    expect(content.textContent).toBe('x **b**');
    // Typing on does not convert it again.
    typeInto(content, 'x **b** more');
    expect(content.querySelector('b, strong')).toBeNull();
  });

  it('Ctrl+Z right after a conversion undoes it; a later key ends the chance', () => {
    const { content } = make();
    typeInto(content, '# Hi');
    expect(content.querySelector('h3')).not.toBeNull();
    key(content, { key: 'z', ctrlKey: true });
    expect(content.querySelector('h3')).toBeNull();
    expect(content.textContent).toBe('# Hi');
    const b = make();
    typeInto(b.content, '- Hi');
    key(b.content, { key: 'ArrowLeft' });
    const e = key(b.content, { key: 'Backspace' });
    expect(e.defaultPrevented).toBe(false);
  });

  it('comes back from the source view with its content', () => {
    const { container } = make('## T\n\ntext');
    const buttons = () => [
      ...container.querySelectorAll('.RichEditor__toolbar .Button'),
    ];
    act(() => {
      fireEvent.click(buttons()[buttons().length - 1]);
    });
    expect(container.querySelector('textarea')).not.toBeNull();
    act(() => {
      fireEvent.click(buttons()[buttons().length - 1]);
    });
    expect(
      container.querySelector('.RichEditor__content h3')?.textContent,
    ).toBe('T');
  });

  it('shows the Markdown shortcuts help', () => {
    const { container, getByText } = make();
    expect(container.querySelector('.RichEditor__help')).toBeNull();
    act(() => {
      fireEvent.click(getByText('?'));
    });
    expect(container.querySelector('.RichEditor__help')?.textContent).toContain(
      'Heading',
    );
  });
});
