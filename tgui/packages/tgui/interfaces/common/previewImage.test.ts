import { expect, test } from 'bun:test';
import { previewImage } from './previewImage';

test('composes bottom-origin layers at the requested preview size', () => {
  const result = previewImage('2,1,layers:[32,32,[[2,3,5,7,"YQ=="]]]');
  const svg = atob(result.split(',')[1]);
  expect(svg).toContain('width="64" height="32"');
  expect(svg).toContain('x="2" y="22"');
  expect(previewImage('YQ==')).toBe('data:image/png;base64,YQ==');
  expect(previewImage('1,1,layers:[32,32,[[0,0,32,32,"<svg>"]]]')).toBe('');
});

test('partial or out-of-bounds recipes fail closed without breaking the page', () => {
  for (const recipe of [
    '[',
    'null',
    '[32,32,[null]]',
    '[32,32,[[1,0,32,32,"YQ=="]]]',
    '[0,1,[]]',
  ]) {
    expect(previewImage('1,1,layers:' + recipe)).toBe('');
  }
});
