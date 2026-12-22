// RawEditor: every in-game text editor edits the raw markup. A textarea holds the source, a toolbar inserts markup into it, and the
// Edit / Rendered / Split tabs show the source, what it draws as, or both side by side. What is in the box is never drawn as formatted
// there; the caller passes `preview` (its own renderer) and `tools` (its own dialect's buttons).
import type React from 'react';
import { type ReactNode, useLayoutEffect, useRef, useState } from 'react';
import type { Sel } from './rawops';

export type RawView = 'edit' | 'rendered' | 'split';

export type RawTool =
  | 'sep'
  | {
      key: string;
      label: ReactNode;
      title: string;
      /** Ctrl+<key> runs this tool (one letter, lower case). */
      shortcut?: string;
      run: (s: Sel) => Sel;
    };

const VIEWS: readonly [RawView, string][] = [
  ['edit', 'Edit'],
  ['rendered', 'Rendered'],
  ['split', 'Split'],
];

export function RawEditor(props: {
  value: string;
  onChange: (text: string) => void;
  tools: readonly RawTool[];
  /** The rendered view: the caller's renderer on `value`. */
  preview: ReactNode;
  view?: RawView;
  onViewChange?: (view: RawView) => void;
  disabled?: boolean;
  placeholder?: string;
  maxLength?: number;
  /** Draw the Edit / Rendered / Split tabs (default true); a caller that has its own view switch turns them off. */
  tabs?: boolean;
  /** Enter with no selection: the new text (a list continued), or null to leave the key to the browser. */
  onEnter?: (s: Sel) => Sel | null;
}) {
  const { value, tools, disabled } = props;
  const area = useRef<HTMLTextAreaElement>(null);
  /** The selection to put back after the next render (the text is controlled, so the browser loses it). */
  const pending = useRef<{ start: number; end: number } | null>(null);
  const [own, setOwn] = useState<RawView>('split');
  const view = props.view ?? own;
  const setView = (v: RawView) => {
    setOwn(v);
    props.onViewChange?.(v);
  };

  useLayoutEffect(() => {
    const a = area.current;
    const p = pending.current;
    if (a && p) {
      a.setSelectionRange(p.start, p.end);
      pending.current = null;
    }
  });

  const sel = (): Sel => {
    const a = area.current as HTMLTextAreaElement;
    return { text: a.value, start: a.selectionStart, end: a.selectionEnd };
  };
  const apply = (r: Sel) => {
    if (props.maxLength && r.text.length > props.maxLength) return;
    pending.current = { start: r.start, end: r.end };
    props.onChange(r.text);
    area.current?.focus();
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
      const r = props.onEnter?.(sel());
      if (r) {
        e.preventDefault();
        apply(r);
      }
      return;
    }
    if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey) return;
    const key = e.key.toLowerCase();
    for (const t of tools) {
      if (t !== 'sep' && t.shortcut === key) {
        e.preventDefault();
        apply(t.run(sel()));
        return;
      }
    }
  };

  return (
    <div className="RawEditor">
      {props.tabs !== false && (
        <div className="RawEditor__tabs">
          {VIEWS.map(([id, name]) => (
            <button
              type="button"
              key={id}
              className={
                view === id
                  ? 'RawEditor__tab RawEditor__tab--selected'
                  : 'RawEditor__tab'
              }
              onClick={() => setView(id)}
            >
              {name}
            </button>
          ))}
        </div>
      )}
      {view !== 'rendered' && (
        <div className="RawEditor__bar">
          {tools.map((t, i) =>
            t === 'sep' ? (
              <span key={`sep${i}`} className="RawEditor__sep" />
            ) : (
              <button
                type="button"
                key={t.key}
                className="RawEditor__btn"
                title={t.title}
                disabled={disabled}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => apply(t.run(sel()))}
              >
                {t.label}
              </button>
            ),
          )}
        </div>
      )}
      <div className={`RawEditor__body RawEditor__body--${view}`}>
        {view !== 'rendered' && (
          <textarea
            ref={area}
            className="RawEditor__text"
            spellCheck={false}
            wrap="soft"
            value={value}
            disabled={disabled}
            placeholder={props.placeholder}
            maxLength={props.maxLength}
            onChange={(e) => props.onChange(e.target.value)}
            onKeyDown={onKeyDown}
          />
        )}
        {view !== 'edit' && (
          <div className="RawEditor__preview">{props.preview}</div>
        )}
      </div>
    </div>
  );
}
