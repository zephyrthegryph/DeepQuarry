// The wiki's source editor: the game's RawEditor with the wiki dialect's toolbar, the page picker for [[links]] and a syntax help.
// What is in the box is the page's markup; `preview` is the wiki's own renderer on it.
import { type ReactNode, useMemo, useState } from 'react';
import { RawEditor, type RawView } from '../RawEditor';
import type { Sel } from '../RawEditor/rawops';
import { type LinkRow, searchLinks } from './links';
import { enter, link, SYNTAX, wikiTools } from './wikiops';

export function WikiEditor(props: {
  value: string;
  onChange: (text: string) => void;
  /** Every page a link can name: [id, title, path, summary]. */
  links: readonly LinkRow[];
  preview: ReactNode;
  view?: RawView;
  onViewChange?: (view: RawView) => void;
  /** Draw RawEditor's own Edit / Rendered / Split tabs (default true). */
  tabs?: boolean;
  disabled?: boolean;
  placeholder?: string;
}) {
  const { value, links } = props;
  const [help, setHelp] = useState(false);
  const [picker, setPicker] = useState<Sel | null>(null);
  const [query, setQuery] = useState('');
  const results = useMemo(() => searchLinks(links, query, 8), [links, query]);
  const tools = useMemo(
    () =>
      wikiTools((s) => {
        setQuery(s.text.slice(s.start, s.end));
        setPicker(s);
      }),
    [],
  );

  const pick = (id: string, title: string) => {
    const at = picker;
    setPicker(null);
    if (at) props.onChange(link({ ...at, text: value }, id, title).text);
  };

  return (
    <div className="WikiEditor">
      <RawEditor
        value={value}
        onChange={props.onChange}
        tools={[
          ...tools,
          'sep',
          {
            key: 'help',
            label: '?',
            title: 'Syntax help',
            run: (s) => {
              setHelp((h) => !h);
              return s;
            },
          },
        ]}
        preview={props.preview}
        view={props.view}
        onViewChange={props.onViewChange}
        tabs={props.tabs}
        disabled={props.disabled}
        placeholder={props.placeholder}
        onEnter={enter}
      />
      {help && (
        <div className="WikiEditor__help">
          {SYNTAX.map(([typed, makes]) => (
            <div key={typed}>
              <code>{typed}</code> {makes}
            </div>
          ))}
        </div>
      )}
      {picker && (
        <div className="WikiEditor__picker">
          <input
            autoFocus
            value={query}
            placeholder="Search the wiki, or type an article id"
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                setPicker(null);
              } else if (e.key === 'Enter') {
                e.preventDefault();
                const top = results[0];
                if (top) pick(top[0], top[1]);
                else if (query.trim()) pick(query.trim(), query.trim());
              }
            }}
          />
          <div className="WikiEditor__list">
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
    </div>
  );
}
