// The RawEditor toolbar for the paper pen's markup: each button writes the pencode tags the pen understands.
import { type RawTool, rawops } from 'tgui/components/RawEditor';

const pair = (tag: string) => (s: rawops.Sel) =>
  rawops.wrap(s, `[${tag}]`, `[/${tag}]`);
const line = (md: string) => (s: rawops.Sel) => rawops.block(s, md);

export const PENCODE_TOOLS: readonly RawTool[] = [
  {
    key: 'b',
    label: <b>B</b>,
    title: 'Bold (Ctrl+B)',
    shortcut: 'b',
    run: pair('b'),
  },
  {
    key: 'i',
    label: <i>I</i>,
    title: 'Italic (Ctrl+I)',
    shortcut: 'i',
    run: pair('i'),
  },
  {
    key: 'u',
    label: <u>U</u>,
    title: 'Underline (Ctrl+U)',
    shortcut: 'u',
    run: pair('u'),
  },
  'sep',
  { key: 'h1', label: 'H1', title: 'Large heading', run: pair('h1') },
  { key: 'h2', label: 'H2', title: 'Heading', run: pair('h2') },
  { key: 'large', label: 'big', title: 'Large text', run: pair('large') },
  { key: 'small', label: 'small', title: 'Small text', run: pair('small') },
  { key: 'center', label: 'center', title: 'Centre', run: pair('center') },
  'sep',
  {
    key: 'list',
    label: 'list',
    title: 'Bulleted list',
    run: (s) => rawops.block(s, '[list]\n[*] \n[/list]', 11),
  },
  {
    key: 'table',
    label: 'table',
    title: 'Table',
    run: (s) =>
      rawops.block(s, '[table]\n[row][cell] [cell] \n[/table]', 15),
  },
  { key: 'hr', label: 'rule', title: 'Horizontal rule', run: line('[hr]') },
  'sep',
  {
    key: 'field',
    label: 'field',
    title: 'A blank to fill in',
    run: (s) => rawops.insert(s, '[field]'),
  },
  {
    key: 'sign',
    label: 'sign',
    title: 'Your signature',
    run: (s) => rawops.insert(s, '[sign]'),
  },
];
