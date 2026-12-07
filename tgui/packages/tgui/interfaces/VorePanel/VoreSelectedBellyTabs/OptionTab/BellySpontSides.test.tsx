// The spontaneous-vore sides on a belly: each side is a toggle that sends the one setter (set_spont_belly), and the read view lists them.
import { afterEach, describe, expect, it } from 'bun:test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { VoreActContext } from '../../VorePanelElements/voreAct';
import { BellySpontSides } from './BellySpontSides';

const sent: [string, Record<string, unknown> | undefined][] = [];

afterEach(() => {
  cleanup();
  sent.length = 0;
});

const renderSides = (editMode: boolean, sides: string[]) =>
  render(
    <VoreActContext.Provider value={(a, p) => sent.push([a, p])}>
      <BellySpontSides editMode={editMode} bellyName="Gullet" sides={sides} />
    </VoreActContext.Provider>,
  );

describe('BellySpontSides', () => {
  it('turns a side on for this belly and off to no belly', () => {
    const { container } = renderSides(true, ['front']);
    expect(container.querySelectorAll('[data-spont]').length).toBe(4);
    fireEvent.click(screen.getByText('Rear'));
    fireEvent.click(screen.getByText('Front'));
    expect(sent).toEqual([
      ['set_spont_belly', { attribute: 'rear', val: 'Gullet' }],
      ['set_spont_belly', { attribute: 'front', val: 'Current Selected' }],
    ]);
  });

  it('lists the sides when not editing', () => {
    renderSides(false, ['left', 'rear']);
    expect(screen.getByText('Rear, Left')).toBeDefined();
    cleanup();
    renderSides(false, []);
    expect(screen.getByText('-')).toBeDefined();
  });
});
