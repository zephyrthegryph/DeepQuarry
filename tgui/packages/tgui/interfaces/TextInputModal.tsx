import { useRef, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Label } from 'tgui/components/Label';
import { FormatButtons } from 'tgui/kit';
import { Window } from 'tgui/layouts';
import { Section, Stack, TextArea } from 'tgui-core/components';
import { isEscape } from 'tgui-core/keys';
import { enterSubmits } from './common/enterSubmits';
import { InputButtons } from './common/InputButtons';
import { Loader } from './common/Loader';
import type {
  TextInputModalActions,
  TextInputModalData,
} from './generated/TextInputModal';

type TextInputData = TextInputModalData;

export const sanitizeMultiline = (toSanitize: string) => {
  return toSanitize.replace(/(\n|\r\n){3,}/g, '\n\n');
};

export const removeAllSkiplines = (toSanitize: string) => {
  return toSanitize.replace(/[\r\n]+/g, '');
};

/** The narrowest the entry field is drawn: a prompt for text opens wide enough to type in, whatever the message. */
const TEXT_FIELD_MIN_WIDTH = '280px';
/** The least height a multi-line entry has (about four lines): the window fits its content, so a field that only fills has none to give. */
const MULTILINE_MIN_HEIGHT = '76px';

export const TextInputModal = (props) => {
  const { act, data } = useBackend<TextInputData, TextInputModalActions>();
  const { large_buttons, max_length, multiline, timeout, title, spellcheck } =
    data;
  const message = data.message ?? '';
  const placeholder = data.placeholder ?? '';

  const [input, setInput] = useState(placeholder || '');
  const box = useRef<HTMLDivElement>(null);

  function onType(value: string) {
    if (value === input) {
      return;
    }
    const sanitizedInput = multiline
      ? sanitizeMultiline(value)
      : removeAllSkiplines(value);
    setInput(sanitizedInput);
  }

  const visualMultiline = multiline || input.length >= 30;
  // Dynamically changes the window height based on the message.
  const windowHeight =
    157 +
    (message.length > 30 ? Math.ceil(message.length / 2.7) : 0) +
    (visualMultiline ? 75 : 0) +
    (message.length && large_buttons ? 5 : 0);

  function handleKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    if (enterSubmits(event, visualMultiline)) {
      act('submit', { entry: input });
    }
    if (isEscape(event.key)) {
      act('cancel');
    }
  }

  // This is the length of the input in terms of unicode code points.
  // Should be equivalent to what length_char would output for the same string in BYOND.
  const char_length = [...input].length;

  return (
    <Window
      hideStatus
      fitPerOpen
      focusInput
      title={title}
      width={325}
      height={windowHeight}
    >
      {!!timeout && <Loader value={timeout} />}
      <Window.Content onKeyDown={handleKeyDown}>
        <Section fill>
          <Stack fill vertical>
            <Stack.Item>
              <Label>{message}</Label>
            </Stack.Item>
            <Stack.Item>
              <FormatButtons
                value={input}
                field={() =>
                  box.current?.querySelector('textarea, input') ?? null
                }
                onEdit={(edit) => onType(edit.value)}
              />
            </Stack.Item>
            <Stack.Item grow minWidth={TEXT_FIELD_MIN_WIDTH}>
              <div ref={box} style={{ height: '100%' }}>
                <TextArea
                  autoFocus
                  autoSelect
                  fluid
                  spellcheck={!!spellcheck}
                  userMarkup={{ u: '_', i: '|', b: '+' }}
                  height={visualMultiline ? '100%' : '1.8rem'}
                  minHeight={visualMultiline ? MULTILINE_MIN_HEIGHT : undefined}
                  maxLength={max_length ?? undefined}
                  onEscape={() => act('cancel')}
                  onChange={onType}
                  placeholder="Type something..."
                  value={input}
                />
              </div>
            </Stack.Item>
            <Stack.Item>
              <InputButtons
                input={input}
                message={`${char_length}/${max_length || '∞'}`}
              />
            </Stack.Item>
          </Stack>
        </Section>
      </Window.Content>
    </Window>
  );
};
