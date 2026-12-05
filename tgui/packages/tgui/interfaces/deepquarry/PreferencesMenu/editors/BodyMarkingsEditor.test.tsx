import { afterEach, describe, expect, it } from 'bun:test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { MarkingPicker, previewMarkingLayers } from './BodyMarkingsEditor';

afterEach(cleanup);

const style = (name: string, category: string, body_parts: string[]) => ({
  name,
  category,
  body_parts,
  icon: '',
  icon_state: '',
});

const CATEGORIES = ['Eyes & brows', 'Scars', 'Full-body patterns'];
const STYLES = {
  'Third Eye (Low)': style('Third Eye (Low)', 'Eyes & brows', ['head']),
  'Eye Stripe': style('Eye Stripe', 'Eyes & brows', ['head']),
  'Scar, Left Hand': style('Scar, Left Hand', 'Scars', ['l_hand']),
  'Scar, Chin': style('Scar, Chin', 'Scars', ['head']),
  'Scar, Cheek (Left)': style('Scar, Cheek (Left)', 'Scars', ['head']),
  'Scar, Muzzle (Teshari)': style('Scar, Muzzle (Teshari)', 'Scars', ['head']),
  Spots: style('Spots', 'Full-body patterns', ['head', 'torso', 'l_arm']),
};

const picker = (
  overrides: Partial<Parameters<typeof MarkingPicker>[0]> = {},
) => {
  const added: string[] = [];
  render(
    <MarkingPicker
      styles={STYLES}
      categories={CATEGORIES}
      layers={[]}
      incompatible={['Scar, Muzzle (Teshari)']}
      onAdd={(key) => added.push(key)}
      {...overrides}
    />,
  );
  return added;
};

const markingList = () =>
  document.querySelector('[style*="overflow-y: auto"]') as Element;

/// The visible text of the marking list's rows, top to bottom.
const listed = () =>
  [...markingList().querySelectorAll('.Button')].map(
    (b) => b.textContent ?? '',
  );

/// The list's group headers (labels outside a row), top to bottom.
const headers = () =>
  [...markingList().querySelectorAll('.color-label')]
    .filter((l) => !l.closest('.Button'))
    .map((l) => l.textContent ?? '');

/// The category column's buttons (every button left of the list).
const categoryButtons = () =>
  [...document.querySelectorAll('.Button')]
    .filter((b) => !markingList().contains(b))
    .map((b) => b.textContent ?? '')
    .filter((t) => CATEGORIES.some((c) => t.startsWith(c)));

describe('MarkingPicker', () => {
  it('lists the server categories in order, with what each holds', () => {
    picker();
    // The Teshari scar is not counted: this species cannot wear it.
    expect(categoryButtons()).toEqual([
      'Eyes & brows2',
      'Scars3',
      'Full-body patterns1',
    ]);
  });

  it('opens on the first category, one region needs no header, sorted by name', () => {
    picker();
    expect(listed().map((t) => t.replace(/Head$/, ''))).toEqual([
      'Eye Stripe',
      'Third Eye (Low)',
    ]);
    expect(headers()).toEqual([]);
  });

  it('heads a category spread over several regions by region', () => {
    picker();
    fireEvent.click(screen.getByText('Scars'));
    expect(headers()).toEqual(['Head', 'Arms & hands']);
    expect(listed().map((t) => t.replace(/(Head|L hand)$/, ''))).toEqual([
      'Scar, Cheek (Left)',
      'Scar, Chin',
      'Scar, Left Hand',
    ]);
  });

  it('adds the marking that is clicked, and hides one already worn', () => {
    const added = picker({
      layers: [['Eye Stripe', { color: '#ffffff' }]],
    });
    expect(screen.queryByText('Eye Stripe')).toBeNull();
    fireEvent.click(screen.getByText('Third Eye (Low)'));
    expect(added).toEqual(['Third Eye (Low)']);
  });

  it('a region-scoped picker opens on a category that has something there', () => {
    picker({ zones: ['l_hand'] });
    expect(listed().map((t) => t.replace(/L hand$/, ''))).toEqual([
      'Scar, Left Hand',
    ]);
  });
});

describe('marking try-on preview', () => {
  const meta = (icon: string, icon_state: string) => ({
    ...style(icon_state, 'Scars', ['head']),
    icon,
    icon_state,
  });
  const styles = {
    Worn: meta('worn.dmi', 'worn'),
    Candidate: meta('cand.dmi', 'cand'),
  };

  it('stacks the worn markings in their colour and the candidate in white on top', () => {
    const layers = previewMarkingLayers(
      [['Worn', { color: '#ff0000', head: { color: '#ff0000', on: 1 } }]],
      styles,
      'Candidate',
    );
    expect(layers).toEqual([
      { icon: 'worn.dmi', icon_state: 'worn', color: '#ff0000' },
      { icon: 'cand.dmi', icon_state: 'cand', color: '#ffffff' },
    ]);
  });

  it('shows no candidate when nothing is pointed at', () => {
    expect(previewMarkingLayers([], styles, null)).toEqual([]);
  });

  it('carries none of the removed hint texts', () => {
    picker({ body: [] });
    expect(screen.queryByText('Point at a marking to try it on')).toBeNull();
    expect(
      screen.queryByText('On this character', { exact: false }),
    ).toBeNull();
  });
});
