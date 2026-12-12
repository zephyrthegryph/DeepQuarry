import { useBackend } from 'tgui/backend';
import { Button, LabeledList, Section } from 'tgui-core/components';
import type { ShuttleControlActions } from '../generated/ShuttleControl';
import { ShuttleControlSharedShuttleControls } from './ShuttleControlSharedShuttleControls';
import { ShuttleControlSharedShuttleStatus } from './ShuttleControlSharedShuttleStatus';
import type { Data } from './types';

export const ShuttleControlConsoleDefault = (props) => {
  const { act, data } = useBackend<Data, ShuttleControlActions>();
  const { helm } = data;
  return (
    <>
      <ShuttleControlSharedShuttleStatus />
      <ShuttleControlSharedShuttleControls />
      {helm && (
        <Section title={helm.manual ? 'Manual flight' : 'Flight controls'}>
          <div>{helm.telemetry}</div>
          {data.shuttle_state === 'in_transit' ? (
            <>
              {helm.occupied && <div>Another pilot has the helm.</div>}
              {(['left', 'thrust', 'right', 'brake', 'dock'] as const).map(
                (command) => (
                  <Button
                    key={command}
                    disabled={!!helm.occupied}
                    onClick={() => act('helm_control', { command })}
                  >
                    {
                      {
                        left: 'Turn left',
                        thrust: 'Thrust',
                        right: 'Turn right',
                        brake: 'Brake',
                        dock: 'Dock assist',
                      }[command]
                    }
                  </Button>
                ),
              )}
              <div>Turn and thrust coast. Brake stops both.</div>
            </>
          ) : (
            <Button
              disabled={!data.can_launch}
              onClick={() => act('helm_launch')}
            >
              Launch manually
            </Button>
          )}
        </Section>
      )}
    </>
  );
};

export const ShuttleControlConsoleMulti = (props: {
  destination_name: string;
}) => {
  const { act, data } = useBackend<Data, ShuttleControlActions>();
  const { can_cloak, can_pick, legit, cloaked } = data;
  return (
    <>
      <ShuttleControlSharedShuttleStatus />
      <Section title="Multishuttle Controls">
        <LabeledList>
          {(can_cloak && (
            <LabeledList.Item label={legit ? 'ATC Inhibitor' : 'Cloaking'}>
              <Button
                selected={cloaked}
                icon={cloaked ? 'eye' : 'eye-o'}
                onClick={() => act('toggle_cloaked')}
              >
                {cloaked ? 'Enabled' : 'Disabled'}
              </Button>
            </LabeledList.Item>
          )) ||
            ''}
          <LabeledList.Item label="Current Destination">
            <Button
              icon="taxi"
              disabled={!can_pick}
              onClick={() => act('pick')}
            >
              {props.destination_name}
            </Button>
          </LabeledList.Item>
        </LabeledList>
      </Section>
      <ShuttleControlSharedShuttleControls />
    </>
  );
};

export const ShuttleControlConsoleExploration = (props) => {
  const { act, data } = useBackend<Data, ShuttleControlActions>();
  const { can_pick, destination_name, fuel_usage, fuel_span, remaining_fuel } =
    data;
  return (
    <>
      <ShuttleControlSharedShuttleStatus engineName="Engines" />
      <Section title="Jump Controls">
        <LabeledList>
          <LabeledList.Item label="Current Destination">
            <Button
              icon="taxi"
              disabled={!can_pick}
              onClick={() => act('pick')}
            >
              {destination_name}
            </Button>
          </LabeledList.Item>
          {(fuel_usage && (
            <>
              <LabeledList.Item label="Est. Delta-V Budget" color={fuel_span}>
                {remaining_fuel} m/s
              </LabeledList.Item>
              <LabeledList.Item label="Avg. Delta-V Per Maneuver">
                {fuel_usage} m/s
              </LabeledList.Item>
            </>
          )) ||
            ''}
        </LabeledList>
      </Section>
      <Section title="Expedition Assignment">
        {data.expedition ? (
          <LabeledList>
            <LabeledList.Item label="Destination">
              {data.expedition.name}
            </LabeledList.Item>
            <LabeledList.Item label="Objective">
              {data.expedition.objective}
            </LabeledList.Item>
            <LabeledList.Item label="Progress">
              {data.expedition.progress}
            </LabeledList.Item>
          </LabeledList>
        ) : (
          <Button
            icon="map-marked-alt"
            disabled={!data.can_plot_expedition}
            onClick={() => act('plot_expedition')}
          >
            Plot Dynamic Expedition
          </Button>
        )}
      </Section>
      <ShuttleControlSharedShuttleControls />
    </>
  );
};
