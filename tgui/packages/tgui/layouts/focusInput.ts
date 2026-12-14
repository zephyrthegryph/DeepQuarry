import { focusWindow } from '../focus';

const ENTRY = 'textarea:not([disabled]), input:not([type="hidden"]):not([disabled])';

/**
 * Puts the keyboard focus on a prompt's entry field once its window is shown. A field's own autoFocus runs while the window
 * is still hidden, where the browser control takes no focus, so Enter would go nowhere until the player clicked. Falls back to
 * the first focus anchor (`tabindex="-1"`: a list or button prompt that listens on its content). A field already focused stays.
 */
export function focusPromptInput(scope: ParentNode | null): void {
  focusWindow();
  if (!scope) return;
  const active = document.activeElement;
  if (active instanceof HTMLElement && active.matches(ENTRY) && scope.contains(active)) {
    return;
  }
  const target =
    scope.querySelector<HTMLElement>(ENTRY) ??
    scope.querySelector<HTMLElement>('[tabindex="-1"]');
  target?.focus();
}
