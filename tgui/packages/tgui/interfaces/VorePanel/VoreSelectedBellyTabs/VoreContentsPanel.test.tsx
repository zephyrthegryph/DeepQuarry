import { afterEach, expect, it } from 'bun:test';
import { cleanup, render } from '@testing-library/react';
import { VoreActContext } from '../VorePanelElements/voreAct';
import { VoreContentsPanel } from './VoreContentsPanel';

afterEach(cleanup);

it('displays an arriving portrait without loading null or showing fallback text', () => {
  const panel = (icon: string | null) => (
    <VoreActContext.Provider value={() => {}}>
      <VoreContentsPanel
        show_pictures
        icon_overflow={false}
        contents={[
          {
            ref: 1,
            name: 'Corgi',
            absorbed: false,
            outside: false,
            stat: 0,
            our_type: 'mob',
            icon,
          },
        ]}
      />
    </VoreActContext.Provider>
  );
  const { container, rerender } = render(panel(null));
  const image = () => container.querySelector('img');
  expect(image()?.alt).toBe('');
  expect(image()?.src).not.toContain('base64,null');
  rerender(panel('iVBORw0K'));
  expect(image()?.src).toBe('data:image/png;base64,iVBORw0K');
});
