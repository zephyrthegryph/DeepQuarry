// A chat message always lands in a category: the type DM set, else what its markup says, else Info; there is no Unsorted category.
import './../column/requireContext.testing';
import { describe, expect, it } from 'bun:test';
import {
  MESSAGE_TYPE_ADMINLOG,
  MESSAGE_TYPE_ATTACKLOG,
  MESSAGE_TYPE_COMBAT,
  MESSAGE_TYPE_DEADCHAT,
  MESSAGE_TYPE_DEBUG,
  MESSAGE_TYPE_ENT_RADIO,
  MESSAGE_TYPE_FALLBACK,
  MESSAGE_TYPE_HIVEMIND,
  MESSAGE_TYPE_INFO,
  MESSAGE_TYPE_LOCALCHAT,
  MESSAGE_TYPE_LOOC,
  MESSAGE_TYPE_NIF,
  MESSAGE_TYPE_OOC,
  MESSAGE_TYPE_PRAYER,
  MESSAGE_TYPE_ADMINPM,
  MESSAGE_TYPE_MENTORPM,
  MESSAGE_TYPE_RADIO,
  MESSAGE_TYPE_SYSTEM,
  MESSAGE_TYPE_VORE,
  MESSAGE_TYPE_WARNING,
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

// One representative markup per category, the way DM writes it.
const CLASS_CASES: [string, string, string][] = [
  ['say', "<span class='game say'><span class='name'>A</span> says</span>", MESSAGE_TYPE_LOCALCHAT],
  ['emote', "<span class='emote'><b>A</b> waves</span>", MESSAGE_TYPE_LOCALCHAT],
  ['radio channel', "<span class='comradio'><span class='name'>A</span></span>", MESSAGE_TYPE_RADIO],
  ['broadcast radio', "<span class='bdcmradio'><span class='name'>A</span></span>", MESSAGE_TYPE_RADIO],
  ['entertainment radio', "<span class='entradio'>x</span>", MESSAGE_TYPE_ENT_RADIO],
  ['hivemind', "<span class='hivemind'>x</span>", MESSAGE_TYPE_HIVEMIND],
  ['changeling chat', "<span class='changeling'>x</span>", MESSAGE_TYPE_HIVEMIND],
  ['alien flavour is not radio', "<span class='alien'>It gesticulates.</span>", MESSAGE_TYPE_INFO],
  ['alert is a warning, not radio', "<span class='alert'>ALERT</span>", MESSAGE_TYPE_WARNING],
  ['deadchat', "<span class='deadsay'>x</span>", MESSAGE_TYPE_DEADCHAT],
  ['ooc', "<span class='ooc'><span class='message'>x</span></span>", MESSAGE_TYPE_OOC],
  ['looc', "<span class='looc'>x</span>", MESSAGE_TYPE_LOOC],
  ['admin pm', "<span class='pm notice'>x</span>", MESSAGE_TYPE_ADMINPM],
  ['mentor pm', "<span class='mentor notice'>x</span>", MESSAGE_TYPE_MENTORPM],
  ['combat', "<span class='danger'>A hits B</span>", MESSAGE_TYPE_COMBAT],
  ['vore', "<span class='vnotice'>x</span>", MESSAGE_TYPE_VORE],
  ['nif', "<span class='filter_nif'>x</span>", MESSAGE_TYPE_NIF],
  ['info', "<span class='notice'>x</span>", MESSAGE_TYPE_INFO],
  ['warning', "<span class='warning'>x</span>", MESSAGE_TYPE_WARNING],
  ['ooc announcement', "<div class='ooc_alert'><span class='major_announcement_title'>x</span></div>", MESSAGE_TYPE_SYSTEM],
  ['interface', "<span class='interface'>x</span>", MESSAGE_TYPE_SYSTEM],
  ['admin log', "<span class='filter_adminlog'><span class='log_message'>x</span></span>", MESSAGE_TYPE_ADMINLOG],
  ['attack log', "<span class='filter_attacklog'><span class='log_message'>x</span></span>", MESSAGE_TYPE_ATTACKLOG],
  ['prayer', "<span class='filter_pray'>x</span>", MESSAGE_TYPE_PRAYER],
  ['debug log', "<span class='filter_debuglogs'>x</span>", MESSAGE_TYPE_DEBUG],
  ['debug level', "<span class='debug_error'>x</span>", MESSAGE_TYPE_DEBUG],
  ['bare colour', "<span class='red'>x</span>", MESSAGE_TYPE_INFO],
];

describe('span class sorting', () => {
  for (const [name, html, expected] of CLASS_CASES) {
    it(`sorts ${name}`, () => {
      expect(resolveMessageType(undefined, nodeOf(html))).toBe(expected);
    });
  }
});
