// The wiki text editor of the live viewer: the page's markup in the game's rich editor (advanced tier), with the save flow
// (a diff to confirm, then a write into the game source through /api/save).
import { useState } from 'react';
import { WikiEditor } from '../../tgui/packages/tgui/components/WikiMarkup';
import {
  Button,
  Section,
  Stack,
} from '../../tgui/packages/tgui/components/WikiMarkup/ui';
import { changed, diffLines, trimContext } from './diff';

export type Source = {
  kind: 'page' | 'readme' | 'generated';
  file: string;
  key: string;
  /** null: the string holds something that cannot be edited as text (see `reason`). */
  text: string | null;
  reason?: string;
};

export type Entry = {
  source: Source;
  /** The text as the source holds it (what a save must still find there). */
  base: string;
  /** The text in the editor. */
  draft: string;
  /** The text the page held when it was first opened: the preview's tail is cut from the dump by it. */
  opened: string;
  state: 'idle' | 'saving';
  /** The last save's result. */
  message?: { tone: 'good' | 'bad' | 'average'; text: string };
  /** The diff waiting for confirmation. */
  confirming?: boolean;
};

const KIND_LABEL: Record<Source['kind'], string> = {
  page: 'Page body',
  readme: 'Folder README',
  generated: 'Extra notes (the page itself is generated)',
};

export const isDirty = (e: Entry) => e.draft !== e.base;

export function DiffView(props: { from: string; to: string }) {
  const lines = trimContext(diffLines(props.from, props.to), 2);
  return (
    <pre className="wikiEdit__diff">
      {lines.map((l, i) =>
        l === null ? (
          <div key={i} className="wikiEdit__diffGap">
            ...
          </div>
        ) : (
          <div
            key={i}
            className={`wikiEdit__diffLine wikiEdit__diffLine--${l.op === '+' ? 'add' : l.op === '-' ? 'del' : 'same'}`}
          >
            {l.op} {l.text}
          </div>
        ),
      )}
    </pre>
  );
}

export function EditPane(props: {
  title: string;
  /** The section's heading (default "Edit"): a part of a folder README names its own source. */
  heading?: string;
  /** One of several stacked sections: it takes the height of its editor rather than the pane's. */
  compact?: boolean;
  /** A read-only note under the editor (what the game adds after this text). */
  note?: string;
  entry: Entry | null;
  error: string | null;
  links: readonly [string, string, string, string][];
  onDraft: (text: string) => void;
  onRevert: () => void;
  onAskSave: () => void;
  onCancelSave: () => void;
  onSave: () => void;
  onReload: () => void;
}) {
  const { entry, error } = props;
  const [showDiff, setShowDiff] = useState(false);
  if (error) {
    return (
      <Section fill={!props.compact} title={props.heading ?? 'Edit'}>
        <div className="wikiEdit__notice">
          <b>{props.title}</b>: {error}
        </div>
      </Section>
    );
  }
  if (!entry) {
    return (
      <Section fill={!props.compact} title={props.heading ?? 'Edit'}>
        Loading the source...
      </Section>
    );
  }
  const { source } = entry;
  const dirty = isDirty(entry);
  const editable = source.text !== null;
  const stat =
    entry.state === 'saving'
      ? 'Saving...'
      : dirty
        ? 'Unsaved changes'
        : 'Saved';
  const tone =
    entry.state === 'saving' ? 'average' : dirty ? 'average' : 'good';
  return (
    <Section
      fill={!props.compact}
      title={props.heading ?? 'Edit'}
      buttons={
        <>
          <Button
            icon="rotate-left"
            disabled={!dirty || entry.state === 'saving'}
            tooltip="Throw away the changes"
            onClick={props.onRevert}
          >
            Revert
          </Button>
          <Button
            icon="eye"
            selected={showDiff}
            disabled={!dirty}
            tooltip="Show what changed"
            onClick={() => setShowDiff(!showDiff)}
          >
            Diff
          </Button>
          <Button
            icon="floppy-disk"
            color="good"
            disabled={!dirty || !editable || entry.state === 'saving'}
            onClick={props.onAskSave}
          >
            Save
          </Button>
        </>
      }
    >
      <Stack vertical fill={!props.compact}>
        <Stack.Item>
          <div className="wikiEdit__meta">
            <span className={`wikiEdit__state wikiEdit__state--${tone}`}>
              {stat}
            </span>
            <b>{props.title}</b>: {KIND_LABEL[source.kind]} in{' '}
            <code>{source.file}</code>
          </div>
          {source.kind === 'generated' && (
            <div className="wikiEdit__hint">
              This page is built from the game's data and has no text of its
              own. What you write here is kept as a note and shown after the
              generated text.
            </div>
          )}
          {entry.message && (
            <div
              className={`wikiEdit__notice wikiEdit__notice--${entry.message.tone}`}
            >
              {entry.message.text}
            </div>
          )}
          {!editable && (
            <div className="wikiEdit__notice wikiEdit__notice--bad">
              This text cannot be edited here: it holds {source.reason}. Edit it
              in <code>{source.file}</code>.
            </div>
          )}
          {entry.confirming && (
            <div className="wikiEdit__confirm">
              <div>
                Write this into <code>{source.file}</code>?{' '}
                {changed(diffLines(entry.base, entry.draft))} changed line(s):
              </div>
              <DiffView from={entry.base} to={entry.draft} />
              <Button icon="floppy-disk" color="good" onClick={props.onSave}>
                Write to source
              </Button>
              <Button icon="xmark" onClick={props.onCancelSave}>
                Cancel
              </Button>
              <Button
                icon="arrows-rotate"
                tooltip="Read the source again and drop these changes"
                onClick={props.onReload}
              >
                Reload from source
              </Button>
            </div>
          )}
          {showDiff && !entry.confirming && dirty && (
            <DiffView from={entry.base} to={entry.draft} />
          )}
        </Stack.Item>
        <Stack.Item
          grow={!props.compact}
          basis={props.compact ? undefined : 0}
          className={`wikiEdit__editor${props.compact ? ' wikiEdit__editor--compact' : ''}`}
        >
          <WikiEditor
            value={entry.draft}
            links={props.links}
            preview={null}
            view="edit"
            tabs={false}
            disabled={!editable}
            onChange={props.onDraft}
            placeholder="Write the page here"
          />
        </Stack.Item>
        {props.note && (
          <Stack.Item>
            <div className="wikiEdit__hint">{props.note}</div>
          </Stack.Item>
        )}
      </Stack>
    </Section>
  );
}
