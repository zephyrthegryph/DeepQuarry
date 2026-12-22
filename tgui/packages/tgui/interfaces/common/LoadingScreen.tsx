import { useContext, useEffect, useState } from 'react';
import { Button, Dimmer, Stack } from 'tgui-core/components';
import { EmbeddedContext } from '../../embedded';

/** Read-only recovery screen for a delayed request.
 *
 * @usage
 * ```tsx
 * /// rest of the component
 * return (
 * ///... content to overlay
 * {!!loading && <LoadingScreen />}
 * /// ... content to overlay
 * );
 * ```
 * OR
 * ```tsx
 * return (
 * {loading ? <LoadingScreen /> : <ContentToHide />}
 * )
 * ```
 */
export const LoadingScreen = (props) => {
  return (
    <Dimmer>
      <Stack align="center" fill justify="center" vertical>
        <Stack.Item>Waiting for window data…</Stack.Item>
        {props.generation && <SnapshotRetry generation={props.generation} />}
      </Stack>
    </Dimmer>
  );
};

/** A read-only action. Retrying an actual job selection or a save is never safe. */
export function SnapshotRetry({ generation }: { generation?: number }) {
  const embedded = useContext(EmbeddedContext);
  const [waiting, setWaiting] = useState(true);
  useEffect(() => {
    if (!waiting) return;
    const timer = setTimeout(() => setWaiting(false), 3000);
    return () => clearTimeout(timer);
  }, [waiting]);
  if (!generation || waiting) return null;
  return (
    <Button
      icon="rotate"
      onClick={() => {
        setWaiting(true);
        if (embedded) embedded.send('snapshot/resync', { generation });
        else Byond.sendMessage('snapshot/resync', { generation });
      }}
    >
      Refresh data
    </Button>
  );
}
