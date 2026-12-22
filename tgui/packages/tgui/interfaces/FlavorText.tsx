// Set Flavour Text — structured TGUI.

import { useBackend } from 'tgui/backend';
import { Label } from 'tgui/components/Label';
import { Window } from 'tgui/layouts';
import { Button, Section, Stack } from 'tgui-core/components';
import { EmptyState } from './common/EmptyState';
import type { FlavorTextActions, FlavorTextData } from './generated/FlavorText';

export const FlavorText = () => {
  const { data, act } = useBackend<FlavorTextData, FlavorTextActions>();
  const { parts } = data;
  return (
    <Window hideStatus width={560} height={500} title="Update Flavour Text">
      <Window.Content scrollable>
        <Section
          title="Update Flavour Text"
          buttons={
            <Button color="good" onClick={() => act('done')} icon="check">
              Done
            </Button>
          }
        >
          <Stack vertical>
            {parts.map((p) => (
              <Stack.Item key={p.key}>
                <Stack>
                  <Stack.Item basis="80px">
                    <Button
                      fluid
                      compact
                      onClick={() => act('edit', { key: p.key })}
                    >
                      {p.label}
                    </Button>
                  </Stack.Item>
                  <Stack.Item grow>
                    {p.preview ? (
                      <Label>{p.preview}</Label>
                    ) : (
                      <EmptyState>(not set)</EmptyState>
                    )}
                  </Stack.Item>
                </Stack>
              </Stack.Item>
            ))}
          </Stack>
        </Section>
      </Window.Content>
    </Window>
  );
};
