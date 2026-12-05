/**
 * RichEditor: the one text editor of the game's windows, in two tiers of one markup language.
 *
 *   basic     inline formatting only (bold, italic, underline, and strike where the dialect has it). Meant for every text input:
 *             chat, prompts, names, notes. Its default dialect is the chat's own (+bold+, |italic|, _underline_: what
 *             encode_html_emphasis() renders today), so what it writes is accepted by the existing say/emote path unchanged.
 *   advanced  everything in basic, plus headings, bulleted and numbered lists, callouts, tables, fact tables, a rule and wiki links
 *             (the wiki's markup: wiki.dm's header). Meant for the wiki and paperwork.
 *
 * It is controlled: `value` is a markup string (never HTML) and `onChange` receives the new markup. The props follow tgui-core's Input
 * (value, onChange, onEnter, onEscape, onBlur, placeholder, maxLength, autoFocus, disabled, fluid), so a window can swap one for the other.
 *
 * The editing view is a contenteditable (dom.ts); what leaves it is read back from the DOM by tags the editor itself understands, so pasted
 * HTML never reaches the markup. A block that was not edited is written back exactly as it was read.
 */

import {
  type ReactNode,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { Button, Input, TextArea } from 'tgui-core/components';
import { classes } from 'tgui-core/react';
import { parseDoc, serializeDoc, type Tone, tableCells } from './blocks';
import {
  applyBlockOp,
  applyTableOp,
  type BlockOp,
  type EditMode,
  hasLiteralMarkup,
  readDoc,
  readMarkup,
  relink,
  renderDoc,
  renderMarkup,
  type TableOp,
  tablePosition,
} from './dom';
import {
  chatDialect,
  type Dialect,
  dialectFormats,
  type Fmt,
  linkText,
  WIKI_DIALECT,
} from './inline';
import { type LinkRow, searchLinks } from './links';
import { inlineRule, markdownToWiki, SHORTCUTS, typedBlock } from './markdown';

export type RichEditorProps = {
  /** The markup. */
  value: string;
  onChange?: (value: string) => void;
  /** basic: inline formatting. advanced: blocks, tables, links. */
  tier?: 'basic' | 'advanced';
  /** Several lines (Enter makes a line or a paragraph). Default: the advanced tier. Single-line: Enter calls onEnter. */
  multiline?: boolean;
  /** Enter in a single-line editor (and Ctrl+Enter in a multi-line one). */
  onEnter?: (value: string) => void;
  /** The same as onEnter. */
  onSubmit?: (value: string) => void;
  onEscape?: (value: string) => void;
  onBlur?: (value: string) => void;
  placeholder?: string;
  maxLength?: number;
  autoFocus?: boolean;
  disabled?: boolean;
  /** Fill the parent's width. */
  fluid?: boolean;
  /** The inline dialect: the chat's markers (default of the basic tier) or the wiki's (advanced). */
  dialect?: 'chat' | 'wiki';
  /** The chat's marker table from the server (GLOB.speech_toppings: delimiter -> tag); the say box's own until it arrives. */
  markers?: Record<string, string>;
  /** The wiki's index rows: the link picker searches it and links show their targets' titles. Without it a link is typed as an id. */
  links?: readonly LinkRow[];
  /** Show the toolbar. Default: on for the advanced tier and for multi-line editors, off for a single line. */
  toolbar?: boolean;
  /** The editing area's height (CSS), or its minimum when the content is taller. */
  height?: string | number;
  minHeight?: string | number;
  maxHeight?: string | number;
  className?: string;
  /** Extra toolbar buttons, before the source toggle. */
  toolbarExtras?: ReactNode;
};

type Active = {
  fmt: Fmt[];
  block: string | null;
  tone: Tone | null;
  table: boolean;
};

const NO_ACTIVE: Active = { fmt: [], block: null, tone: null, table: false };

/** execCommand's name for italic (spelled apart: the icon-subset check reads a lone quoted word as an icon). */
const ITALIC = `${'ital'}ic`;
const FMT_COMMAND: Record<Fmt, string> = {
  b: 'bold',
  i: ITALIC,
  u: 'underline',
  s: 'strikeThrough',
};
/** The game's icon font has no italic glyph: that button is a letter. */
const FMT_ICON: Record<Fmt, string | undefined> = {
  b: 'bold',
  i: undefined,
  u: 'underline',
  s: 'strikethrough',
};
const FMT_NAME: Record<Fmt, string> = {
  b: 'Bold',
  i: 'Italic',
  u: 'Underline',
  s: 'Strikethrough',
};
const FMT_KEY: Record<Fmt, string> = {
  b: 'Ctrl+B',
  i: 'Ctrl+I',
  u: 'Ctrl+U',
  s: 'Ctrl+Shift+X',
};

const TONE_LABELS: Record<Tone, string> = {
  info: 'Info note',
  tip: 'Tip',
  warning: 'Warning',
  danger: 'Danger',
};
const TONE_ICON: Record<Tone, string> = {
  info: 'circle-info',
  tip: 'lightbulb',
  warning: 'triangle-exclamation',
  danger: 'skull-crossbones',
};
const TONE_LIST: Tone[] = ['info', 'tip', 'warning', 'danger'];

const exec = (command: string, value?: string): boolean => {
  try {
    return document.execCommand(command, false, value);
  } catch {
    return false;
  }
};

const queryState = (command: string): boolean => {
  try {
    return document.queryCommandState(command);
  } catch {
    return false;
  }
};

const elementOf = (node: Node | null | undefined): Element | null =>
  !node ? null : node.nodeType === 1 ? (node as Element) : node.parentElement;

/** The index of the editor's top-level child that holds `node`. */
function blockIndexOf(root: HTMLElement, node: Node | null): number | null {
  let n: Node | null = node;
  while (n && n.parentNode !== root) n = n.parentNode;
  return n ? [...root.childNodes].indexOf(n as ChildNode) : null;
}

/** The caret in block `index` (its first cell, its last item, its end); null: the end of the whole editor. */
function placeCaret(root: HTMLElement, index: number | null) {
  const sel = window.getSelection();
  if (!sel) return;
  const block =
    index === null
      ? undefined
      : (root.children[Math.min(index, root.children.length - 1)] as
          | HTMLElement
          | undefined);
  const inner =
    (block?.querySelector('th, td, li:last-child') as HTMLElement | null) ??
    block ??
    root;
  const range = document.createRange();
  range.selectNodeContents(inner);
  range.collapse(block?.tagName === 'TABLE');
  sel.removeAllRanges();
  sel.addRange(range);
}

const LEAF = 'p, h1, h2, h3, h4, li, td, th, blockquote, div';

/** Where the caret is: the leaf element that holds it (as child indices from the root) and how much text follows it in that leaf. */
function caretMark(root: HTMLElement): { path: number[]; tail: number } | null {
  const sel = window.getSelection();
  if (!sel?.rangeCount || !root.contains(sel.anchorNode) || !sel.isCollapsed)
    return null;
  let leaf: Element | null = elementOf(sel.anchorNode);
  leaf = leaf?.closest(LEAF) ?? null;
  if (!leaf || leaf === root) leaf = root;
  const path: number[] = [];
  for (let n: Node = leaf; n !== root; n = n.parentNode as Node) {
    path.unshift(
      [...(n.parentNode as Node).childNodes].indexOf(n as ChildNode),
    );
  }
  const after = document.createRange();
  after.setStart(sel.anchorNode as Node, sel.anchorOffset);
  after.setEnd(leaf, leaf.childNodes.length);
  return { path, tail: after.toString().replace(/[\u200b\ufeff]/g, '').length };
}

function restoreCaret(
  root: HTMLElement,
  mark: { path: number[]; tail: number } | null,
) {
  if (!mark) return;
  let leaf: Node = root;
  for (const i of mark.path) {
    const next = leaf.childNodes[i];
    if (!next) break;
    leaf = next;
  }
  if (mark.tail === 0) {
    // Nothing follows the caret: the end of the leaf, outside any format or link that ends it (typing goes on as plain text).
    const end = document.createRange();
    const last = leaf.lastChild;
    if (last && last.nodeType === Node.ELEMENT_NODE && leaf !== root) {
      const pad = document.createTextNode('\u200b');
      leaf.appendChild(pad);
      end.setStart(pad, 1);
      end.collapse(true);
    } else {
      end.selectNodeContents(leaf);
      end.collapse(false);
    }
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(end);
    return;
  }
  // Walk back from the end of the leaf until `tail` characters are behind the caret.
  const walker = document.createTreeWalker(leaf, NodeFilter.SHOW_TEXT);
  const texts: Text[] = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode())
    texts.push(n as Text);
  let left = mark.tail;
  const range = document.createRange();
  range.selectNodeContents(leaf);
  range.collapse(false);
  for (let i = texts.length - 1; i >= 0; i--) {
    const t = texts[i];
    const len = t.data.length;
    if (t.parentElement?.closest('a[data-id]')) {
      left -= len;
      if (left < 0) {
        range.setStartBefore(t.parentElement.closest('a[data-id]') as Element);
        range.collapse(true);
        left = 0;
        break;
      }
      continue;
    }
    if (left <= len) {
      range.setStart(t, len - left);
      range.collapse(true);
      left = 0;
      break;
    }
    left -= len;
  }
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
}

function selectCell(cell: HTMLElement) {
  const range = document.createRange();
  range.selectNodeContents(cell);
  range.collapse(false);
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
}

export function RichEditor(props: RichEditorProps) {
  const tier = props.tier ?? 'basic';
  const multiline = props.multiline ?? tier === 'advanced';
  const dialectName = props.dialect ?? (tier === 'advanced' ? 'wiki' : 'chat');
  const dialect: Dialect = useMemo(
    () => (dialectName === 'wiki' ? WIKI_DIALECT : chatDialect(props.markers)),
    [dialectName, props.markers],
  );
  const titles = useMemo(
    () =>
      props.links ? new Map(props.links.map((r) => [r[0], r[1]])) : undefined,
    [props.links],
  );
  const mode: EditMode = useMemo(
    () => ({ tier, multiline, dialect, titles }),
    [tier, multiline, dialect, titles],
  );
  const modeRef = useRef(mode);
  modeRef.current = mode;
  const propsRef = useRef(props);
  propsRef.current = props;

  const el = useRef<HTMLDivElement>(null);
  /** The markup the editing view holds: what it last read, or what it was last filled with. */
  const held = useRef<string | null>(null);
  const heldMode = useRef<EditMode | null>(null);
  const filled = useRef<HTMLElement | null>(null);
  const [source, setSource] = useState(false);
  const [help, setHelp] = useState(false);
  const [active, setActive] = useState<Active>(NO_ACTIVE);
  const [picker, setPicker] = useState<{
    range: Range | null;
    target: HTMLElement | null;
    /** Opened by typing `[[`: cancelling puts those characters back. */
    trigger: boolean;
    /** Where the caret was, as a position that survives the view being drawn again (the picker takes focus). */
    mark: ReturnType<typeof caretMark>;
    text: string;
  } | null>(null);
  const empty = props.value.trim() === '';

  // Fill the view when the value is not what the view already holds (first mount, or a change from outside).
  useLayoutEffect(() => {
    const node = el.current;
    if (!node || source) return;
    // The view is filled again when it is a new element too (back from the source view).
    const fresh = filled.current !== node;
    if (!fresh && held.current === props.value && heldMode.current === mode)
      return;
    filled.current = node;
    renderMarkup(node, props.value, mode);
    held.current = props.value;
    heldMode.current = mode;
  });

  useEffect(() => {
    if (props.autoFocus && el.current) {
      el.current.focus();
      placeCaret(el.current, null);
    }
  }, [props.autoFocus]);

  useEffect(() => {
    exec('styleWithCSS', 'false');
    exec('defaultParagraphSeparator', tier === 'advanced' ? 'p' : 'div');
  }, [tier]);

  /** The editing view as it was just before the last automatic conversion (the typed text still literal), for Backspace and Ctrl+Z. */
  const lastConv = useRef<{
    html: string;
    mark: ReturnType<typeof caretMark>;
  } | null>(null);
  const openPickerRef = useRef<
    (target: HTMLElement | null, trigger?: boolean) => void
  >(() => {});
  /** How many characters the last input event inserted (a pasted or bulk-typed chunk is more than one). */
  const inserted = useRef(1);
  /** After an undone conversion the typed markers stay text until the line is left. */
  const suppress = useRef(false);

  const commit = useCallback(() => {
    const node = el.current;
    if (!node) return;
    const m = modeRef.current;
    let next = readMarkup(node, m);
    const max = propsRef.current.maxLength;
    if (max && [...next].length > max) {
      // Over the limit: put back what was there.
      renderMarkup(node, held.current ?? '', m);
      placeCaret(node, null);
      return;
    }
    let snap: { html: string; mark: ReturnType<typeof caretMark> } | null =
      null;
    const remember = () => {
      snap ??= { html: node.innerHTML, mark: caretMark(node) };
    };
    if (!suppress.current && m.dialect.name === 'wiki') {
      // The closing character of a markdown link or `_italic_` was just typed: write it as the wiki's own form.
      const sel = window.getSelection();
      const at = sel?.anchorNode;
      if (
        sel?.isCollapsed &&
        at &&
        at.nodeType === Node.TEXT_NODE &&
        node.contains(at) &&
        !(at.parentElement as HTMLElement).closest('a[data-id]')
      ) {
        const t = at as Text;
        const before = t.data.slice(0, sel.anchorOffset);
        const edit = inlineRule(
          before,
          propsRef.current.links,
          inserted.current,
        );
        if (edit) {
          remember();
          const tail = t.data.slice(sel.anchorOffset);
          t.data = before.slice(0, edit.from) + edit.text + tail;
          const r = document.createRange();
          r.setStart(t, edit.from + edit.text.length);
          r.collapse(true);
          sel.removeAllRanges();
          sel.addRange(r);
          next = readMarkup(node, m);
        } else if (
          tier === 'advanced' &&
          m.dialect.links &&
          before.endsWith('[[')
        ) {
          // `[[` opens the page search at the caret.
          t.data = before.slice(0, -2) + t.data.slice(sel.anchorOffset);
          const r = document.createRange();
          r.setStart(t, before.length - 2);
          r.collapse(true);
          sel.removeAllRanges();
          sel.addRange(r);
          openPickerRef.current(null, true);
          next = readMarkup(node, m);
        }
      }
    }
    if (!suppress.current && hasLiteralMarkup(node, m.dialect)) {
      // A pair of markers or a [[link]] was just typed: draw it as what it reads as.
      remember();
      const mark = caretMark(node);
      renderMarkup(node, next, m);
      restoreCaret(node, mark);
      next = readMarkup(node, m);
    } else if (!suppress.current && m.tier === 'advanced') {
      // Typing a block's own marker ("# ", "- ", "1. ", "> ", "---") makes that block, as it will when the text is read again.
      const doc = readDoc(node, m.dialect);
      const at = blockIndexOf(node, window.getSelection()?.anchorNode ?? null);
      const cur = at !== null ? doc.blocks[at] : undefined;
      const raw = at !== null ? (node.children[at]?.textContent ?? '') : '';
      const made =
        cur?.k === 'p'
          ? (typedBlock(cur.t) ??
            (raw.endsWith(' ') ? typedBlock(`${cur.t} `) : null))
          : null;
      if (at !== null && cur && made) {
        remember();
        doc.blocks[at] = { ...made, after: cur.after };
        renderDoc(node, relink(doc), m);
        placeCaret(node, at);
        next = readMarkup(node, m);
      } else if (
        doc.blocks.some(
          (b) => b.k === 'p' && parseDoc(b.t).blocks.some((x) => x.k !== 'p'),
        )
      ) {
        remember();
        next = serializeDoc(relink(doc));
        renderDoc(node, parseDoc(next), m);
        placeCaret(node, at);
      }
    }
    lastConv.current = snap;
    if (next === held.current) return;
    held.current = next;
    propsRef.current.onChange?.(next);
  }, []);

  const syncActive = useCallback(() => {
    const node = el.current;
    const sel = window.getSelection();
    if (!node || !sel?.anchorNode || !node.contains(sel.anchorNode)) {
      setActive((prev) => (prev === NO_ACTIVE ? prev : NO_ACTIVE));
      return;
    }
    const fmt = dialectFormats(modeRef.current.dialect).filter((f) =>
      queryState(FMT_COMMAND[f]),
    );
    const anchor = elementOf(sel.anchorNode);
    const top = anchor?.closest('[data-k]') ?? null;
    const next: Active = {
      fmt,
      block: top?.getAttribute('data-k') ?? null,
      tone: (top?.getAttribute('data-tone') as Tone | null) ?? null,
      table: !!anchor?.closest('td, th'),
    };
    setActive((prev) =>
      JSON.stringify(prev) === JSON.stringify(next) ? prev : next,
    );
  }, []);

  useEffect(() => {
    document.addEventListener('selectionchange', syncActive);
    return () => document.removeEventListener('selectionchange', syncActive);
  }, [syncActive]);

  // ---- commands ----

  const toggleFormat = (f: Fmt) => {
    if (!dialectFormats(mode.dialect).includes(f)) return;
    el.current?.focus();
    exec(FMT_COMMAND[f]);
    commit();
    syncActive();
  };

  const blockOp = (op: BlockOp) => {
    const node = el.current;
    if (!node) return;
    node.focus();
    const doc = readDoc(node, mode.dialect);
    const at = blockIndexOf(node, window.getSelection()?.anchorNode ?? null);
    const { doc: next, caret } = applyBlockOp(doc, at, op);
    renderDoc(node, next, mode);
    placeCaret(node, caret);
    commit();
    syncActive();
  };

  const tableOp = (op: TableOp) => {
    const node = el.current;
    if (!node) return;
    const pos = tablePosition(node, window.getSelection()?.anchorNode ?? null);
    if (!pos) return;
    renderDoc(node, applyTableOp(readDoc(node, mode.dialect), pos, op), mode);
    placeCaret(
      node,
      op === 'table-delete' ? Math.max(0, pos.block - 1) : pos.block,
    );
    commit();
    syncActive();
  };

  const openPicker = (target: HTMLElement | null = null, trigger = false) => {
    if (tier !== 'advanced' || !mode.dialect.links) return;
    const sel = window.getSelection();
    const range =
      sel?.rangeCount && el.current?.contains(sel.anchorNode)
        ? sel.getRangeAt(0).cloneRange()
        : null;
    setPicker({
      range,
      target,
      trigger,
      mark: trigger && el.current ? caretMark(el.current) : null,
      text: target?.getAttribute('data-id') ?? '',
    });
  };

  openPickerRef.current = openPicker;

  const cancelPicker = () => {
    const state = picker;
    setPicker(null);
    const node = el.current;
    if (state?.trigger && node) {
      node.focus();
      const sel = window.getSelection();
      if (state.mark) {
        restoreCaret(node, state.mark);
      } else if (state.range && sel) {
        sel.removeAllRanges();
        sel.addRange(state.range);
      }
      exec('insertText', '[[');
      commit();
    }
  };

  const insertLink = (id: string) => {
    const node = el.current;
    const state = picker;
    setPicker(null);
    if (!node || !state || !id) return;
    node.focus();
    if (state.target) {
      state.target.setAttribute('data-id', id);
      if (!state.target.hasAttribute('data-label')) {
        state.target.textContent = titles?.get(id) ?? id;
      }
      commit();
      return;
    }
    const sel = window.getSelection();
    if (state.trigger && state.mark) {
      restoreCaret(node, state.mark);
    } else if (state.range && sel) {
      sel.removeAllRanges();
      sel.addRange(state.range);
    }
    const label =
      state.range && !state.range.collapsed ? state.range.toString() : null;
    const link = document.createElement('a');
    link.className = 'RichEditor__link';
    link.setAttribute('data-id', id);
    if (label !== null) link.setAttribute('data-label', label);
    link.setAttribute('contenteditable', 'false');
    link.textContent = label ?? titles?.get(id) ?? id;
    if (titles && !titles.has(id)) link.classList.add('RichEditor__link--dead');
    if (state.trigger && state.mark && sel?.rangeCount) {
      // Put in by hand: the view was just filled again, and the browser's own insert may start a new paragraph.
      const range = sel.getRangeAt(0);
      range.deleteContents();
      const tail = document.createTextNode('\u200b');
      range.insertNode(tail);
      range.insertNode(link);
      const after = document.createRange();
      after.setStart(tail, 1);
      after.collapse(true);
      sel.removeAllRanges();
      sel.addRange(after);
    } else if (!exec('insertHTML', `${link.outerHTML}\u200b`)) {
      const range = sel?.rangeCount ? sel.getRangeAt(0) : null;
      range?.deleteContents();
      range?.insertNode(link);
    }
    commit();
  };

  const unlink = () => {
    const state = picker;
    setPicker(null);
    if (!state?.target) return;
    state.target.replaceWith(
      document.createTextNode(state.target.textContent ?? ''),
    );
    commit();
  };

  const moveCell = (
    root: HTMLElement,
    cell: HTMLElement,
    dir: 'next' | 'prev' | 'down',
  ) => {
    const table = cell.closest('table') as HTMLElement;
    const cells = [...table.querySelectorAll('th, td')] as HTMLElement[];
    const i = cells.indexOf(cell);
    const width = (cell.parentElement as HTMLElement).children.length;
    const j = dir === 'next' ? i + 1 : dir === 'prev' ? i - 1 : i + width;
    if (j >= cells.length && table.getAttribute('data-k') === 'table') {
      // Past the last cell: a new row.
      const pos = tablePosition(root, cell);
      if (pos) {
        renderDoc(
          root,
          applyTableOp(readDoc(root, mode.dialect), pos, 'row-below'),
          mode,
        );
        commit();
        const fresh = root.children[pos.block]?.querySelectorAll('th, td');
        const col = dir === 'down' ? pos.col : 0;
        const target = fresh?.[
          Math.min((fresh?.length ?? 1) - 1, (pos.row + 1) * width + col)
        ] as HTMLElement | undefined;
        if (target) selectCell(target);
        return;
      }
    }
    selectCell(cells[Math.max(0, Math.min(cells.length - 1, j))]);
  };

  // ---- events ----

  const submit = () => {
    const fn = props.onEnter ?? props.onSubmit;
    fn?.(held.current ?? props.value);
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const node = el.current;
    if (!node) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (
      lastConv.current &&
      window.getSelection()?.isCollapsed !== false &&
      ((e.key === 'Backspace' && !mod) ||
        (mod && key === 'z' && !e.shiftKey && !e.altKey))
    ) {
      // Right after an automatic conversion: undo it, back to the typed text.
      e.preventDefault();
      const snap = lastConv.current;
      lastConv.current = null;
      node.innerHTML = snap.html;
      restoreCaret(node, snap.mark);
      suppress.current = true;
      commit();
      return;
    }
    if (!['Shift', 'Control', 'Alt', 'Meta'].includes(e.key))
      lastConv.current = null;
    if (e.key === 'Enter') suppress.current = false;
    if (mod && !e.altKey) {
      let f: Fmt | null = null;
      if (!e.shiftKey && key === 'b') f = 'b';
      else if (!e.shiftKey && key === 'i') f = 'i';
      else if (!e.shiftKey && key === 'u') f = 'u';
      else if (e.shiftKey && key === 'x') f = 's';
      if (f) {
        e.preventDefault();
        toggleFormat(f);
        return;
      }
      if (key === 'k' && !e.shiftKey) {
        e.preventDefault();
        openPicker();
        return;
      }
      if (e.key === 'Enter' && (props.onEnter || props.onSubmit)) {
        e.preventDefault();
        submit();
        return;
      }
    }
    if (e.key === 'Escape') {
      props.onEscape?.(held.current ?? props.value);
      return;
    }
    if (e.key === 'Enter') {
      if (!multiline) {
        e.preventDefault();
        submit();
        return;
      }
      if (tier === 'advanced') {
        const anchor = window.getSelection()?.anchorNode;
        const at = elementOf(anchor);
        const cell = at?.closest('td, th');
        if (cell) {
          // A cell holds one line: Enter goes to the cell below.
          e.preventDefault();
          moveCell(node, cell as HTMLElement, 'down');
          return;
        }
        const row = blockIndexOf(node, anchor ?? null);
        if (row !== null && !e.shiftKey) {
          // A typed table row ("| a | b |") and Enter make the table.
          const doc = readDoc(node, mode.dialect);
          const cur = doc.blocks[row];
          const text = cur?.k === 'p' ? cur.t.trim() : '';
          const cells = /^\|.+\|$/.test(text) ? tableCells(text) : [];
          if (cur && cells.length >= 2) {
            e.preventDefault();
            doc.blocks[row] = {
              k: 'table',
              head: cells,
              rows: [cells.map(() => '')],
              after: cur.after,
            };
            renderDoc(node, relink(doc), mode);
            commit();
            const first = node.children[row]?.querySelector('tbody td');
            if (first) selectCell(first as HTMLElement);
            return;
          }
        }
        const block = at?.closest('h1, h2, h3, h4, blockquote');
        if (block && !e.shiftKey) {
          // A heading or a callout is one line: Enter starts a paragraph after it.
          e.preventDefault();
          const i = blockIndexOf(node, anchor ?? null);
          if (i !== null) {
            const doc = readDoc(node, mode.dialect);
            doc.blocks.splice(i + 1, 0, { k: 'p', t: '' });
            renderDoc(node, doc, mode);
            placeCaret(node, i + 1);
            commit();
          }
          return;
        }
      }
    }
    if (e.key === 'Tab' && tier === 'advanced') {
      const cell = elementOf(window.getSelection()?.anchorNode)?.closest(
        'td, th',
      );
      if (cell) {
        e.preventDefault();
        moveCell(node, cell as HTMLElement, e.shiftKey ? 'prev' : 'next');
      }
    }
  };

  const onPaste = (e: React.ClipboardEvent<HTMLDivElement>) => {
    // Only text comes in: pasted HTML never reaches the editor.
    e.preventDefault();
    let text = e.clipboardData.getData('text/plain').replace(/\r\n?/g, '\n');
    // Pasted markdown comes in as the wiki's own forms.
    if (dialect.name === 'wiki') text = markdownToWiki(text, props.links);
    if (!multiline) {
      exec('insertText', text.replace(/\s*\n\s*/g, ' '));
    } else if (tier === 'advanced' && text.includes('\n')) {
      // Several lines of markup come in as the blocks they are.
      const holder = document.createElement('div');
      renderDoc(holder, parseDoc(text), mode);
      for (const n of holder.querySelectorAll('[data-pad]')) n.remove();
      for (const n of holder.querySelectorAll(
        '[data-raw], [data-sig], [data-after]',
      )) {
        n.removeAttribute('data-raw');
        n.removeAttribute('data-sig');
        n.removeAttribute('data-after');
      }
      exec('insertHTML', holder.innerHTML);
    } else {
      exec('insertText', text);
    }
    commit();
  };

  const onClick = (e: React.MouseEvent<HTMLDivElement>) => {
    const link = (e.target as HTMLElement).closest?.(
      'a.RichEditor__link',
    ) as HTMLElement | null;
    if (link && tier === 'advanced') openPicker(link);
  };

  const showToolbar = props.toolbar ?? (tier === 'advanced' || multiline);
  const style: React.CSSProperties = {
    height: props.height,
    minHeight: props.minHeight,
    maxHeight: props.maxHeight,
  };
  const formats = dialectFormats(dialect);

  return (
    <div
      className={classes([
        'RichEditor',
        `RichEditor--${tier}`,
        multiline ? 'RichEditor--multiline' : 'RichEditor--line',
        props.fluid && 'RichEditor--fluid',
        props.disabled && 'RichEditor--disabled',
        props.className,
      ])}
    >
      {showToolbar && !props.disabled && (
        <div
          className="RichEditor__toolbar"
          onMouseDown={(e) => {
            // Keep the selection in the text while a button is pressed.
            if (!(e.target as HTMLElement).closest('input, textarea')) {
              e.preventDefault();
            }
          }}
        >
          {!source &&
            formats.map((f) => (
              <Button
                key={f}
                compact
                icon={FMT_ICON[f]}
                selected={active.fmt.includes(f)}
                tooltip={`${FMT_NAME[f]} (${FMT_KEY[f]})`}
                onClick={() => toggleFormat(f)}
              >
                {FMT_ICON[f] ? null : <i>{f.toUpperCase()}</i>}
              </Button>
            ))}
          {!source && tier === 'advanced' && (
            <>
              <span className="RichEditor__sep" />
              <Button
                compact
                icon="heading"
                selected={active.block === 'h'}
                tooltip="Heading"
                onClick={() => blockOp({ type: 'heading' })}
              />
              <Button
                compact
                icon="list"
                selected={active.block === 'ul'}
                tooltip="Bulleted list"
                onClick={() => blockOp({ type: 'list', k: 'ul' })}
              />
              <Button
                compact
                selected={active.block === 'ol'}
                tooltip="Numbered list"
                onClick={() => blockOp({ type: 'list', k: 'ol' })}
              >
                1.
              </Button>
              <span className="RichEditor__sep" />
              {TONE_LIST.map((tone) => (
                <Button
                  key={tone}
                  compact
                  icon={TONE_ICON[tone]}
                  className={`RichEditor__tone RichEditor__tone--${tone}`}
                  selected={active.block === 'note' && active.tone === tone}
                  tooltip={`${TONE_LABELS[tone]} callout`}
                  onClick={() => blockOp({ type: 'note', tone })}
                />
              ))}
              <span className="RichEditor__sep" />
              <Button
                compact
                icon="table"
                tooltip="Insert a table"
                onClick={() => blockOp({ type: 'table' })}
              />
              <Button
                compact
                icon="clipboard-list"
                tooltip="Insert a fact table (label and value rows)"
                onClick={() => blockOp({ type: 'facts' })}
              />
              <Button
                compact
                icon="minus"
                tooltip="Horizontal rule"
                onClick={() => blockOp({ type: 'rule' })}
              />
              {dialect.links && (
                <Button
                  compact
                  icon="link"
                  tooltip="Link to a page (Ctrl+K)"
                  onClick={() => openPicker()}
                />
              )}
              {active.table && (
                <>
                  <span className="RichEditor__sep" />
                  <Button
                    compact
                    tooltip="Add a row below"
                    onClick={() => tableOp('row-below')}
                  >
                    + Row
                  </Button>
                  <Button
                    compact
                    tooltip="Add a column to the right"
                    onClick={() => tableOp('col-right')}
                  >
                    + Col
                  </Button>
                  <Button
                    compact
                    tooltip="Delete this row"
                    onClick={() => tableOp('row-delete')}
                  >
                    - Row
                  </Button>
                  <Button
                    compact
                    tooltip="Delete this column"
                    onClick={() => tableOp('col-delete')}
                  >
                    - Col
                  </Button>
                  <Button
                    compact
                    icon="trash"
                    color="bad"
                    tooltip="Delete the table"
                    onClick={() => tableOp('table-delete')}
                  />
                </>
              )}
            </>
          )}
          <span className="RichEditor__spacer" />
          {props.toolbarExtras}
          {tier === 'advanced' && (
            <Button
              compact
              selected={help}
              tooltip="Markdown shortcuts"
              onClick={() => setHelp(!help)}
            >
              ?
            </Button>
          )}
          <Button
            compact
            icon="code"
            selected={source}
            tooltip={source ? 'Back to the editor' : 'Edit the markup directly'}
            onClick={() => setSource(!source)}
          />
        </div>
      )}
      {help && tier === 'advanced' && (
        <div className="RichEditor__help">
          <div className="RichEditor__helpTitle">Markdown shortcuts</div>
          {SHORTCUTS.map(([typed, makes]) => (
            <div key={typed} className="RichEditor__helpRow">
              <code>{typed}</code>
              <span>{makes}</span>
            </div>
          ))}
        </div>
      )}
      {picker && (
        <LinkPicker
          links={props.links}
          initial={picker.text}
          editing={!!picker.target}
          onPick={insertLink}
          onUnlink={unlink}
          onCancel={cancelPicker}
        />
      )}
      {source ? (
        <TextArea
          className="RichEditor__source"
          fluid
          value={props.value}
          height={props.height}
          maxLength={props.maxLength}
          onChange={(v: string) => {
            held.current = null;
            props.onChange?.(v);
          }}
        />
      ) : (
        <div className="RichEditor__frame" style={style}>
          {empty && props.placeholder && (
            <div className="RichEditor__placeholder">{props.placeholder}</div>
          )}
          <div
            ref={el}
            className="RichEditor__content"
            contentEditable={!props.disabled}
            suppressContentEditableWarning
            spellCheck={false}
            role="textbox"
            tabIndex={0}
            aria-multiline={multiline}
            onInput={(e) => {
              inserted.current = Math.max(
                1,
                (e.nativeEvent as InputEvent).data?.length ?? 1,
              );
              commit();
              inserted.current = 1;
            }}
            onKeyDown={onKeyDown}
            onPaste={onPaste}
            onClick={onClick}
            onBlur={() => props.onBlur?.(held.current ?? props.value)}
            onFocus={syncActive}
          />
        </div>
      )}
    </div>
  );
}

function LinkPicker(props: {
  links?: readonly LinkRow[];
  initial: string;
  editing: boolean;
  onPick: (id: string) => void;
  onUnlink: () => void;
  onCancel: () => void;
}) {
  const [query, setQuery] = useState(props.initial);
  const results = useMemo(
    () => (props.links ? searchLinks(props.links, query) : []),
    [props.links, query],
  );
  const typed = query.trim();
  return (
    <div className="RichEditor__picker">
      <div className="RichEditor__pickerRow">
        <Input
          autoFocus
          fluid
          value={query}
          placeholder={
            props.links
              ? 'Search the wiki, or type an article id'
              : 'Article id'
          }
          onChange={setQuery}
          onEnter={(v) => {
            const exact = props.links?.some((r) => r[0] === v.trim());
            props.onPick(!exact && results[0] ? results[0][0] : v.trim());
          }}
          onEscape={props.onCancel}
        />
        {props.editing && (
          <Button
            compact
            icon="unlink"
            tooltip="Remove the link, keep its text"
            onClick={props.onUnlink}
          />
        )}
        <Button
          compact
          icon="xmark"
          tooltip="Cancel"
          onClick={props.onCancel}
        />
      </div>
      <div className="RichEditor__pickerList">
        {results.map(([id, title, path]) => (
          <Button
            key={id}
            fluid
            compact
            className="RichEditor__pickerItem"
            onClick={() => props.onPick(id)}
          >
            <span className="RichEditor__pickerTitle">{title}</span>
            <span className="RichEditor__pickerPath">{path}</span>
          </Button>
        ))}
        {typed && !results.some((r) => r[0] === typed) && (
          <Button
            fluid
            compact
            className="RichEditor__pickerItem"
            onClick={() => props.onPick(typed)}
          >
            <span className="RichEditor__pickerTitle">
              {linkText({ id: typed, label: null })}
            </span>
            <span className="RichEditor__pickerPath">link to this id</span>
          </Button>
        )}
      </div>
    </div>
  );
}
