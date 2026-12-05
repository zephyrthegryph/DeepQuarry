// The hardsuit's and the PDA's own windows hold the controls the right-click menu used to offer (the menu removal plan, wave e): a Deploy all
// button in the hardsuit's Hardware section, and the PDA settings' pen and reset buttons. Each button sends the window action its DM op answers.
import { afterEach, describe, expect, it } from 'bun:test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { Provider } from 'jotai';
import type { ReactNode } from 'react';
import {
  applyEmbeddedMessage,
  createEmbeddedBackend,
  EmbeddedContext,
} from '../embedded';
import { PDASettings } from './Pda/PdaSettings';
import { RIGSuitHardware } from './RIGSuit/RIGSuitHardware';

afterEach(cleanup);

/** Renders `node` as a window with `data`, returning the actions its buttons send. */
function renderWindow(node: ReactNode, data: Record<string, unknown>) {
  const sent: string[] = [];
  const backend = createEmbeddedBackend('w-test', (type) => sent.push(type));
  applyEmbeddedMessage(backend, 'update', { data });
  render(
    <Provider store={backend.store}>
      <EmbeddedContext.Provider value={backend}>{node}</EmbeddedContext.Provider>
    </Provider>,
  );
  return sent;
}

describe('window buttons that replace menu entries', () => {
  it('the hardsuit window deploys the whole suit', () => {
    const sent = renderWindow(<RIGSuitHardware />, {
      sealing: 0,
      helmet: 'helmet',
      chest: 'chestpiece',
      gauntlets: 'gauntlets',
      boots: 'boots',
    });
    fireEvent.click(screen.getByText('Deploy all'));
    expect(sent).toContain('act/deploy_suit');
  });

  it('the PDA settings remove the pen and reset the PDA', () => {
    const sent = renderWindow(<PDASettings />, {
      pen: true,
      touch_silent: false,
    });
    fireEvent.click(screen.getByText('Remove pen'));
    fireEvent.click(screen.getByText('Reset PDA'));
    expect(sent).toContain('act/RemovePen');
    expect(sent).toContain('act/ResetPda');
  });

  it('the pen button shows only while a pen is slotted', () => {
    renderWindow(<PDASettings />, { pen: false, touch_silent: false });
    expect(screen.queryByText('Remove pen')).toBeNull();
  });
});
