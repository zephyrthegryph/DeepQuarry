import { afterEach, describe, expect, it, mock } from 'bun:test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';

const sent: [string, Record<string, unknown> | undefined][] = [];
mock.module('../../../../events/act', () => ({
  sendAct: (action: string, payload?: Record<string, unknown>) =>
    sent.push([action, payload]),
}));

const { VoreBelliesEditor } = await import('./VoreBelliesEditor');

afterEach(() => {
  cleanup();
  sent.length = 0;
});

/// The tab's payload as the server sends it (the window preset the render preview uses).
const fixture = JSON.parse(
  readFileSync(
    resolve(
      import.meta.dir,
      '../../../__fixtures__/windows/PreferencesMenu.bellies.json',
    ),
    'utf8',
  ),
);
const data = fixture.editor_data.vore_bellies;
const staticData = fixture.editor_static_patch.vore_bellies;

describe('the Bellies tab of character setup', () => {
  it('shows the belly list and the selected belly in the tab itself', () => {
    render(<VoreBelliesEditor data={data} staticData={staticData} />);
    expect(screen.getByText('My Bellies')).toBeDefined();
    expect(screen.getAllByText(/Gullet/).length).toBeGreaterThan(0);
    expect(screen.getByText(/Crop/)).toBeDefined();
    // No note above the panel: the tab is the panel.
    expect(screen.queryByText(/saved to the slot/)).toBeNull();
  });

  it('shows the setup tabs only, with no save or discard', () => {
    render(<VoreBelliesEditor data={data} staticData={staticData} />);
    expect(screen.getByText('Soulcatcher')).toBeDefined();
    expect(screen.queryByText('General')).toBeNull();
    expect(screen.queryByText('Inside')).toBeNull();
    expect(screen.queryByText(/Save Prefs/)).toBeNull();
    expect(screen.queryByText(/Discard/)).toBeNull();
  });

  it("sends the panel's own action through the creator's window", () => {
    render(<VoreBelliesEditor data={data} staticData={staticData} />);
    fireEvent.click(screen.getByText(/Crop/));
    expect(sent.length).toBe(1);
    expect(sent[0][0]).toBe('editor_action');
    expect(sent[0][1]).toMatchObject({
      editor: 'vore_bellies',
      action: 'bellypick',
    });
  });

  it('says so when the slot has no vore save', () => {
    render(
      <VoreBelliesEditor data={{ slot: 1, in_round: false, panel: null }} />,
    );
    expect(screen.getByText('No vore save.')).toBeDefined();
  });
});
