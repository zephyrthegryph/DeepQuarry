import { describe, expect, it } from 'bun:test';
import { parseRoute, routeHash } from './route';

describe('wiki hash routes', () => {
  it('reads the home, folders and articles', () => {
    expect(parseRoute('')).toEqual({ kind: 'home' });
    expect(parseRoute('#/')).toEqual({ kind: 'home' });
    expect(parseRoute('#/welcome')).toEqual({ kind: 'article', id: 'welcome' });
    expect(parseRoute('#/med/cond/concussion')).toEqual({
      kind: 'article',
      id: 'med/cond/concussion',
    });
    expect(parseRoute('#/folder/Medical/Treatment%20mechanisms')).toEqual({
      kind: 'folder',
      path: 'Medical/Treatment mechanisms',
    });
  });

  it('writes what it reads', () => {
    for (const hash of [
      '#/',
      '#/welcome',
      '#/med/cond/concussion',
      '#/folder/Medical/Treatment%20mechanisms',
    ]) {
      expect(routeHash(parseRoute(hash))).toBe(hash);
    }
  });
});
