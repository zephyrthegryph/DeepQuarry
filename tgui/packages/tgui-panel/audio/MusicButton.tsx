import { useAtom, useAtomValue } from 'jotai';
import { Button } from 'tgui-core/components';
import { playingAtom, visibleAtom } from './atoms';

/** The music player's button in the chat's tab row: there only while music plays. */
export function MusicButton() {
  const playing = useAtomValue(playingAtom);
  const [visible, setVisible] = useAtom(visibleAtom);
  if (!playing) {
    return null;
  }
  return (
    <Button
      selected={visible}
      icon="music"
      tooltip="Music player"
      tooltipPosition="bottom-start"
      onClick={() => setVisible((v) => !v)}
    />
  );
}
