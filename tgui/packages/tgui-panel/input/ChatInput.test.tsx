// The chat input row's Ctrl+B/I/U shortcuts: they wrap the selection in the chat's bold, italic and underline markers, open an empty
// pair with the caret between, and stay inside the field (no other hotkey, nothing for the game). The row has no format buttons.
import '../column/requireContext.testing';
import { afterEach, describe, expect, it } from 'bun:test';
import { cleanup, fireEvent, render } from '@testing-library/react';

const { ChatInput } = await import('./ChatInput');
const { store } = await import('../events/store');
const { chatDraftAtom } = await import('./atoms');

afterEach(() => {
  cleanup();
  store.set(chatDraftAtom, '');
});

function field(container: HTMLElement) {
  return container.querySelector('input.ChatInput__field') as HTMLInputElement;
}

/** Types a draft and selects a range, as the player would before the shortcut. */
function prepare(container: HTMLElement, text: string, start: number, end: number) {
  const input = field(container);
  fireEvent.change(input, { target: { value: text } });
  input.setSelectionRange(start, end);
  return input;
}

describe('the chat input shortcuts', () => {
  it('returns to the map on empty Enter, including whitespace', () => {
    const { container } = render(<ChatInput />);
    for (const draft of ['', '   ']) {
      const input = prepare(container, draft, 0, 0);
      input.focus();
      expect(document.activeElement).toBe(input);
      fireEvent.keyDown(input, { key: 'Enter' });
      expect(document.activeElement).not.toBe(input);
    }
  });

  it('keeps focus on Shift+Enter and composition confirmation', () => {
    const { container } = render(<ChatInput />);
    const input = field(container);
    input.focus();
    fireEvent.keyDown(input, { key: 'Enter', shiftKey: true });
    fireEvent.keyDown(input, { key: 'Enter', isComposing: true });
    expect(document.activeElement).toBe(input);
  });

  it('has no format buttons and no preview', () => {
    const { container } = render(<ChatInput />);
    expect(container.querySelector('.FormatButtons')).toBeNull();
    expect(container.querySelector('.SpeechPreview')).toBeNull();
  });

  it('wraps the selection in the bold, italic and underline markers', () => {
    const { container } = render(<ChatInput />);
    const cases: [string, string][] = [
      ['b', 'say +hi+'],
      ['i', 'say |hi|'],
      ['u', 'say _hi_'],
    ];
    for (const [key, expected] of cases) {
      const input = prepare(container, 'say hi', 4, 6);
      fireEvent.keyDown(input, { key, ctrlKey: true });
      expect(input.value).toBe(expected);
      store.set(chatDraftAtom, '');
    }
  });

  it('opens an empty pair with the caret between the markers', () => {
    const { container } = render(<ChatInput />);
    const input = prepare(container, 'say ', 4, 4);
    fireEvent.keyDown(input, { key: 'b', ctrlKey: true });
    expect(input.value).toBe('say ++');
    expect(input.selectionStart).toBe(5);
    expect(input.selectionEnd).toBe(5);
  });

  it('takes the shortcut off a wrapped selection again', () => {
    const { container } = render(<ChatInput />);
    const input = prepare(container, 'say hi', 4, 6);
    fireEvent.keyDown(input, { key: 'i', ctrlKey: true });
    expect(input.value).toBe('say |hi|');
    fireEvent.keyDown(input, { key: 'i', ctrlKey: true });
    expect(input.value).toBe('say hi');
  });

  it('keeps the key to itself', () => {
    const { container } = render(<ChatInput />);
    const input = prepare(container, 'hello', 0, 5);
    // fireEvent returns false when the default was prevented.
    expect(fireEvent.keyDown(input, { key: 'u', ctrlKey: true })).toBe(false);
    expect(fireEvent.keyDown(input, { key: 'b', ctrlKey: true })).toBe(false);
    // Without ctrl the letter is an ordinary key.
    expect(fireEvent.keyDown(input, { key: 'b' })).toBe(true);
  });
});
