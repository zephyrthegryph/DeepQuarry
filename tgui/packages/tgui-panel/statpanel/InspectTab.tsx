// The Inspect tab of the stat panel: examining anything fills it and switches to it
// (code/content/examine/inspect_panel.dm). Buttons go back as "Inspect-Act" messages.

import { memo, useState } from 'react';
import { HtmlRenderer } from 'tgui/interfaces/common/HtmlRenderer';
import { previewImage } from 'tgui/interfaces/common/previewImage';
import { TitleBar } from 'tgui/kit';
import {
  type Chip,
  chipText,
  chipTone,
  type HiddenRow,
  type InspectData,
  inspectSubtitle,
  type OpRow,
  opHint,
  opKeysText,
  orderedOps,
  portraitScale,
  type Worn,
} from './inspect';
import { useStatAct } from './useStatAct';

/**
 * The portrait, drawn at a whole-number multiple of its own size so pixels stay square. The box is always the full
 * budget size, empty while the picture renders, so the picture arriving does not move the text.
 */
const Portrait = ({ src }: { src: string | null | undefined }) => {
  const [size, setSize] = useState<[number, number] | null>(null);
  const scale = size ? portraitScale(size[0], size[1]) : 1;
  return (
    <div className="inspect__portrait">
      {!!src && (
        <img
          key={src}
          alt=""
          src={previewImage(src)}
          onLoad={(event) => {
            const img = event.currentTarget;
            setSize([img.naturalWidth, img.naturalHeight]);
          }}
          style={
            size
              ? { width: size[0] * scale, height: size[1] * scale }
              : { visibility: 'hidden' }
          }
        />
      )}
    </div>
  );
};

const WornRow = ({ row }: { row: Worn }) => {
  const act = useStatAct('Inspect-Act');
  return (
    <>
      <span className="inspect__slot">{row.slot}</span>
      <button
        type="button"
        className="inspect__item"
        onClick={() => act('inspect', { ref: row.ref })}
      >
        {row.name}
      </button>
    </>
  );
};

/** One action: a button when it can be picked, greyed with the reason when not, its shortcuts beside the name. */
const OpButton = ({ row }: { row: OpRow }) => {
  const act = useStatAct('Inspect-Act');
  const keys = opKeysText(row.keys);
  return (
    <button
      type="button"
      className={`inspect__op${row.enabled ? '' : ' inspect__op--refused'}`}
      title={opHint(row)}
      disabled={!row.enabled}
      onClick={() => act('run', { id: row.id })}
    >
      <span className="inspect__opName">{row.name}</span>
      {!!keys && <span className="inspect__opKeys">{keys}</span>}
      {!row.enabled && !!row.reason && (
        <span className="inspect__opReason">{row.reason}</span>
      )}
    </button>
  );
};

/** A body chip; one that a body op treats (a dislocated joint) is a button for that op. */
const BodyChip = ({ chip }: { chip: Chip }) => {
  const act = useStatAct('Inspect-Act');
  const className = `inspect__chip inspect__chip--${chipTone(chip.tone)}`;
  const op = chip.op;
  if (!op) return <span className={className}>{chipText(chip)}</span>;
  return (
    <button
      type="button"
      className={`${className} inspect__chip--action`}
      onClick={() => act('run', { id: op })}
    >
      {chipText(chip)}
    </button>
  );
};

const HiddenList = ({ rows }: { rows: HiddenRow[] }) => (
  <>
    <div className="inspect__heading">&gt; HIDDEN (STAFF)</div>
    {rows.map((row) => (
      <div key={row.id} className="inspect__hidden">
        <span>{row.name}</span>
        <span className="inspect__opReason">{row.hidden_by}</span>
      </div>
    ))}
  </>
);

/** Memoized: a status or misc message does not re-render it. */
export const InspectTab = memo(({ data }: { data: InspectData | null }) => {
  const act = useStatAct('Inspect-Act');
  if (!data) {
    return <div className="stat-empty">Examine something to inspect it.</div>;
  }
  const {
    target,
    kind,
    role,
    distance,
    description = [],
    notes = [],
    worn = [],
    body = [],
    portrait,
    flavor,
    show_flavor,
    has_ooc,
    primary,
    ops = [],
    body_ops = [],
    hidden,
  } = data;
  const actions = orderedOps(ops);
  const bodyActions = orderedOps(body_ops);
  return (
    <div className="inspect">
      <TitleBar
        className="inspect__header"
        title={target}
        subtitle={inspectSubtitle(kind, role, distance)}
      />
      <div className="inspect__body">
        <div className="inspect__main">
          {description.map((line, index) => (
            <div key={index} className="inspect__text">
              <HtmlRenderer html={line} />
            </div>
          ))}
          {notes.map(([title, text]) => (
            <div key={title} className="inspect__note">
              <span className="inspect__noteTitle">{`${title}: `}</span>
              <HtmlRenderer html={text} />
            </div>
          ))}
          {worn.length > 0 && (
            <>
              <div className="inspect__heading">&gt; WORN</div>
              <div className="inspect__worn">
                {worn.map((row) => (
                  <WornRow key={`${row.slot}:${row.ref}`} row={row} />
                ))}
              </div>
            </>
          )}
          {(body.length > 0 || bodyActions.length > 0) && (
            <>
              <div className="inspect__heading">&gt; BODY</div>
              <div className="inspect__chips">
                {body.map((chip, index) => (
                  <BodyChip key={index} chip={chip} />
                ))}
              </div>
              {bodyActions.length > 0 && (
                <div className="inspect__ops">
                  {bodyActions.map((row) => (
                    <OpButton key={row.id} row={row} />
                  ))}
                </div>
              )}
            </>
          )}
          {!!show_flavor && !!flavor && (
            <div className="inspect__note">
              <HtmlRenderer html={flavor} />
            </div>
          )}
        </div>
        <Portrait src={portrait} />
      </div>
      {actions.length > 0 && (
        <>
          <div className="inspect__heading">&gt; ACTIONS</div>
          <div className="inspect__ops">
            {actions.map((row) => (
              <OpButton key={row.id} row={row} />
            ))}
          </div>
        </>
      )}
      {!!data.staff?.length && (
        <>
          <div className="inspect__heading">&gt; STAFF</div>
          <div className="inspect__ops">
            {data.staff.map((verb) => (
              <button
                type="button"
                className="inspect__op"
                key={verb.id}
                onClick={() =>
                  act('staff', { id: verb.id, ref: data.staff_target })
                }
              >
                <span className="inspect__opName">{verb.name}</span>
              </button>
            ))}
          </div>
        </>
      )}
      {!!hidden && hidden.length > 0 && <HiddenList rows={hidden} />}
      {(!!flavor || !!has_ooc || !!primary) && (
        <div className="inspect__buttons">
          {(!!flavor || !!has_ooc) && (
            <div className="inspect__row">
              {!!flavor && (
                <button
                  type="button"
                  className="inspect__button"
                  onClick={() => act('flavor')}
                >
                  ≡ Flavor Text
                </button>
              )}
              {!!has_ooc && (
                <button
                  type="button"
                  className="inspect__button"
                  onClick={() => act('ooc')}
                >
                  ≡ OOC Notes
                </button>
              )}
            </div>
          )}
          {!!primary && (
            <button
              type="button"
              className="inspect__button inspect__button--primary"
              onClick={() => act('primary', { id: primary.id })}
            >
              {`> ${primary.name}`}
            </button>
          )}
        </div>
      )}
    </div>
  );
});
