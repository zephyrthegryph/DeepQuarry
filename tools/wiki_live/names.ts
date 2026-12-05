// Names for new pages and folders: ids, slugs, DM type paths and the checks on them. No file access, so the viewer's page uses it too.

/** Lower-case words joined by `_`: letters and digits only. */
export const slug = (s: string): string =>
  s
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_+|_+$/g, '');

/** The id suggested for a title in a folder: the folder's slugged path, then the title's slug. */
export function suggestId(folder: string, title: string): string {
  const parts = folder.split('/').map(slug).filter(Boolean);
  const t = slug(title);
  return [...parts, t].filter(Boolean).join('/');
}

const ID = /^[a-z0-9_]+(\/[a-z0-9_]+)*$/;

/** Why an id cannot be used, or null. */
export const idProblem = (id: string): string | null =>
  !ID.test(id)
    ? 'An id is lower-case words (letters, digits, _) joined by /.'
    : id.length > 120
      ? 'That id is too long.'
      : null;

/** The DM type path of a written page: /datum/wiki_page/written/<one valid DM name per id segment>. */
export function typePath(id: string): string {
  const seg = id
    .split('/')
    .map((s) => (/^[0-9]/.test(s) ? `p_${s}` : s))
    .join('/');
  return `/datum/wiki_page/written/${seg}`;
}

/** A folder path or title is plain text: no line break, quote, bracket, brace or backslash. */
export const textProblem = (what: string, s: string, max = 120) =>
  !s.trim()
    ? `${what} is empty.`
    : s.length > max
      ? `${what} is too long.`
      : /[\n\r\t\\"[\]{}<>|]/.test(s)
        ? `${what} holds a character that cannot go in it (a quote, bracket, brace, backslash, | or line break).`
        : null;
