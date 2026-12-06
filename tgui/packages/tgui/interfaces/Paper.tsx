// Paper — TGUI.
//
// `segments` is an ordered list of {type: "text" | "field", ...}. Text
// segments are pencode-rendered HTML from the in-game pen tool; they go
// through HtmlRenderer (DOMParser-walked into real React) — no
// dangerouslySetInnerHTML. Field segments are positional blanks; in
// write mode each is a Button that opens a tgui_input_text prompt.

import { useState } from 'react';
import { useBackend } from 'tgui/backend';
import { RawEditor } from 'tgui/components/RawEditor';
import { Window } from 'tgui/layouts';
import { Box, Button, Section } from 'tgui-core/components';
import { HtmlRenderer } from './common/HtmlRenderer';
import { PENCODE_TOOLS } from './common/pencodeTools';
import { pencodePreview } from './common/pencodePreview';
import type { PaperActions, PaperData } from './generated/Paper';

type Data = PaperData;

export const Paper = () => {
  const { data, act } = useBackend<Data, PaperActions>();
  const { view, title, segments = [], stamps, garbled } = data;
  const writeMode = view === 'write';
  const [draft, setDraft] = useState('');

  return (
    <Window width={560} height={620} title={title || 'Paper'}>
      <Window.Content scrollable>
        <Section>
          {segments.map((seg, i) => {
            if (seg.type === 'text') {
              const text = garbled ? scramblePencode(seg.text) : seg.text;
              return (
                <Box inline key={i} style={{ whiteSpace: 'pre-wrap' }}>
                  <HtmlRenderer html={text} act={act} />
                </Box>
              );
            }
            const filled = seg.text && seg.text.trim() !== '';
            if (writeMode) {
              return (
                <Button
                  inline
                  compact
                  key={i}
                  onClick={() => act('write_field', { id: seg.id })}
                >
                  {filled ? <HtmlRenderer html={seg.text} /> : '_______'}
                </Button>
              );
            }
            return (
              <Box inline key={i} italic color={filled ? undefined : 'label'}>
                {filled ? <HtmlRenderer html={seg.text} /> : '_______'}
              </Box>
            );
          })}
          {stamps ? (
            <Box mt={2}>
              <HtmlRenderer html={stamps} />
            </Box>
          ) : null}
        </Section>
        {writeMode ? (
          <Section
            title="Write"
            buttons={
              <Button
                icon="pen"
                color="good"
                disabled={!draft.trim()}
                onClick={() => {
                  act('write_text', { id: 'end', text: draft });
                  setDraft('');
                }}
              >
                Write to paper
              </Button>
            }
          >
            <Box style={{ height: '16em' }}>
              <RawEditor
                value={draft}
                onChange={setDraft}
                tools={PENCODE_TOOLS}
                placeholder="Write in pen markup: [b]bold[/b], [i]italic[/i], [u]underline[/u], [field], [sign]..."
                preview={
                  <Box style={{ whiteSpace: 'pre-wrap' }}>
                    <HtmlRenderer html={pencodePreview(draft)} />
                  </Box>
                }
              />
            </Box>
          </Section>
        ) : null}
      </Window.Content>
    </Window>
  );
};

// Garble outside of HTML tags only — preserves formatting markup while
// hiding the underlying words, same intent as the legacy stars() helper.
const scramblePencode = (html: string): string => {
  let inTag = false;
  let out = '';
  for (const ch of html) {
    if (ch === '<') inTag = true;
    if (inTag) {
      out += ch;
    } else if (/[a-zA-Z]/.test(ch)) {
      out += '*';
    } else {
      out += ch;
    }
    if (ch === '>') inTag = false;
  }
  return out;
};
