// Bold / italic / underline buttons for a plain text box: each wraps the selection in the chat's own marker (toggleMarker,
// the same edit Ctrl+B/I/U make) so a text box shows what the say box writes. No preview: the markers stay in the text.
import { type RefObject, useRef } from 'react';
import { SHORTCUT_MARKERS, type TextEdit, toggleMarker } from './shortcuts';

type Field = HTMLInputElement | HTMLTextAreaElement;

const BUTTONS: readonly [string, string, string][] = [
  ['b', 'Bold (Ctrl+B)', 'B'],
  ['i', 'Italic (Ctrl+I)', 'I'],
  ['u', 'Underline (Ctrl+U)', 'U'],
];

export function FormatButtons(props: {
  value: string;
  /** The text box the buttons edit (its selection is read and put back). */
  field: RefObject<Field | null> | (() => Field | null);
  onEdit: (edit: TextEdit) => void;
  disabled?: boolean;
}) {
  const last = useRef(0);
  const fieldOf = () =>
    typeof props.field === 'function' ? props.field() : props.field.current;
  const run = (key: string) => {
    const f = fieldOf();
    if (!f) return;
    const start = f.selectionStart ?? props.value.length;
    const end = f.selectionEnd ?? start;
    const edit = toggleMarker(props.value, start, end, SHORTCUT_MARKERS[key]);
    props.onEdit(edit);
    const token = ++last.current;
    requestAnimationFrame(() => {
      if (token !== last.current) return;
      f.focus();
      f.setSelectionRange(edit.start, edit.end);
    });
  };
  return (
    <span className="FormatButtons">
      {BUTTONS.map(([key, title, label]) => (
        <button
          type="button"
          key={key}
          className="FormatButtons__btn"
          title={title}
          disabled={props.disabled}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => run(key)}
        >
          {key === 'b' ? <b>{label}</b> : key === 'i' ? <i>{label}</i> : <u>{label}</u>}
        </button>
      ))}
    </span>
  );
}
