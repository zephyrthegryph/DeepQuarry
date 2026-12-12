import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import type { ShuttleControlActions } from '../generated/ShuttleControl';
import {
  ShuttleControlConsoleDefault,
  ShuttleControlConsoleExploration,
  ShuttleControlConsoleMulti,
} from './ShuttleControlConsoleTypes';
import { ShuttleControlConsoleWeb } from './ShuttleControlConsoleWeb';
import type { Data } from './types';

export const ShuttleControl = (props) => {
  const { data } = useBackend<Data, ShuttleControlActions>();
  const { subtemplate, destination_name } = data;
  return (
    <Window
      width={470}
      height={subtemplate === 'ShuttleControlConsoleWeb' || data.helm ? 560 : 370}
    >
      <Window.Content>
        {(subtemplate === 'ShuttleControlConsoleDefault' && (
          <ShuttleControlConsoleDefault />
        )) ||
          (subtemplate === 'ShuttleControlConsoleMulti' && (
            <ShuttleControlConsoleMulti destination_name={destination_name!} />
          )) ||
          (subtemplate === 'ShuttleControlConsoleExploration' && (
            <ShuttleControlConsoleExploration />
          )) ||
          (subtemplate === 'ShuttleControlConsoleWeb' && (
            <ShuttleControlConsoleWeb />
          ))}
      </Window.Content>
    </Window>
  );
};
