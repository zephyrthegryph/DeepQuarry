/**
 * The chat input's reading of a message (shortcuts, the active language, formatted text in editors). It holds no rule data of its own: everything comes from the server
 * (code/content/tgui_input/say_modal/language_rules.dm). The logic follows find_valid_prefixes and parse_languages in
 * code/content/mob/say.dm, and code/tests/unit_tests/data/language_parse_cases.json runs over both.
 */
export type LanguageInfo = {
  spoken: boolean;
  /** Takes the entire message (hivemind, sign, inaudible). */
  whole: boolean;
  /** Replaces the whole line (noise); never a switch past the message start. */
  innate: boolean;
};

export type LanguageRules = {
  /** "Default", "Space", "Double Delimiter" or "Single Language". */
  mode: string;
  defaultLanguage: string;
  gibberish: string;
  noise: string;
  /** A language's whole typed prefix to its name. */
  keys: Record<string, string>;
  languages: Record<string, LanguageInfo>;
  /** The language list's order, for the Ctrl+number shortcuts. */
  order: string[];
  /** Delimiter to tag, in the order the server applies them. */
  markers: Record<string, string>;
  /** The radio keys the server reads ahead of a message (:s, .w). */
  radioKeys: string[];
};

export type Piece = { language: string; text: string };
export type Parsed = { pieces: Piece[]; whole: boolean };

const trim = (text: string) => text.replace(/^\s+|\s+$/g, '');

export type Switch = { language: string; start: number; textStart: number };

/** The longest language prefix at position i. Prefixes are 2 to 4 characters. */
function prefixAt(
  message: string,
  i: number,
  rules: LanguageRules,
): string | null {
  const chars = [...message.slice(i, i + 8)];
  for (let size = 4; size >= 2; size--) {
    if (chars.length < size) continue;
    const candidate = chars.slice(0, size).join('');
    if (rules.keys[candidate]) return candidate;
  }
  return null;
}

export function findSwitches(message: string, rules: LanguageRules): Switch[] {
  const found: Switch[] = [];
  for (let i = 0; i < message.length; i++) {
    if (i > 0) {
      if (rules.mode === 'Single Language') break;
      if (message[i - 1] !== ' ') continue;
    }
    const prefix = prefixAt(message, i, rules);
    if (!prefix) continue;
    let textStart = i + prefix.length;
    if (rules.mode === 'Space' && message[textStart] !== ' ') continue;
    if (rules.mode === 'Double Delimiter') {
      if (message[textStart] !== prefix[0]) continue;
      textStart++;
    }
    const language = rules.keys[prefix];
    const info = language ? rules.languages[language] : null;
    if (!info) continue;
    if (info.spoken) {
      if (i > 0 && info.innate) continue;
      found.push({ language, start: i, textStart });
    } else if (i === 0) {
      found.push({ language: rules.gibberish, start: i, textStart });
    }
  }
  if (!found.length || found[0].start !== 0) {
    found.unshift({ language: rules.defaultLanguage, start: 0, textStart: 0 });
  }
  return found;
}

function stripSwitches(message: string, rules: LanguageRules): string {
  const switches = findSwitches(message, rules);
  return switches
    .map((current, i) =>
      trim(message.slice(current.textStart, switches[i + 1]?.start)),
    )
    .filter((text) => text.length)
    .join(' ');
}

export function parseLanguages(message: string, rules: LanguageRules): Parsed {
  if (message[0] === '!' && message.length > 1) {
    return {
      whole: false,
      pieces: [
        {
          language: rules.noise,
          text: trim(stripSwitches(message.slice(1), rules)),
        },
      ],
    };
  }
  const switches = findSwitches(message, rules);
  for (const current of switches) {
    if (rules.languages[current.language]?.whole) {
      return {
        whole: true,
        pieces: [
          { language: current.language, text: stripSwitches(message, rules) },
        ],
      };
    }
  }
  const pieces: Piece[] = [];
  switches.forEach((current, i) => {
    const text = trim(message.slice(current.textStart, switches[i + 1]?.start));
    if (text.length) pieces.push({ language: current.language, text });
  });
  if (!pieces.length) pieces.push({ language: switches[0].language, text: '' });
  return { pieces, whole: false };
}

export type Segment = { text: string; tags: string[] };
const SEPARATOR = '\u0000';
const escapeRegex = (char: string) =>
  char.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** encode_html_emphasis over the whole line, so a span can cross pieces as it does in chat. */
export function emphasize(
  texts: string[],
  rules: LanguageRules,
  keepMarkers = false,
): Segment[][] {
  const joined = texts.join(SEPARATOR);
  const hidden = new Array<boolean>(joined.length).fill(false);
  const tags = joined.split('').map(() => [] as string[]);
  for (const delimiter of Object.keys(rules.markers)) {
    const quoted = escapeRegex(delimiter);
    const regex = new RegExp(`${quoted}([\\s\\S]+?)${quoted}`, 'g');
    for (const match of joined.matchAll(regex)) {
      const start = match.index;
      const end = start + match[0].length - 1;
      hidden[start] = true;
      hidden[end] = true;
      for (let i = start + 1; i < end; i++)
        tags[i].push(rules.markers[delimiter]);
    }
  }
  const result: Segment[][] = [[]];
  for (let i = 0; i < joined.length; i++) {
    if (joined[i] === SEPARATOR) {
      result.push([]);
      continue;
    }
    if (hidden[i]) {
      // An editor's backdrop keeps the marker in place (dimmed), so the text lines up with what is typed.
      if (keepMarkers)
        result[result.length - 1].push({ text: joined[i], tags: ['marker'] });
      continue;
    }
    const segments = result[result.length - 1];
    const last = segments[segments.length - 1];
    if (last && last.tags.join() === tags[i].join()) {
      last.text += joined[i];
    } else {
      segments.push({ text: joined[i], tags: tags[i] });
    }
  }
  return result;
}

/** The radio key parse_message_mode would consume, and what that leaves. */
export function stripChannel(
  message: string,
  rules: LanguageRules,
): { text: string; whisper: boolean } {
  if (message[0] === ';') return { text: message.slice(1), whisper: false };
  const key = message.slice(0, 2);
  if (rules.radioKeys.includes(key)) {
    return { text: message.slice(2), whisper: key[1].toLowerCase() === 'w' };
  }
  return { text: message, whisper: false };
}
