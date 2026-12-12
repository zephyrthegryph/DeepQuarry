import { afterEach, beforeEach, describe, expect, it, jest } from 'bun:test';
import { createStatHost } from './host';

function mount(snapshot?: string[]) {
  const sent: [string, unknown][] = [];
  const host = createStatHost((type, payload) => {
    sent.push([type, payload]);
  }, snapshot);
  const release = host.ready();
  return { host, release, sent };
}

describe('StatPanel startup', () => {
  beforeEach(() => {
    jest.useFakeTimers();
  });

  afterEach(() => {
    jest.useRealTimers();
  });

  it('shows station lines on first render and replaces them with live data', () => {
    const { host, sent } = mount(['Map: Southern Cross', 'Round Time: 1']);
    expect(host.store.state.statusParts).toEqual([
      'Map: Southern Cross',
      'Round Time: 1',
    ]);
    host.receive('update_stat', {
      global_data: ['Round Time: 2'],
      ping_str: 'Ping: 8ms',
      other_str: ['Players: 1'],
    });
    expect(host.store.state.statusParts).toEqual([
      'Ping: 8ms',
      'Round Time: 2',
      'Players: 1',
    ]);
    sent.length = 0;
    jest.advanceTimersByTime(5000);
    expect(sent).toEqual([['Update-Verbs', undefined]]);
  });

  it('recovers a lost Status subscription independently of verb delivery', () => {
    const { host, sent } = mount();
    expect(sent[0]).toEqual(['Set-Tab', { tab: 'Status' }]);
    host.receive('init_verbs', { verblist: [['IC', 'Say']] });
    sent.length = 0;
    jest.advanceTimersByTime(15000);
    expect(sent).toEqual([['Set-Tab', { tab: 'Status' }]]);
    host.receive('update_stat', { global_data: ['Map: Southern Cross'] });
    expect(host.store.state.statusParts).toEqual(['Map: Southern Cross']);
  });

  it('does not force the user back to Status during recovery', () => {
    const { host, sent } = mount(['Map: Southern Cross']);
    host.store.setView('Actions');
    sent.length = 0;
    jest.advanceTimersByTime(5000);
    expect(sent).toEqual([['Update-Verbs', undefined]]);
    expect(host.store.state.currentTab).toBe('Actions');
  });

  it('retires both pending requests when the window closes', () => {
    const { sent, release } = mount();
    release();
    sent.length = 0;
    jest.advanceTimersByTime(5000);
    expect(sent).toEqual([]);
  });
});
