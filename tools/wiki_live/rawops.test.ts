import { describe, expect, it } from 'bun:test';
import * as ops from './rawops';

const at = (text: string, start: number, end = start) => ({ text, start, end });

describe('raw editor operations', () => {
  it('wraps the selection and takes the wrapping off again', () => {
    const r = ops.wrap(at('a word b', 2, 6), '**');
    expect(r.text).toBe('a **word** b');
    expect(ops.wrap(r, '**').text).toBe('a word b');
    expect(ops.wrap(at('x', 1), '*')).toEqual({
      text: 'x**',
      start: 2,
      end: 2,
    });
  });
  it('sets and clears a heading, bullets and numbers on every selected line', () => {
    expect(ops.heading(at('title', 2)).text).toBe('## title');
    expect(ops.heading(at('## title', 3)).text).toBe('title');
    expect(ops.bullet(at('a\nb', 0, 3)).text).toBe('- a\n- b');
    expect(ops.numbered(at('a\nb', 0, 3)).text).toBe('1. a\n2. b');
    expect(ops.bullet(at('1. a', 0)).text).toBe('- a');
    expect(ops.note(at('x', 0), 'tip').text).toBe('> [!tip] x');
    expect(ops.note(at('x', 0)).text).toBe('> x');
  });
  it('inserts blocks on their own lines', () => {
    expect(ops.rule(at('one', 1)).text).toBe('one\n\n---');
    expect(ops.table(at('', 0)).text).toBe(ops.TABLE);
    expect(ops.facts(at('a\n\nb', 0)).text).toBe('a\n\n: Label | \n\nb');
  });
  it('Enter continues a list or note and ends it on an empty item', () => {
    expect(ops.enter(at('- one', 5))?.text).toBe('- one\n- ');
    expect(ops.enter(at('1. one', 6))?.text).toBe('1. one\n2. ');
    expect(ops.enter(at('> [!tip] note', 13))?.text).toBe('> [!tip] note\n> ');
    expect(ops.enter(at('- one\n- ', 8))?.text).toBe('- one\n');
    expect(ops.enter(at('plain', 5))).toBeNull();
  });
  it('Tab is two spaces', () => {
    expect(ops.tab(at('ab', 1)).text).toBe('a  b');
  });
  it('writes a link in place of the selection or after a typed [[', () => {
    expect(ops.link(at('see x', 4, 5), 'p/q', 'Title', false).text).toBe(
      'see [[p/q|x]]',
    );
    expect(ops.link(at('see ', 4), 'p/q', 'Title', false).text).toBe(
      'see [[p/q|Title]]',
    );
    expect(ops.link(at('see [[', 6), 'p/q', 'Title', true).text).toBe(
      'see [[p/q|Title]]',
    );
    expect(ops.openerAt('see [[', 6)).toBe(6);
    expect(ops.openerAt('see [', 5)).toBe(-1);
  });
});
