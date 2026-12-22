import { useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import {
  Box,
  Button,
  Input,
  NoticeBox,
  Section,
  Stack,
} from 'tgui-core/components';
import type {
  PortExchangeActions,
  PortExchangeData,
} from './generated/PortExchange';

export const PortExchange = () => {
  const { act, data } = useBackend<PortExchangeData, PortExchangeActions>();
  const [query, setQuery] = useState('');
  const [wanted, setWanted] = useState(false);
  const { balance, status, token, offer, funds } = data;
  const purchase = (sku: string, price: number) =>
    act('purchase', { sku, price, token });
  const rows = data.products.filter(
    (item) =>
      (!wanted || item.bid > 0) &&
      item.name.toLowerCase().includes(query.trim().toLowerCase()),
  );

  return (
    <Window width={610} height={660}>
      <Window.Content>
        <Stack vertical fill>
          <Stack.Item>
            <Section
              title={data.merchant}
              buttons={<Box color="good">{balance} credits available</Box>}
            >
              {status && <NoticeBox>{status}</NoticeBox>}
              <Stack align="center">
                <Stack.Item grow>
                  <Box color="label">
                    {data.delivery} · Merchant funds {funds} cr
                  </Box>
                </Stack.Item>
                <Stack.Item>
                  <Button selected={wanted} onClick={() => setWanted(!wanted)}>
                    Wanted goods
                  </Button>
                </Stack.Item>
                <Stack.Item>
                  <Input
                    placeholder="Find an item"
                    value={query}
                    onChange={setQuery}
                  />
                </Stack.Item>
              </Stack>
            </Section>
          </Stack.Item>
          <Stack.Item grow>
            <Section fill scrollable>
              {!rows.length && <Box color="label">No matching items.</Box>}
              {rows.map(({ sku, name, price, bid, count }) => (
                <Stack key={sku} align="center" mb={0.5}>
                  <Stack.Item grow>
                    <Box color={count ? 'white' : 'label'}>{name}</Box>
                  </Stack.Item>
                  <Stack.Item width="7em">
                    <Box color={count === 1 ? 'average' : 'label'}>
                      {count ? `${count} in stock` : 'Sold out'}
                    </Box>
                  </Stack.Item>
                  <Stack.Item width="8em">
                    <Box color="good">{bid > 0 && `Pays ${bid} cr`}</Box>
                  </Stack.Item>
                  <Stack.Item width="9em">
                    <Button
                      fluid
                      disabled={!!status || !count || balance < price}
                      onClick={() => purchase(sku, price)}
                    >
                      {count ? `Buy · ${price} cr` : 'Unavailable'}
                    </Button>
                  </Stack.Item>
                </Stack>
              ))}
            </Section>
          </Stack.Item>
          {!!data.services.length && (
            <Stack.Item>
              <Section title="Services">
                {data.services.map(({ sku, name, price, reason, token: target }) => (
                  <Stack key={sku} align="center">
                    <Stack.Item grow>
                      {name}
                      {reason && <Box color="label">{reason}</Box>}
                    </Stack.Item>
                    <Stack.Item width="9em">
                      <Button
                        fluid
                        disabled={!!status || !!reason || balance < price}
                        onClick={() => act('purchase', { sku, price, token: target })}
                      >
                        Order · {price} cr
                      </Button>
                    </Stack.Item>
                  </Stack>
                ))}
              </Section>
            </Stack.Item>
          )}
          <Stack.Item>
            <Section
              title="Sell from active hand"
              buttons={
                <Button
                  color="good"
                  disabled={!!status || !offer || funds < offer}
                  onClick={() => act('sell', { token, price: offer })}
                >
                  {offer ? `Sell · ${offer} cr` : 'No offer'}
                </Button>
              }
            >
              {data.held ||
                'Hold an intact item from Wanted goods. Split stacks into singles.'}
              {offer > funds && (
                <Box color="average">Merchant cannot afford this item.</Box>
              )}
            </Section>
          </Stack.Item>
        </Stack>
      </Window.Content>
    </Window>
  );
};
