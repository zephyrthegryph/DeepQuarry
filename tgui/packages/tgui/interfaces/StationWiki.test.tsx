import { afterEach, describe, expect, it } from 'bun:test';
import { act, cleanup, render } from '@testing-library/react';
import { gameDataAtom, store } from '../events/store';
import fixture from './__fixtures__/windows/StationWiki.json';
import {
  buildTree,
  calloutOf,
  folderTarget,
  groupWikiLinks,
  wikiTone,
  parentKey,
  plainText,
  StationWiki,
  searchIndex,
} from './StationWiki';

afterEach(cleanup);

type Row = [string, string, string, string];
const index = fixture.index as Row[];

describe('StationWiki', () => {
  it('renders the fixture article with its infobox, callouts, chips and folder files', () => {
    store.set(gameDataAtom, fixture);
    act(() => render(<StationWiki />));
    const root = document.body;
    expect(!!root.querySelector('.TitleBar__statusIcon')).toBe(false);
    expect(root.querySelector('.Section__titleText')?.textContent).toBe(
      'Concussion',
    );
    // The first labelled facts move into the infobox, not the body.
    const infobox = root.querySelector('.StationWiki__infobox');
    expect(infobox?.textContent).toContain('Self-resolving');
    expect(
      root.querySelectorAll('.StationWiki__body > .StationWiki__facts').length,
    ).toBe(0);
    expect(root.querySelector('.StationWiki__callout--danger')).toBeTruthy();
    expect(root.querySelector('.StationWiki__callout--warning')).toBeTruthy();
    expect(root.querySelector('.StationWiki__chip--good')).toBeTruthy();
    // The path shows the folder the file is in.
    expect(root.querySelector('.StationWiki__path')?.textContent).toContain(
      'Neurological',
    );
    // The file's folder is listed docked under it, as under a folder's README.
    expect(root.querySelector('.StationWiki__dock')?.textContent).toContain(
      'Skull fracture',
    );
  });

  it('draws no icons but the back and forward arrows, and no terminal look', () => {
    store.set(gameDataAtom, fixture);
    act(() => render(<StationWiki />));
    const icons = [...document.body.querySelectorAll('.fa, .fas, svg, img')];
    expect(icons.every((el) => el.closest('.StationWiki__bar'))).toBe(true);
    expect(document.body.textContent).not.toMatch(/drwxr|\$ cat|\$ ls|\[cd/);
    expect(document.body.querySelector('.theme-hackerman')).toBeNull();
  });

  it('opens on the home: the root README, then the root listing, nothing else', () => {
    store.set(gameDataAtom, { ...fixture, requested: '', article: null });
    act(() => render(<StationWiki />));
    const body = document.body.querySelector('.StationWiki__body');
    expect(body?.querySelector('.StationWiki__readme')?.textContent).toContain(
      'Station reference',
    );
    const text = body?.textContent ?? '';
    expect(text.indexOf('Station reference')).toBeLessThan(
      text.indexOf('Medical/'),
    );
    const names = Array.from(
      body?.querySelectorAll('.StationWiki__name--folder') ?? [],
    ).map((n) => n.textContent);
    expect(names).toContain('Medical/');
    // Only the README and the listing: no article blocks.
    expect(body?.querySelector('.StationWiki__p, .StationWiki__callout')).toBe(
      null,
    );
  });

  it('opens a folder from the path, README first, then its listing', () => {
    store.set(gameDataAtom, fixture);
    act(() => render(<StationWiki />));
    const crumbs = document.body.querySelectorAll('.StationWiki__crumb');
    // crumbs: "/", "Medical", "Conditions", "Neurological"
    act(() => (crumbs[1] as HTMLElement).click());
    const body = document.body.querySelector('.StationWiki__body');
    expect(body?.querySelector('.StationWiki__readme')?.textContent).toContain(
      'what hurts people',
    );
    const text = body?.textContent ?? '';
    expect(text.indexOf('what hurts people')).toBeLessThan(
      text.indexOf('Conditions/'),
    );
    expect(
      body?.querySelectorAll('.StationWiki__name--folder').length,
    ).toBeGreaterThan(1);
  });

  it('goes up through ../ and home to the root', () => {
    store.set(gameDataAtom, fixture);
    act(() => render(<StationWiki />));
    const button = (label: string) =>
      Array.from(document.body.querySelectorAll('.Button')).find(
        (b) => b.textContent?.trim() === label,
      ) as HTMLElement;
    // Under a file, ../ is the first row of its folder's docked listing: it opens that folder's parent.
    act(() => button('../').click());
    expect(
      document.body.querySelector('.Section__titleText')?.textContent,
    ).toBe('/Medical/Conditions/');
    act(() => button('Home').click());
    expect(
      document.body.querySelector('.Section__titleText')?.textContent,
    ).toBe('Station Wiki');
    expect(
      document.body.querySelector('.StationWiki__readme')?.textContent,
    ).toContain('Station reference');
    expect(parentKey('Medical/Conditions')).toBe('Medical');
    expect(parentKey('Medical')).toBe('');
  });

  it('a link ending in / opens that folder; a missing folder is a dead link', () => {
    store.set(gameDataAtom, {
      ...fixture,
      requested: '',
      article: null,
      readmes: {
        ...fixture.readmes,
        '': 'Read [[Medical/Conditions/|conditions]] or [[Medical/Nowhere/|nothing]].',
      },
    });
    act(() => render(<StationWiki />));
    const body = document.body.querySelector('.StationWiki__body');
    const link = body?.querySelector('a.StationWiki__link') as HTMLElement;
    expect(link.textContent).toBe('conditions');
    expect(body?.querySelector('.StationWiki__deadLink')?.textContent).toBe(
      'nothing',
    );
    act(() => link.click());
    expect(
      document.body.querySelector('.Section__titleText')?.textContent,
    ).toBe('/Medical/Conditions/');
    expect(folderTarget('A/B/')).toBe('A/B');
    expect(folderTarget('a/b')).toBeNull();
  });

  it('shows a folder that has a README but no files yet', () => {
    const tree = buildTree(index, ['Medical/Empty shelf']);
    const shelf = tree.children.get('Medical')?.children.get('Empty shelf');
    expect(shelf?.count).toBe(0);
    expect(tree.count).toBe(index.length);
  });

  it('counts articles per section', () => {
    const tree = buildTree(index);
    expect(tree.count).toBe(index.length);
    const medical = tree.children.get('Medical');
    expect(medical?.count).toBe(
      index.filter((row) => row[2].startsWith('Medical')).length,
    );
  });

  it('ranks title matches first and reads markup out of snippets', () => {
    const results = searchIndex(index, 'bleed');
    expect(results[0][1].toLowerCase()).toContain('bleed');
    const titles = new Map(
      index.map((row) => [row[0], row[1]] as [string, string]),
    );
    expect(
      plainText('See [[med/cond/concussion]] and [[x|that]]', titles),
    ).toBe('See Concussion and that');
  });

  it('maps tones to callouts and paths to departments', () => {
    expect(calloutOf('good').kind).toBe('tip');
    expect(calloutOf('bad').kind).toBe('danger');
    expect(calloutOf('average').kind).toBe('warning');
    expect(calloutOf(null).kind).toBe('info');
  });
});

it('distinguishes strength from harm and preserves ungraded notes', () => {
  expect(wikiTone('strong', 'good')).toBe('good');
  expect(wikiTone('moderate', 'good')).toBe('average');
  expect(wikiTone('mild', 'good')).toBe('grey');
  expect(wikiTone('strong', 'bad')).toBe('bad');
  expect(wikiTone('moderate aggravation', 'bad')).toBe('average');
  expect(wikiTone('High')).toBe('bad');
  expect(wikiTone('above 10u', 'bad')).toBe('bad');
});

it('keeps specific treatments visible and every grouped link in order', () => {
  const drinks = Array.from({length: 10}, (_, n) => ({id: String(n), name: String(n), note: 'mild'}));
  const categories = new Map(drinks.map(({id}) => [id, 'Assorted drinks'] as const));
  const medicine = {id: 'med', name: 'Medicine'};
  const result = groupWikiLinks([...drinks, medicine], categories);
  expect(result.singles).toEqual([medicine]);
  expect(result.groups.get('Assorted drinks')).toEqual(drinks);
  expect(groupWikiLinks(drinks.slice(0, 4), categories).groups.size).toBe(0);
});

it('renders one disclosure for drinks from both reagent folders', () => {
  const items = Array.from({ length: 10 }, (_, n) => ({
    id: 'chem/' + n,
    name: 'Drink ' + n,
    note: 'moderate',
    tone: 'good',
  }));
  const rows = items.map(({ id, name }, n) => [
    id,
    name,
    n % 2 ? 'Reagents/Alcoholic drinks' : 'Reagents/Drinks',
    '',
  ]);
  store.set(gameDataAtom, {
    ...fixture,
    index: [...fixture.index, ...rows],
    article: {
      ...fixture.article,
      blocks: [{ k: 'links', t: 'Treatment', items }],
    },
  });
  act(() => render(<StationWiki />));
  const group = document.querySelector('.StationWiki__rowItems details');
  expect(group?.querySelector('summary')?.textContent).toBe('Assorted drinks (10)');
  expect(group?.hasAttribute('open')).toBe(false);
  expect(group?.querySelectorAll('button.StationWiki__chip--average').length).toBe(10);
});
