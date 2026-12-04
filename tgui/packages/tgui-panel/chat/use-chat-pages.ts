import { useAtom, useAtomValue } from 'jotai';
import { store } from '../events/store';
import {
  chatPagesAtom,
  chatPagesRecordAtom,
  currentPageAtom,
  currentPageIdAtom,
} from './atoms';
import { chatRenderer } from './renderer';
import type { Page } from './types';

/** Custom hook for the chat's pages (the fixed tabs): which one shows, and its unread counts */
export function useChatPages() {
  const pages = useAtomValue(chatPagesAtom);
  const pagesRecord = useAtomValue(chatPagesRecordAtom);
  const [currentPageId, setCurrentPageId] = useAtom(currentPageIdAtom);
  const page = useAtomValue(currentPageAtom);

  function changeChatPage(page: Page): void {
    setCurrentPageId(page.id);

    // From the record as it is now, not this render's copy: a batch may have counted since.
    const record = store.get(chatPagesRecordAtom);
    const draft: Page = {
      ...record[page.id],
      unreadCount: 0,
    };

    store.set(chatPagesRecordAtom, {
      ...record,
      [page.id]: draft,
    });

    chatRenderer.changePage(draft);
  }

  return { page, pages, pagesRecord, currentPageId, changeChatPage };
}
