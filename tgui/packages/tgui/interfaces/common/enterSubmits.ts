import { KEY } from 'tgui-core/keys';

/**
 * Whether a key press submits a prompt's entry: Enter does. In a field that holds several lines Shift+Enter is a new line
 * instead (the field itself inserts it), so only a plain Enter submits there.
 */
export function enterSubmits(
  event: { key: string; shiftKey: boolean },
  multiline: boolean,
): boolean {
  return event.key === KEY.Enter && !(multiline && event.shiftKey);
}
