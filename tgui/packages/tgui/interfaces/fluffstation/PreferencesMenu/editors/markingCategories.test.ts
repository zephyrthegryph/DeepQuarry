import { describe, expect, it } from 'bun:test';
import {
  categoryCounts,
  groupMarkings,
  type MarkingEntry,
  markingMatches,
  markingRegion,
} from './markingCategories';

const entry = (
  name: string,
  category: string,
  body_parts: string[],
): MarkingEntry => ({ key: name, name, category, body_parts });

const CATEGORIES = ['Eyes & brows', 'Scars', 'Full-body patterns'];
const ENTRIES = [
  entry('Scar, Left Hand', 'Scars', ['l_hand']),
  entry('Scar, Chin', 'Scars', ['head']),
  entry('Scar, Belly', 'Scars', ['torso']),
  entry('Scar 10', 'Scars', ['head']),
  entry('Scar 9', 'Scars', ['head']),
  entry('Eye Stripe', 'Eyes & brows', ['head']),
  entry('Spots', 'Full-body patterns', ['head', 'torso', 'l_leg']),
  entry('Legacy', 'Old server category', ['head']),
];

describe('markingRegion', () => {
  it('names the one region a marking sits on, or several', () => {
    expect(markingRegion(['head'])).toBe('Head');
    expect(markingRegion(['torso', 'groin'])).toBe('Torso');
    expect(markingRegion(['l_arm', 'r_hand'])).toBe('Arms & hands');
    expect(markingRegion(['l_leg', 'r_foot'])).toBe('Legs & feet');
    expect(markingRegion(['head', 'torso'])).toBe('Several regions');
  });
});

describe('categoryCounts', () => {
  it('keeps the server order, drops empty categories, keeps unknown ones last', () => {
    expect(categoryCounts(ENTRIES, CATEGORIES)).toEqual([
      ['Eyes & brows', 1],
      ['Scars', 5],
      ['Full-body patterns', 1],
      ['Old server category', 1],
    ]);
    expect(categoryCounts(ENTRIES.slice(0, 2), CATEGORIES)).toEqual([
      ['Scars', 2],
    ]);
  });
});

describe('groupMarkings', () => {
  it('heads a category spread over regions by region, sorted by name (numbers in order)', () => {
    const groups = groupMarkings(ENTRIES, CATEGORIES, 'Scars', '');
    expect(groups.map((g) => g.header)).toEqual([
      'Head',
      'Torso',
      'Arms & hands',
    ]);
    expect(groups[0].entries.map((e) => e.name)).toEqual([
      'Scar 9',
      'Scar 10',
      'Scar, Chin',
    ]);
  });

  it('gives a one-region category no header', () => {
    const groups = groupMarkings(ENTRIES, CATEGORIES, 'Eyes & brows', '');
    expect(groups).toEqual([{ header: '', entries: [ENTRIES[5]] }]);
  });

  it('searches every category and heads the results by category', () => {
    const groups = groupMarkings(ENTRIES, CATEGORIES, 'Eyes & brows', 'chin');
    expect(groups.map((g) => g.header)).toEqual(['Scars']);
    const byPart = groupMarkings(ENTRIES, CATEGORIES, null, 'l leg');
    expect(byPart.map((g) => [g.header, g.entries.map((e) => e.name)])).toEqual(
      [['Full-body patterns', ['Spots']]],
    );
  });
});

describe('markingMatches', () => {
  it('matches the name, the category and the body part labels', () => {
    expect(markingMatches(ENTRIES[0], 'left hand')).toBe(true);
    expect(markingMatches(ENTRIES[0], 'scars')).toBe(true);
    expect(markingMatches(ENTRIES[0], 'L hand')).toBe(true);
    expect(markingMatches(ENTRIES[0], 'tattoo')).toBe(false);
  });
});
