import { Helm } from './Helm';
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
      width={data.helm ? 768 : 470}
      height={
        data.helm ? 588 : subtemplate === 'ShuttleControlConsoleWeb' ? 560 : 370
      }
    >
      <Window.Content>
        {data.helm ? (
          <Helm helm={data.helm} />
        ) : (
          (subtemplate === 'ShuttleControlConsoleDefault' && (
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
          ))
        )}
      </Window.Content>
    </Window>
  );
};
