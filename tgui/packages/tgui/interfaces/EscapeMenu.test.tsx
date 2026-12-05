// The escape menu lays out the sections the server sends: Resume first, each section's buttons, Disconnect last. Each button reports its
// own id (the DM op "open" looks it up in GLOB.escape_menu_targets).
import { afterEach, describe, expect, it } from 'bun:test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import fixture from './__fixtures__/windows/EscapeMenu.json';
import { EscapeMenuContent } from './EscapeMenu';

afterEach(cleanup);

function renderMenu() {
  const opened: string[] = [];
  const calls: string[] = [];
  const { container } = render(
    <EscapeMenuContent
      sections={fixture.sections}
      onOpen={(id) => opened.push(id)}
      onResume={() => calls.push('resume')}
      onDisconnect={() => calls.push('disconnect')}
    />,
  );
  return { opened, calls, container };
}

describe('EscapeMenu', () => {
  it('renders every button the server sends as one plain list: no headings, no helper text', () => {
    const { container } = renderMenu();
    expect(container.querySelector('.Section')).toBeNull();
    for (const section of fixture.sections) {
      expect(screen.queryByText(section.name)).toBeNull();
      for (const button of section.buttons) {
        expect(screen.getByText(button.label)).toBeTruthy();
      }
    }
    expect(screen.getByText('Resume')).toBeTruthy();
    expect(screen.getByText('Disconnect')).toBeTruthy();
  });

  it('each button sends its own id', () => {
    const { opened } = renderMenu();
    const ids: string[] = [];
    for (const section of fixture.sections) {
      for (const button of section.buttons) {
        fireEvent.click(screen.getByText(button.label));
        ids.push(button.id);
      }
    }
    expect(opened).toEqual(ids);
  });

  it('Resume and Disconnect have their own actions', () => {
    const { calls, opened } = renderMenu();
    fireEvent.click(screen.getByText('Resume'));
    fireEvent.click(screen.getByText('Disconnect'));
    expect(calls).toEqual(['resume', 'disconnect']);
    expect(opened).toEqual([]);
  });

  it('holds navigation and the way out only: no setting or tool the Game options window or the side panel already has; Ghost and OOC Escape sit last, just above Disconnect', () => {
    const labels = fixture.sections.flatMap((s) => s.buttons.map((b) => b.label));
    expect(labels).toEqual([
      'Game options',
      'Character setup',
      'Hotkeys',
      'Wiki',
      'Admin help',
      'Ghost',
      'OOC Escape',
    ]);
  });

  it('every button lays out the same: full width, an icon in one fixed slot, then the label left-aligned', () => {
    const { container } = renderMenu();
    const buttons = container.querySelectorAll('.Button');
    expect(buttons.length).toBe(
      fixture.sections.reduce((n, s) => n + s.buttons.length, 0) + 2,
    );
    for (const button of buttons) {
      expect(button.classList.contains('Button--fluid')).toBe(true);
      expect(button.classList.contains('EscapeMenu__button')).toBe(true);
      // The library's own icon is not used: it would sit inline at the glyph's width.
      expect(button.classList.contains('Button--hasIcon')).toBe(false);
      expect((button as HTMLElement).style.textAlign).toBe('left');
      const content = button.querySelector('.Button__content') as HTMLElement;
      expect(content.children.length).toBe(2);
      const [slot, label] = Array.from(content.children);
      expect(slot.className).toBe('EscapeMenu__icon');
      expect(slot.querySelectorAll('.Icon').length).toBe(1);
      expect(slot.textContent).toBe('');
      expect(label.className).toBe('EscapeMenu__label');
      expect(label.textContent?.length).toBeGreaterThan(0);
    }
  });
});
