// The title bar's status eye shows the window's UI state; an out-of-world window (hideStatus) and a framed page have none.
import { afterEach, describe, expect, it } from 'bun:test';
import { cleanup, render } from '@testing-library/react';
import { UI_INTERACTIVE } from 'tgui-core/constants';
import { TitleBar } from './TitleBar';

afterEach(cleanup);

const icon = (container: HTMLElement) =>
  container.querySelector('.TitleBar__statusIcon');

describe('TitleBar status icon', () => {
  it('shows the eye for a window with a UI state', () => {
    const { container } = render(
      <TitleBar title="Machine" status={UI_INTERACTIVE} />,
    );
    expect(icon(container)).not.toBeNull();
  });

  it('shows no icon for an out-of-world window', () => {
    const { container } = render(
      <TitleBar title="Menu" status={UI_INTERACTIVE} hideStatus />,
    );
    expect(icon(container)).toBeNull();
    expect(container.querySelector('.TitleBar--noStatus')).not.toBeNull();
  });

  it('shows no icon for a framed page', () => {
    const { container } = render(
      <TitleBar title="Chat" status={UI_INTERACTIVE} framed />,
    );
    expect(icon(container)).toBeNull();
  });
});
