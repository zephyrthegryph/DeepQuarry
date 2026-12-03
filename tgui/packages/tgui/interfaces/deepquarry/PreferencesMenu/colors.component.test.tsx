import { afterEach, describe, expect, it } from 'bun:test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { ColorField, ColorToolsContext, slotColors } from './colors';

afterEach(cleanup);

const slots = slotColors({
  palette_primary: '#111111',
  palette_secondary: '#222222',
  palette_tertiary: '#333333',
  palette_extra1: '#444444',
  palette_extra2: '#555555',
});

const wrap = (node: React.ReactNode) => (
  <ColorToolsContext.Provider value={{ slots, links: {} }}>
    {node}
  </ColorToolsContext.Provider>
);

const open = () => fireEvent.click(document.querySelector('.dq-swatch')!);

describe('ColorField popup', () => {
  it('lists the five slots and Custom, and choosing a slot links the field', () => {
    const linked: string[] = [];
    render(
      wrap(
        <ColorField
          color="#999999"
          onPick={() => {}}
          onLink={(s) => linked.push(s)}
        />,
      ),
    );
    open();
    expect(document.querySelectorAll('.dq-slot-choice').length).toBe(5);
    expect(screen.getByText('Custom')).toBeTruthy();
    fireEvent.click(screen.getByText('Secondary'));
    expect(linked).toEqual(['secondary']);
  });

  it('copies the slot colour when the field cannot link', () => {
    const picked: string[] = [];
    render(wrap(<ColorField color="#999999" onPick={(h) => picked.push(h)} />));
    open();
    fireEvent.click(screen.getByText('Tertiary (eyes)'));
    expect(picked).toEqual(['#333333']);
  });

  it('Custom opens a colour picker whose Apply sets a free colour', () => {
    const picked: string[] = [];
    render(
      wrap(
        <ColorField
          color="#999999"
          onPick={(h) => picked.push(h)}
          onLink={() => {}}
        />,
      ),
    );
    open();
    fireEvent.click(screen.getByText('Custom'));
    fireEvent.click(screen.getByText('Apply'));
    expect(picked).toEqual(['#999999']);
  });

  it('a palette slot opens the picker alone and its colour is editable', () => {
    const picked: string[] = [];
    render(
      wrap(
        <ColorField ownsColor color="#111111" onPick={(h) => picked.push(h)} />,
      ),
    );
    open();
    expect(document.querySelectorAll('.dq-slot-choice').length).toBe(0);
    fireEvent.click(screen.getByText('Apply'));
    expect(picked).toEqual(['#111111']);
  });
});
