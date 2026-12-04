// A chat message always lands in a category: the type DM set, else what its markup says, else Info; there is no Unsorted category.
import './../column/requireContext.testing';
import { describe, expect, it } from 'bun:test';
import {
  MESSAGE_TYPE_FALLBACK,
  MESSAGE_TYPE_INFO,
  MESSAGE_TYPE_LOCALCHAT,
  MESSAGE_TYPE_RADIO,
  MESSAGE_TYPES,
} from './constants';
import { createMainPage, resolveMessageType } from './model';

function nodeOf(html: string): HTMLElement {
  const node = document.createElement('div');
  node.innerHTML = html;
  return node;
}

describe('message type fallback', () => {
  it('has no Unsorted category', () => {
    expect(MESSAGE_TYPES.some((t) => t.name === 'Unsorted')).toBe(false);
    expect(MESSAGE_TYPES.some((t) => t.type === 'unknown')).toBe(false);
  });

  it('keeps a type DM set', () => {
    expect(resolveMessageType(MESSAGE_TYPE_RADIO, nodeOf('hi'))).toBe(
      MESSAGE_TYPE_RADIO,
    );
  });

  it('sorts an untyped message by its markup', () => {
    expect(
      resolveMessageType(undefined, nodeOf("<span class='say'>hello</span>")),
    ).toBe(MESSAGE_TYPE_LOCALCHAT);
  });

  it('files an untyped, unsortable message under the fallback, and it is shown', () => {
    const type = resolveMessageType(undefined, nodeOf('just some text'));
    expect(type).toBe(MESSAGE_TYPE_FALLBACK);
    expect(type).toBe(MESSAGE_TYPE_INFO);
    expect(createMainPage().acceptedTypes[type]).toBe(true);
  });

  it('files a type the panel does not know (including the old unknown) under the fallback', () => {
    expect(resolveMessageType('unknown', nodeOf('x'))).toBe(
      MESSAGE_TYPE_FALLBACK,
    );
    expect(resolveMessageType('nonsense', nodeOf('x'))).toBe(
      MESSAGE_TYPE_FALLBACK,
    );
    expect(resolveMessageType('internal/ping', nodeOf('x'))).toBe(
      'internal/ping',
    );
  });
});
