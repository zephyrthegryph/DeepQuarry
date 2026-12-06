import { afterEach, describe, expect, it } from 'bun:test';
import { cleanup, fireEvent, render } from '@testing-library/react';
import { createRef } from 'react';
import { FormatButtons } from './FormatButtons';

afterEach(cleanup);

describe('FormatButtons', () => {
  it('wraps the selection in the chat markers', () => {
    const field = createRef<HTMLInputElement>();
    const edits: string[] = [];
    const { container } = render(
      <>
        <input ref={field} defaultValue="say hi" />
        <FormatButtons
          value="say hi"
          field={field}
          onEdit={(e) => edits.push(e.value)}
        />
      </>,
    );
    (field.current as HTMLInputElement).setSelectionRange(4, 6);
    const [bold, italic, under] = Array.from(
      container.querySelectorAll('.FormatButtons__btn'),
    );
    fireEvent.click(bold);
    fireEvent.click(italic);
    fireEvent.click(under);
    expect(edits).toEqual(['say +hi+', 'say |hi|', 'say _hi_']);
  });
});
