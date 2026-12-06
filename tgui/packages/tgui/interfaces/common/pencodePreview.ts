// The paper pen's markup (pencode) drawn as the paper will show it, for the raw editor's preview. The tags are the ones
// pencode_to_html() (code/content/paperwork/paper.dm) turns into HTML; the text is HTML-encoded first, as the server does,
// so typed markup stays text. Output goes to HtmlRenderer, which only draws its allow-list of tags.

const TAGS: readonly [string, string][] = [
  ['[center]', '<center>'],
  ['[/center]', '</center>'],
  ['[br]', '<br>'],
  ['[b]', '<b>'],
  ['[/b]', '</b>'],
  ['[i]', '<i>'],
  ['[/i]', '</i>'],
  ['[u]', '<u>'],
  ['[/u]', '</u>'],
  ['[large]', '<font size="4">'],
  ['[/large]', '</font>'],
  ['[small]', '<font size="1">'],
  ['[/small]', '</font>'],
  ['[h1]', '<h1>'],
  ['[/h1]', '</h1>'],
  ['[h2]', '<h2>'],
  ['[/h2]', '</h2>'],
  ['[h3]', '<h3>'],
  ['[/h3]', '</h3>'],
  ['[tab]', '&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;'],
  ['[*]', '<li>'],
  ['[hr]', '<hr>'],
  ['[list]', '<ul>'],
  ['[/list]', '</ul>'],
  ['[table]', '<table border="1" cellspacing="0" cellpadding="3">'],
  ['[/table]', '</td></tr></table>'],
  ['[grid]', '<table>'],
  ['[/grid]', '</td></tr></table>'],
  ['[row]', '</td><tr>'],
  ['[/row]', ''],
  ['[cell]', '<td>'],
  ['[/cell]', ''],
  ['[field]', '<span class="paper_field"></span>'],
  ['[sign]', '<i>(your signature)</i>'],
  ['[time]', '<i>(time)</i>'],
  ['[date]', '<i>(date)</i>'],
  ['[station]', '<i>(station)</i>'],
];

const encode = (t: string) =>
  t
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&#34;');

export function pencodePreview(text: string): string {
  let t = encode(text).replace(/\r\n?/g, '\n');
  for (const [from, to] of TAGS) {
    t = t.split(from).join(to);
  }
  return t.replace(/\n/g, '<br>');
}
