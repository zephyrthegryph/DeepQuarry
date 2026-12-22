import { afterEach, expect, it } from 'bun:test';
import { cleanup, render, screen } from '@testing-library/react';
import { OrgansEditor } from './OrgansEditor';

afterEach(cleanup);

it('offers amputation only on removable parts and keeps cybernetics available', () => {
  render(
    <OrgansEditor
      data={{
        robotic_body: false,
        body_color: null,
        body_link: '',
        external_order: ['head', 'torso', 'l_arm'],
        external_labels: { head: 'Head', torso: 'Torso', l_arm: 'Left arm' },
        externals: {},
        internal_order: [],
        internal_labels: {},
        internals: {},
      }}
    />,
  );
  expect(screen.getAllByText('Cybernetic')).toHaveLength(3);
  expect(screen.getAllByText('Normal')).toHaveLength(3);
  expect(screen.getAllByText('Amputated')).toHaveLength(1);
  expect(screen.getByText('Left arm').parentElement?.textContent).toContain(
    'Amputated',
  );
});
