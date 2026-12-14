import { afterEach, describe, expect, it } from 'bun:test';
import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { StatSearch, StatWindow } from './App';
import { StatStore } from './store';

afterEach(cleanup);

describe('status panel search', () => {
  it('clears the focused input and results on navigation but keeps them through data updates', () => {
    const store = new StatStore({ sendMessage: () => {} });
    const panel = render(
      <>
        <StatSearch store={store} />
        <StatWindow store={store} view="Status" />
      </>,
    );
    const input = panel.getByPlaceholderText('Search (/)') as HTMLInputElement;
    input.focus();
    fireEvent.change(input, { target: { value: 'unmatched-text' } });
    expect(panel.queryByText('Nothing matches.')).toBeTruthy();
    act(() => {
      store.receive('update_stat', { global_data: ['Updated status'] });
    });
    expect(input.value).toBe('unmatched-text');
    act(() => store.setView('Actions'));
    expect(input.value).toBe('');
    act(() => store.setView('Status'));
    expect(panel.queryByText('Nothing matches.')).toBeNull();
    expect(panel.queryByText('Updated status')).toBeTruthy();
    fireEvent.change(input, { target: { value: 'other' } });
    act(() => store.receive('show_view', { view: 'Game' }));
    expect(input.value).toBe('');
  });

  it('clears on Server page changes and Inspect switches', () => {
    const store = new StatStore({ sendMessage: () => {} });
    store.receive('add_admin_tabs', 'token');
    store.setView('Server', 'Health');
    store.setQuery('tools');
    store.setView('Server', 'Tools');
    expect(store.state.query).toBe('');
    store.setQuery('inspect');
    store.receive('update_inspect', { switch: true, data: {} });
    expect(store.state.query).toBe('');
    store.setQuery('ongoing');
    store.receive('update_inspect', { switch: false, data: {} });
    expect(store.state.query).toBe('ongoing');
  });
});
