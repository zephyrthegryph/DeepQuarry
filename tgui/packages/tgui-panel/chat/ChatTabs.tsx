/**
 * @file
 * @copyright 2020 Aleksej Komarov
 * @license MIT
 */

import type { ReactNode } from 'react';
import { Tabs } from 'tgui/dq';
import { Box } from 'tgui-core/components';
import { useChatPages } from './use-chat-pages';

type UnreadCountWidgetProps = {
  value: number;
};

function UnreadCountWidget(props: UnreadCountWidgetProps) {
  const { value } = props;
  return <Box className="UnreadCount">{value > 99 ? '99+' : value}</Box>;
}

/**
 * The chat's tab row: the DQ tab row (tgui/dq, the stat panel's), with
 * `children` (ping, music) at its end. The tabs are fixed (Main); there is no
 * adding, renaming or reordering.
 */
export function ChatTabs(props: { children?: ReactNode }) {
  const { changeChatPage, pages, pagesRecord, currentPageId } = useChatPages();

  return (
    <Tabs
      className="ChatTabs"
      layout="scrollable"
      tabs={pages.map((page) => {
        const actual = pagesRecord[page];
        return {
          id: page,
          selected: page === currentPageId,
          label: (
            <>
              {actual.name}
              {!actual.hideUnreadCount && actual.unreadCount > 0 && (
                <UnreadCountWidget value={actual.unreadCount} />
              )}
            </>
          ),
        };
      })}
      onSelect={(id) => changeChatPage(pagesRecord[id])}
    >
      {props.children}
    </Tabs>
  );
}
