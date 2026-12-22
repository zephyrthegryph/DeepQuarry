import { afterEach, describe, expect, it } from 'bun:test';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@testing-library/react';
import { ColorField, ColorToolsContext, slotColors } from './colors';
import { SliderBox, sliderEndBeyond } from './controls';

afterEach(cleanup);

const slots = slotColors({
  palette_primary: '#111111',
  palette_secondary: '#222222',
  palette_tertiary: '#333333',
  palette_extra1: '#444444',
  palette_extra2: '#555555',
});

const wrap = (node: React.ReactNode) => (
  <ColorToolsContext.Provider value={{ slots, links: {} }}>
    {node}
  </ColorToolsContext.Provider>
);

const applyButton = () => document.querySelector('[aria-label="Apply"]')!;

const open = () => fireEvent.click(document.querySelector('.swatch')!);

describe('ColorField popup', () => {
  it('has Apply as an icon-only checkmark button', () => {
    render(wrap(<ColorField ownsColor color="#111111" onPick={() => {}} />));
    open();
    const button = applyButton();
    expect(button.querySelector('.fa-check')).not.toBeNull();
    expect(button.textContent?.trim()).toBe('');
    expect(screen.queryByText('Apply')).toBeNull();
  });

  it('lists the five slots and Custom, and choosing a slot links the field', () => {
    const linked: string[] = [];
    render(
      wrap(
        <ColorField
          color="#999999"
          onPick={() => {}}
          onLink={(s) => linked.push(s)}
        />,
      ),
    );
    open();
    expect(document.querySelectorAll('.slot-choice').length).toBe(5);
    expect(screen.getByText('Custom')).toBeTruthy();
    fireEvent.click(screen.getByText('Secondary'));
    expect(linked).toEqual(['secondary']);
  });

  it('copies the slot colour when the field cannot link', () => {
    const picked: string[] = [];
    render(wrap(<ColorField color="#999999" onPick={(h) => picked.push(h)} />));
    open();
    fireEvent.click(screen.getByText('Tertiary (eyes)'));
    expect(picked).toEqual(['#333333']);
  });

  it('Custom opens a colour picker whose Apply sets a free colour', () => {
    const picked: string[] = [];
    render(
      wrap(
        <ColorField
          color="#999999"
          onPick={(h) => picked.push(h)}
          onLink={() => {}}
        />,
      ),
    );
    open();
    fireEvent.click(screen.getByText('Custom'));
    fireEvent.click(applyButton());
    expect(picked).toEqual([]);
    fireEvent.input(screen.getByDisplayValue('#999999'), {
      target: { value: '#123456' },
    });
    fireEvent.click(applyButton());
    expect(picked).toEqual(['#123456']);
  });

  it('a palette slot opens the picker alone and its colour is editable', () => {
    const picked: string[] = [];
    render(
      wrap(
        <ColorField ownsColor color="#111111" onPick={(h) => picked.push(h)} />,
      ),
    );
    open();
    expect(document.querySelectorAll('.slot-choice').length).toBe(0);
    fireEvent.click(applyButton());
    expect(picked).toEqual([]);
    fireEvent.input(screen.getByDisplayValue('#111111'), {
      target: { value: '#123456' },
    });
    fireEvent.click(applyButton());
    expect(picked).toEqual(['#123456']);
  });

  it('stays open while the pointer leaves the swatch for the popup, and closes on Escape or an outside press', async () => {
    render(
      wrap(<ColorField color="#999999" onPick={() => {}} onLink={() => {}} />),
    );
    const swatch = document.querySelector('.swatch')!;
    // Floating keeps a closing popup mounted for its fade-out, so "open" is mounted and not closing.
    const state = () =>
      document
        .querySelector('.color-popup')
        ?.closest('.Floating')
        ?.getAttribute('data-transition');
    const isOpen = () => !!state() && state() !== 'close';
    const isClosed = () => !state() || state() === 'close';
    const settle = () => new Promise((resolve) => setTimeout(resolve, 400));
    open();
    await waitFor(() => expect(isOpen()).toBe(true));
    // The pointer leaves the swatch toward the popup, over the gap, then onto the popup.
    fireEvent.mouseLeave(swatch);
    fireEvent.mouseOut(swatch);
    fireEvent.mouseMove(document.body);
    await settle();
    expect(isOpen()).toBe(true);
    const popup = document.querySelector('.color-popup')!;
    fireEvent.mouseEnter(popup);
    fireEvent.mouseLeave(popup);
    await settle();
    expect(isOpen()).toBe(true);
    fireEvent.keyDown(document, { key: 'Escape' });
    await waitFor(() => expect(isClosed()).toBe(true));
    await settle();
    open();
    await waitFor(() => expect(isOpen()).toBe(true));
    fireEvent.mouseDown(document.body);
    await waitFor(() => expect(isClosed()).toBe(true));
  });
});

describe('ColorField glow slider', () => {
  it('shows a Glow slider in the popup only for a colour that can glow', () => {
    render(wrap(<ColorField color="#999999" onPick={() => {}} />));
    open();
    expect(document.querySelector('.glow-slider')).toBeNull();
    cleanup();
    render(
      wrap(
        <ColorField color="#999999" glowKey="eyes_color" onPick={() => {}} />,
      ),
    );
    open();
    expect(document.querySelector('.glow-slider')).not.toBeNull();
    expect(screen.getByText('Glow')).toBeTruthy();
  });

  it('puts no glow text on the swatch, only the halo', () => {
    render(
      <ColorToolsContext.Provider
        value={{ slots, links: {}, glow: { eyes_color: 40 } }}
      >
        <ColorField color="#999999" glowKey="eyes_color" onPick={() => {}} />
      </ColorToolsContext.Provider>,
    );
    const swatch = document.querySelector('.swatch')!;
    expect(swatch.getAttribute('title') ?? '').not.toMatch(/glow/i);
    expect(swatch.textContent ?? '').not.toMatch(/glow|%/i);
    expect(swatch.querySelector('span')!.getAttribute('style')).toContain(
      'box-shadow',
    );
  });
});

describe('ColorField glow of a palette slot', () => {
  it('a palette slot has its own Glow slider', () => {
    render(
      wrap(
        <ColorField
          ownsColor
          color="#111111"
          glowKey="slot:primary"
          onPick={() => {}}
        />,
      ),
    );
    open();
    expect(document.querySelector('.glow-slider')).not.toBeNull();
  });

  it('a field linked to a slot has no slider and no glow text', () => {
    render(
      <ColorToolsContext.Provider
        value={{
          slots,
          links: {},
          glow: { hair_color: 10, 'slot:secondary': 70 },
        }}
      >
        <ColorField
          color="#222222"
          glowKey="hair_color"
          linked="secondary"
          onPick={() => {}}
          onLink={() => {}}
        />
      </ColorToolsContext.Provider>,
    );
    expect(
      document.querySelector('.swatch')!.getAttribute('title') ?? '',
    ).not.toMatch(/glow/i);
    open();
    expect(document.querySelector('.glow-slider')).toBeNull();
    expect(screen.queryByText(/Glow \d+%/)).toBeNull();
  });

  it('an unlinked field goes back to its own level', () => {
    render(
      <ColorToolsContext.Provider
        value={{
          slots,
          links: {},
          glow: { hair_color: 10, 'slot:secondary': 70 },
        }}
      >
        <ColorField
          color="#999999"
          glowKey="hair_color"
          onPick={() => {}}
          onLink={() => {}}
        />
      </ColorToolsContext.Provider>,
    );
    open();
    expect(document.querySelector('.glow-slider')).not.toBeNull();
  });
});

describe('SliderBox ends', () => {
  it('names the end a release beyond the bar lands on', () => {
    expect(sliderEndBeyond(90, 100, 300, 0, 100)).toBe(0);
    expect(sliderEndBeyond(100, 100, 300, 0, 100)).toBe(0);
    expect(sliderEndBeyond(301, 100, 300, 0, 100)).toBe(100);
    expect(sliderEndBeyond(200, 100, 300, 0, 100)).toBeNull();
  });

  it('commits the minimum when a drag that stopped short is released left of the bar', async () => {
    const commits: number[] = [];
    render(
      <SliderBox
        serverValue={50}
        min={0}
        max={100}
        step={1}
        onCommit={(v) => commits.push(v)}
      />,
    );
    const wrapper = document.querySelector('.Slider')!.parentElement!;
    wrapper.getBoundingClientRect = () =>
      ({
        left: 100,
        right: 300,
        width: 200,
        top: 0,
        bottom: 10,
        height: 10,
        x: 100,
        y: 0,
      }) as DOMRect;
    fireEvent.mouseDown(document.querySelector('.Slider')!, { screenX: 200 });
    fireEvent.mouseUp(document, { clientX: 20 });
    await waitFor(() => expect(commits).toEqual([0]), { timeout: 1000 });
  });
});

describe('exact numeric entry', () => {
  it('uses keyboard entry for age and clamps to the configured limits', () => {
    const saved: number[] = [];
    render(
      <SliderBox
        numericOnly
        serverValue={21}
        min={18}
        max={300}
        step={1}
        onCommit={(value) => saved.push(value)}
      />,
    );
    const input = screen.getByLabelText('Age');
    expect(input.classList.contains('RestrictedInput')).toBe(true);
    fireEvent.input(input, { target: { value: '120' } });
    fireEvent.blur(input);
    expect(saved).toEqual([120]);
    fireEvent.input(input, { target: { value: '301' } });
    fireEvent.blur(input);
    expect(saved).toEqual([120, 300]);
  });

  it('opens an exact entry on right-click and respects decimal steps', () => {
    const saved: number[] = [];
    const { container } = render(
      <SliderBox
        serverValue={1}
        min={0}
        max={2}
        step={0.1}
        onCommit={(value) => saved.push(value)}
      />,
    );
    fireEvent.contextMenu(container.firstElementChild!);
    const input = screen.getByLabelText('Exact value');
    fireEvent.input(input, { target: { value: '1.72' } });
    fireEvent.blur(input);
    expect(saved).toEqual([1.7]);
  });
});
