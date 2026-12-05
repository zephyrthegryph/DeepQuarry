import type { CSSProperties, PropsWithChildren } from 'react';

type Props = PropsWithChildren<{
  cols: number;
  /** Rows in the tallest column; entries fill a column top to bottom, then the next. */
  rows: number;
  /** One column's width (CSS px); with a single column the entries take the whole width. */
  colWidth: number;
  /** The gap between rows (CSS px). */
  rowGap?: number;
}>;

/**
 * Lays its children out in columns, top to bottom then left to right (columns.ts planColumns). The columns have fixed
 * widths, so the window's content-fit width is exactly the grid's.
 */
export function ColumnGrid(props: Props) {
  const { cols, rows, colWidth, rowGap = 0, children } = props;
  const style: CSSProperties = {
    display: 'grid',
    gridAutoFlow: 'column',
    gridTemplateRows: `repeat(${rows}, auto)`,
    gridTemplateColumns:
      cols > 1 ? `repeat(${cols}, ${colWidth}px)` : 'minmax(0, 1fr)',
    rowGap: rowGap || undefined,
  };
  return (
    <div className="ColumnGrid" style={style}>
      {children}
    </div>
  );
}
