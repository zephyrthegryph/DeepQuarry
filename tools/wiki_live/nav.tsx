// The wiki's navigation bar for the Edit tab (back, forward, home, breadcrumb, search), so a page can be left for another without
// going through the Rendered tab. The pages you leave keep their drafts (the editor holds one per page); the ones with unsaved
// changes are listed here.
import { useState } from 'react';
import { searchIndex } from '../../tgui/packages/tgui/interfaces/StationWiki';
import type { Route } from './route';

type Row = [string, string, string, string];

export function NavBar(props: {
  route: Route;
  index: readonly Row[];
  go: (to: Route) => void;
  unsaved: { label: string; to: Route }[];
}) {
  const { route, index } = props;
  const [query, setQuery] = useState('');
  const results = searchIndex(index as Row[], query).slice(0, 12);
  const row =
    route.kind === 'article' ? index.find((r) => r[0] === route.id) : null;
  const path =
    route.kind === 'folder'
      ? route.path
      : route.kind === 'article'
        ? (row?.[2] ?? '')
        : '';
  const folders = path ? path.split('/') : [];
  return (
    <div className="wikiEdit__nav">
      <button type="button" onClick={() => history.back()} title="Back">
        {'\u2190'}
      </button>
      <button type="button" onClick={() => history.forward()} title="Forward">
        {'\u2192'}
      </button>
      <button type="button" onClick={() => props.go({ kind: 'home' })}>
        Home
      </button>
      <span className="wikiEdit__crumbs">
        {folders.map((name, i) => (
          <span key={folders.slice(0, i + 1).join('/')}>
            {' / '}
            <a
              href={`#/folder/${folders.slice(0, i + 1).join('/')}`}
              onClick={(e) => {
                e.preventDefault();
                props.go({
                  kind: 'folder',
                  path: folders.slice(0, i + 1).join('/'),
                });
              }}
            >
              {name}
            </a>
          </span>
        ))}
        {route.kind === 'article' && ` / ${row?.[1] ?? route.id}`}
      </span>
      <span className="wikiEdit__search">
        <input
          value={query}
          placeholder="Search every file..."
          onChange={(e) => setQuery(e.target.value)}
        />
        {results.length > 0 && (
          <div className="wikiEdit__results">
            {results.map((r) => (
              <button
                type="button"
                key={r[0]}
                onClick={() => {
                  setQuery('');
                  props.go({ kind: 'article', id: r[0] });
                }}
              >
                {r[1]} <small>{r[2]}</small>
              </button>
            ))}
          </div>
        )}
      </span>
      {props.unsaved.length > 0 && (
        <div className="wikiEdit__unsaved">
          Unsaved:{' '}
          {props.unsaved.map((u) => (
            <button type="button" key={u.label} onClick={() => props.go(u.to)}>
              {u.label} *
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
