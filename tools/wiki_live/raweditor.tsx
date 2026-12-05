// The wiki's raw markup editor: a plain text area with a toolbar that writes markup into the text (rawops.ts), the `[[` page picker and a
// syntax help. What is in the box is the page's source; nothing is drawn as formatted here (the Rendered and Split views show that).
import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { searchLinks } from '../../tgui/packages/tgui/components/RichEditor/links';
import * as ops from './rawops';

type Row = readonly [string, string, string, string];

const SYNTAX: readonly [string, string][] = [
  ['## Title', 'Heading'],
  ['- item  or  * item', 'Bullet list (Enter continues it)'],
  ['1. item', 'Numbered list'],
  ['> text', 'Note'],
  ['> [!tip] text', 'Callout: [!tip], [!warning], [!danger], [!info]'],
  ['---', 'Horizontal rule'],
  [': Label | text', 'Fact row'],
  ['| a | b |  then  | --- | --- |', 'Table'],
  ['**bold**  *italic*  __underline__  ~~strike~~', 'Inline formats'],
  [
    '[[page-id]]  [[page-id|label]]',
    'Link to a page (typing [[ opens the search)',
  ],
  ['Ctrl+B / I / U / Shift+X / K', 'Bold, italic, underline, strike, link'],
  ['Tab', 'Two spaces'],
];

const TONES = ['tip', 'warning', 'danger', 'info'] as const;

export function RawEditor(props: {
  value: string;
  onChange: (text: string) => void;
  links: readonly Row[];
  disabled?: boolean;
  placeholder?: string;
}) {
  const { value, links } = props;
  const area = useRef<HTMLTextAreaElement>(null);
  /** The selection to put back after the next render (the text is controlled, so the browser loses it). */
  const pending = useRef<{ start: number; end: number } | null>(null);
  const [help, setHelp] = useState(false);
  const [picker, setPicker] = useState<{
    at: number;
    typed: boolean;
    start: number;
    end: number;
  } | null>(null);
  const [query, setQuery] = useState('');
  const results = useMemo(
    () => searchLinks(links as never, query, 8),
    [links, query],
  );

  useLayoutEffect(() => {
    const a = area.current;
    const p = pending.current;
    if (a && p) {
      a.setSelectionRange(p.start, p.end);
      pending.current = null;
    }
  });

  const sel = (): ops.Sel => {
    const a = area.current as HTMLTextAreaElement;
    return { text: a.value, start: a.selectionStart, end: a.selectionEnd };
  };
  const apply = (r: ops.Sel) => {
    pending.current = { start: r.start, end: r.end };
    props.onChange(r.text);
    area.current?.focus();
  };
  const run = (f: (s: ops.Sel) => ops.Sel) => () => apply(f(sel()));
  const openPicker = (typed: boolean) => {
    const s = sel();
    setQuery(typed ? '' : s.text.slice(s.start, s.end));
    setPicker({ at: s.start, typed, start: s.start, end: s.end });
  };
  const pick = (id: string, title: string) => {
    const p = picker;
    setPicker(null);
    if (!p) return;
    apply(
      ops.link(
        { text: area.current?.value ?? value, start: p.start, end: p.end },
        id,
        title,
        p.typed,
      ),
    );
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (mod && !e.altKey) {
      const wrap = (m: string) => {
        e.preventDefault();
        apply(ops.wrap(sel(), m));
      };
      if (!e.shiftKey && key === 'b') return wrap('**');
      if (!e.shiftKey && key === 'i') return wrap('*');
      if (!e.shiftKey && key === 'u') return wrap('__');
      if (e.shiftKey && key === 'x') return wrap('~~');
      if (!e.shiftKey && key === 'k') {
        e.preventDefault();
        openPicker(false);
      }
      return;
    }
    if (e.key === 'Tab' && !e.shiftKey) {
      e.preventDefault();
      apply(ops.tab(sel()));
    } else if (e.key === 'Enter' && !e.shiftKey) {
      const r = ops.enter(sel());
      if (r) {
        e.preventDefault();
        apply(r);
      }
    }
  };

  const onChange = (e: React.ChangeEvent<HTMLTextAreaElement>) => {
    const a = e.target;
    props.onChange(a.value);
    // Typing `[[` opens the page search at the caret.
    const deleting = String(
      (e.nativeEvent as InputEvent).inputType ?? '',
    ).startsWith('delete');
    if (!deleting && ops.openerAt(a.value, a.selectionStart) >= 0) {
      setQuery('');
      setPicker({
        at: a.selectionStart,
        typed: true,
        start: a.selectionStart,
        end: a.selectionStart,
      });
    }
  };

  const B = (p: { tip: string; on: () => void; children: React.ReactNode }) => (
    <button
      type="button"
      className="wikiRaw__btn"
      title={p.tip}
      disabled={props.disabled}
      onMouseDown={(e) => e.preventDefault()}
      onClick={p.on}
    >
      {p.children}
    </button>
  );

  return (
    <div className="wikiRaw">
      <div className="wikiRaw__bar">
        <B tip="Bold (Ctrl+B)" on={run((s) => ops.wrap(s, '**'))}>
          <b>B</b>
        </B>
        <B tip="Italic (Ctrl+I)" on={run((s) => ops.wrap(s, '*'))}>
          <i>I</i>
        </B>
        <B tip="Underline (Ctrl+U)" on={run((s) => ops.wrap(s, '__'))}>
          <u>U</u>
        </B>
        <B
          tip="Strikethrough (Ctrl+Shift+X)"
          on={run((s) => ops.wrap(s, '~~'))}
        >
          <s>S</s>
        </B>
        <span className="wikiRaw__sep" />
        <B tip="Heading (## )" on={run(ops.heading)}>
          H
        </B>
        <B tip="Bullet list (- )" on={run(ops.bullet)}>
          - list
        </B>
        <B tip="Numbered list (1. )" on={run(ops.numbered)}>
          1. list
        </B>
        <span className="wikiRaw__sep" />
        {TONES.map((t) => (
          <B
            key={t}
            tip={t === 'info' ? 'Note (> )' : `Callout (> [!${t}] )`}
            on={run((s) => ops.note(s, t))}
          >
            {t}
          </B>
        ))}
        <span className="wikiRaw__sep" />
        <B tip="Table" on={run(ops.table)}>
          table
        </B>
        <B tip="Fact row (: Label | text)" on={run(ops.facts)}>
          facts
        </B>
        <B tip="Horizontal rule (---)" on={run(ops.rule)}>
          rule
        </B>
        <B
          tip="Link to a page (Ctrl+K, or type [[)"
          on={() => openPicker(false)}
        >
          [[link]]
        </B>
        <span className="wikiRaw__spacer" />
        <B tip="Syntax help" on={() => setHelp(!help)}>
          ?
        </B>
      </div>
      {help && (
        <div className="wikiRaw__help">
          {SYNTAX.map(([typed, makes]) => (
            <div key={typed}>
              <code>{typed}</code> {makes}
            </div>
          ))}
        </div>
      )}
      {picker && (
        <div className="wikiRaw__picker">
          <input
            autoFocus
            value={query}
            placeholder="Search the wiki, or type an article id"
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                setPicker(null);
                area.current?.focus();
              } else if (e.key === 'Enter') {
                e.preventDefault();
                const top = results[0];
                if (top) pick(top[0], top[1]);
                else if (query.trim()) pick(query.trim(), query.trim());
              }
            }}
          />
          <div className="wikiRaw__list">
            {results.map((r) => (
              <button type="button" key={r[0]} onClick={() => pick(r[0], r[1])}>
                {r[1]} <small>{r[2]}</small>
              </button>
            ))}
            {query.trim() && !results.some((r) => r[0] === query.trim()) && (
              <button
                type="button"
                onClick={() => pick(query.trim(), query.trim())}
              >
                link to id <code>{query.trim()}</code>
              </button>
            )}
          </div>
        </div>
      )}
      <textarea
        ref={area}
        className="wikiRaw__text"
        spellCheck={false}
        wrap="soft"
        value={value}
        disabled={props.disabled}
        placeholder={props.placeholder}
        onChange={onChange}
        onKeyDown={onKeyDown}
      />
    </div>
  );
}
