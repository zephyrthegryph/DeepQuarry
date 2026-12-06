import { type ComponentProps, useEffect, useRef, useState } from 'react';
import { RestrictedInput } from 'tgui-core/components';

type Props = ComponentProps<typeof RestrictedInput>;

/**
 * A RestrictedInput that shows its `value` even when something other than typing changed it.
 *
 * tgui-core's RestrictedInput keeps its own display state and re-reads the `value` prop only while it is not
 * focused, so a Min / Max / step / Reset button that sets the value while the field has focus left the old number
 * on screen (the size gun's window sent the new one but showed the old). When the value is not the one the field last
 * reported through onChange, the field is remounted from it, and takes focus back if it had it.
 */
export function SyncedRestrictedInput(props: Props) {
  const { value, onChange, autoFocus, autoSelect, ...rest } = props;
  const reported = useRef(value);
  const holder = useRef<HTMLDivElement>(null);
  const [generation, setGeneration] = useState(0);
  const [refocus, setRefocus] = useState(false);

  useEffect(() => {
    if (value === reported.current) {
      return;
    }
    reported.current = value;
    setRefocus(!!holder.current?.contains(document.activeElement));
    setGeneration((current) => current + 1);
  }, [value]);

  return (
    <div ref={holder} style={{ display: 'contents' }}>
      <RestrictedInput
        key={generation}
        {...rest}
        autoFocus={generation === 0 ? autoFocus : refocus}
        autoSelect={generation === 0 ? autoSelect : refocus}
        value={value}
        onChange={(next, event) => {
          reported.current = next;
          onChange?.(next, event);
        }}
      />
    </div>
  );
}
