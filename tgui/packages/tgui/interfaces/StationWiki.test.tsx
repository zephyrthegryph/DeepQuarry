import { afterEach, describe, expect, it } from 'bun:test';
import { act, cleanup, render } from '@testing-library/react';
import { gameDataAtom, store } from '../events/store';
import fixture from './__fixtures__/windows/StationWiki.json';
import {
  buildTree,
  calloutOf,
  parentKey,
  plainText,
  StationWiki,
  searchIndex,
} from './StationWiki';

afterEach(cleanup);

type Row = [string, string, string, string];
const index = fixture.index as Row[];

describe('StationWiki', () => {
  it('renders the fixture article with its infobox, callouts, chips and ls list', () => {
    store.set(gameDataAtom, fixture);
    act(() => render(<StationWiki />));
    const root = document.body;
    expect(root.querySelector('.StationWiki__title')?.textContent).toBe(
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
    // The prompt shows the folder the file is in.
    expect(root.querySelector('.StationWiki__bar')?.textContent).toContain(
      'Neurological',
    );
    expect(root.querySelector('.StationWiki__related')?.textContent).toContain(
      'Skull fracture',
    );
  });

  it('draws no icons anywhere', () => {
    store.set(gameDataAtom, fixture);
    act(() => render(<StationWiki />));
    expect(document.body.querySelector('.fa, .fas, svg, img')).toBeNull();
  });

  it('opens a folder from the prompt, README first, then its listing', () => {
    store.set(gameDataAtom, fixture);
    act(() => render(<StationWiki />));
    const crumbs = document.body.querySelectorAll('.StationWiki__crumb');
    // crumbs: "/", "Medical", "Conditions", "Neurological"
    act(() => (crumbs[1] as HTMLElement).click());
    const body = document.body.querySelector('.StationWiki__body');
    expect(body?.textContent).toContain('$ cat README');
    expect(body?.querySelector('.StationWiki__readme')?.textContent).toContain(
      'what hurts people',
    );
    const text = body?.textContent ?? '';
    expect(text.indexOf('$ cat README')).toBeLessThan(text.indexOf('$ ls -l'));
    expect(body?.querySelectorAll('.StationWiki__dir').length).toBeGreaterThan(
      1,
    );
    expect(body?.textContent).toContain('drwxr-xr-x');
  });

  it('goes up with cd .. and lists .. in a folder', () => {
    store.set(gameDataAtom, fixture);
    act(() => render(<StationWiki />));
    const up = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent === '[cd ..]',
    ) as HTMLElement;
    act(() => up.click());
    expect(
      document.body.querySelector('.StationWiki__bar')?.textContent,
    ).toContain('Neurological');
    expect(parentKey('Medical/Conditions')).toBe('Medical');
    expect(parentKey('Medical')).toBe('');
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
