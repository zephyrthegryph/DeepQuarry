import { describe, expect, it } from 'bun:test';
import { pencodePreview } from './pencodePreview';

describe('pencodePreview', () => {
  it('turns pencode tags into the HTML the server writes', () => {
    expect(pencodePreview('[b]Hi[/b] [i]x[/i] [u]y[/u]')).toBe(
      '<b>Hi</b> <i>x</i> <u>y</u>',
    );
    expect(pencodePreview('[h1]T[/h1]\nnext')).toBe('<h1>T</h1><br>next');
    expect(pencodePreview('a [field] b')).toContain('paper_field');
  });
  it('encodes typed HTML so it stays text', () => {
    expect(pencodePreview('<i>x</i> & "q"')).toBe(
      '&lt;i&gt;x&lt;/i&gt; &amp; &#34;q&#34;',
    );
  });
});
