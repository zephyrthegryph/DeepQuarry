// "+ New file" and "+ New folder": an inline form, a review of the exact code to be added, then the write (/api/create). A file asks for a
// title (the id is suggested from the folder and the title and may be edited); a folder asks for a name. The result goes back to the page.
import { useState } from 'react';
import { idProblem, suggestId, textProblem } from './names';

export type Made =
  | { kind: 'file'; id: string; title: string; path: string; summary: string }
  | { kind: 'folder'; path: string };

type Review = { file: string; code: string; newFile: boolean };

async function post(body: Record<string, unknown>) {
  const r = await fetch('/api/create', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body),
  });
  const out = await r.json();
  if (!r.ok || !out.ok) throw new Error(out.error ?? `HTTP ${r.status}`);
  return out as Review & { manifest?: string };
}

export function NewItem(props: {
  kind: 'file' | 'folder';
  /** The folder the item goes in. */
  folder: string;
  idTaken: (id: string) => boolean;
  folderTaken: (path: string) => boolean;
  onDone: (made: Made, note: string) => void;
  onCancel: () => void;
}) {
  const { kind, folder } = props;
  const [title, setTitle] = useState('');
  const [id, setId] = useState('');
  const [idEdited, setIdEdited] = useState(false);
  const [summary, setSummary] = useState('');
  const [name, setName] = useState('');
  const [review, setReview] = useState<Review | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const shownId = idEdited ? id : suggestId(folder, title);
  const path = folder ? `${folder}/${name.trim()}` : name.trim();
  const problem =
    kind === 'file'
      ? (textProblem('The title', title) ??
        idProblem(shownId) ??
        (props.idTaken(shownId) ? `The id ${shownId} is already used.` : null))
      : (textProblem('The name', name, 80) ??
        (name.includes('/') ? 'A name has no slash.' : null) ??
        (props.folderTaken(path) ? `${path} already exists.` : null));

  const body = (dry: boolean) =>
    kind === 'file'
      ? {
          kind: 'page',
          dry,
          id: shownId,
          title: title.trim(),
          path: folder,
          summary,
        }
      : { kind: 'folder', dry, path };

  const go = async (dry: boolean) => {
    setBusy(true);
    setError(null);
    try {
      const out = await post(body(dry));
      if (dry) setReview(out);
      else
        props.onDone(
          kind === 'file'
            ? {
                kind: 'file',
                id: shownId,
                title: title.trim(),
                path: folder,
                summary: summary.trim(),
              }
            : { kind: 'folder', path },
          `Added to ${out.file}${out.manifest ? `; ${out.manifest}` : ''}.`,
        );
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
    setBusy(false);
  };

  return (
    <div className="wikiNew">
      <b>{kind === 'file' ? 'New file' : 'New folder'}</b> in{' '}
      <code>{folder || 'the wiki root'}/</code>
      {!review ? (
        <div className="wikiNew__form">
          {kind === 'file' ? (
            <>
              <label>
                Title
                <input
                  autoFocus
                  value={title}
                  onChange={(e) => setTitle(e.target.value)}
                />
              </label>
              <label>
                Id
                <input
                  value={shownId}
                  onChange={(e) => {
                    setId(e.target.value);
                    setIdEdited(true);
                  }}
                />
              </label>
              <label>
                Summary (optional)
                <input
                  value={summary}
                  onChange={(e) => setSummary(e.target.value)}
                />
              </label>
            </>
          ) : (
            <label>
              Folder name
              <input
                autoFocus
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
            </label>
          )}
          {(title || name) && problem && (
            <div className="wikiEdit__notice wikiEdit__notice--bad">
              {problem}
            </div>
          )}
          <button
            type="button"
            disabled={!!problem || busy}
            onClick={() => go(true)}
          >
            Review the code
          </button>
          <button type="button" onClick={props.onCancel}>
            Cancel
          </button>
        </div>
      ) : (
        <div className="wikiNew__form">
          <div>
            This adds to <code>{review.file}</code>
            {review.newFile
              ? ' (a new file; fluffstation.dme is regenerated)'
              : ''}
            :
          </div>
          <pre className="wikiEdit__diff">{review.code}</pre>
          <button type="button" disabled={busy} onClick={() => go(false)}>
            Add to source
          </button>
          <button type="button" onClick={() => setReview(null)}>
            Back
          </button>
          <button type="button" onClick={props.onCancel}>
            Cancel
          </button>
        </div>
      )}
      {error && (
        <div className="wikiEdit__notice wikiEdit__notice--bad">{error}</div>
      )}
    </div>
  );
}
