import { afterEach, describe, expect, it } from 'bun:test';
import { cleanup, fireEvent, render } from '@testing-library/react';
import { useState } from 'react';
import { RawEditor } from './RawEditor';
import * as ops from './rawops';

afterEach(cleanup);

const at = (text: string, start: number, end = start) => ({ text, start, end });

describe('raw editor operations', () => {
  it('wraps the selection and takes the wrapping off again', () => {
    const r = ops.wrap(at('a word b', 2, 6), '[b]', '[/b]');
    expect(r.text).toBe('a [b]word[/b] b');
    expect(ops.wrap(r, '[b]', '[/b]').text).toBe('a word b');
    expect(ops.wrap(at('x', 1), '+')).toEqual({
      text: 'x++',
      start: 2,
      end: 2,
    });
  });
  it('inserts blocks on their own lines and text at the caret', () => {
    expect(ops.block(at('one', 1), '[hr]').text).toBe('one\n\n[hr]');
    expect(ops.insert(at('ab', 1), '[field]').text).toBe('a[field]b');
  });
  it('sets and clears a line marker', () => {
    const f = (s: ops.Sel) => ops.linePrefix(s, () => '- ', /^- /);
    expect(f(at('a\nb', 0, 3)).text).toBe('- a\n- b');
    expect(f(at('- a', 0)).text).toBe('a');
  });
});

const Harness = () => {
  const [v, setV] = useState('hello');
  return (
    <RawEditor
      value={v}
      onChange={setV}
      view="edit"
      preview={<span data-testid="p">{v}</span>}
      tools={[
        {
          key: 'b',
          label: 'B',
          title: 'Bold',
          shortcut: 'b',
          run: (s) => ops.wrap(s, '[b]', '[/b]'),
        },
      ]}
    />
  );
};

describe('RawEditor', () => {
  it('edits the raw text in a textarea and a button writes markup into it', () => {
    const { container } = render(<Harness />);
    const area = container.querySelector('textarea') as HTMLTextAreaElement;
    expect(area.value).toBe('hello');
    expect(container.querySelector('[contenteditable]')).toBeNull();
    area.setSelectionRange(0, 5);
    fireEvent.click(container.querySelector('.RawEditor__btn') as HTMLElement);
    expect(area.value).toBe('[b]hello[/b]');
  });
  it('switches between the edit, rendered and split views', () => {
    const { container, getByText } = render(
      <RawEditor
        value="x"
        onChange={() => {}}
        tools={[]}
        preview={<i>pv</i>}
      />,
    );
    expect(container.querySelector('textarea')).not.toBeNull();
    expect(container.querySelector('.RawEditor__preview')).not.toBeNull();
    fireEvent.click(getByText('Rendered'));
    expect(container.querySelector('textarea')).toBeNull();
    fireEvent.click(getByText('Edit'));
    expect(container.querySelector('.RawEditor__preview')).toBeNull();
  });
});
