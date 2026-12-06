import { afterEach, describe, expect, it } from 'bun:test';
import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { useState } from 'react';
import { SyncedRestrictedInput } from './SyncedRestrictedInput';

afterEach(cleanup);

function Harness() {
  const [value, setValue] = useState(100);
  return (
    <div>
      <SyncedRestrictedInput
        autoFocus
        minValue={25}
        maxValue={600}
        value={value}
        onChange={setValue}
      />
      <button type="button" onClick={() => setValue(600)}>
        max
      </button>
      <button type="button" onClick={() => setValue((v) => v + 1)}>
        up
      </button>
      <span data-testid="sent">{value}</span>
    </div>
  );
}

const field = (container: HTMLElement) =>
  container.querySelector('input') as HTMLInputElement;

describe('SyncedRestrictedInput', () => {
  it('shows a value a button set while the field has focus', async () => {
    const { container, getByText, getByTestId } = render(<Harness />);
    field(container).focus();
    expect(field(container).value).toBe('100');
    await act(async () => {
      fireEvent.click(getByText('max'));
    });
    expect(getByTestId('sent').textContent).toBe('600');
    expect(field(container).value).toBe('600');
    await act(async () => {
      fireEvent.click(getByText('up'));
    });
    expect(field(container).value).toBe('601');
  });

  it('keeps what the player types, without remounting', async () => {
    const { container, getByTestId } = render(<Harness />);
    const before = field(container);
    await act(async () => {
      fireEvent.change(before, { target: { value: '150' } });
    });
    expect(getByTestId('sent').textContent).toBe('150');
    expect(field(container)).toBe(before);
    expect(field(container).value).toBe('150');
  });
});
