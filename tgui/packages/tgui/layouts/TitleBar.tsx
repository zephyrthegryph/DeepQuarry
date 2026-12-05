import { useSetAtom } from 'jotai';
import type { PropsWithChildren } from 'react';
import { Button, Icon } from 'tgui-core/components';
import { UI_DISABLED, UI_INTERACTIVE, UI_UPDATE } from 'tgui-core/constants';
import { type BooleanLike, classes } from 'tgui-core/react';
import { toTitleCase } from 'tgui-core/string';
import { kitchenSinkAtom } from '../events/store';

type TitleBarProps = Partial<{
  className: string;
  title: string;
  status: number;
  fancy: BooleanLike;
  canClose: BooleanLike;
  /** The page draws the window's frame: no status icon, no border or glow of the bar's own. */
  framed: boolean;
  /**
   * No status icon. The eye shows whether the window's UI state lets the player use it (green interactive, yellow update only, red eye-slash
   * disabled: the distance and consciousness checks of an in-world machine). A window that is never gated that way has nothing to show.
   */
  hideStatus: boolean;
  onClose: (e) => void;
  onDragStart: (e) => void;
}> &
  PropsWithChildren;

function statusToColor(status: number): string {
  switch (status) {
    case UI_INTERACTIVE:
      return 'good';
    case UI_UPDATE:
      return 'average';
    default:
      return 'bad';
  }
}

export function TitleBar(props: TitleBarProps) {
  const {
    className,
    title,
    status,
    canClose,
    framed,
    hideStatus,
    fancy,
    onDragStart,
    onClose,
    children,
  } = props;

  const setKitchenSink = useSetAtom(kitchenSinkAtom);

  const finalTitle =
    (typeof title === 'string' &&
      title === title.toLowerCase() &&
      toTitleCase(title)) ||
    title;

  return (
    <div
      className={classes([
        'TitleBar',
        framed && 'TitleBar--framed',
        hideStatus && 'TitleBar--noStatus',
        className,
      ])}
    >
      <div
        className="TitleBar__dragZone"
        onMouseDown={(e) => fancy && onDragStart?.(e)}
      />
      {framed || hideStatus ? null : status === undefined ? (
        <Icon className="TitleBar__statusIcon" name="tools" opacity={0.5} />
      ) : (
        <Icon
          className="TitleBar__statusIcon"
          color={statusToColor(status)}
          name={status === UI_DISABLED ? 'eye-slash' : 'eye'}
        />
      )}
      <div className="TitleBar__title">{finalTitle}</div>
      {!!children && <div className="TitleBar__buttons">{children}</div>}
      {process.env.NODE_ENV !== 'production' && (
        <Button
          className="TitleBar__buttons TitleBar__KitchenSink"
          icon="bug"
          onClick={() => setKitchenSink((prev) => !prev)}
        />
      )}
      {Boolean(fancy && canClose) && (
        <div className="TitleBar__close" onClick={onClose}>
          <Icon className="TitleBar__close--icon" name="times" />
        </div>
      )}
    </div>
  );
}
