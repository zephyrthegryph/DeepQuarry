import { Provider, useAtomValue } from 'jotai';
import { configAtom, store } from './events/store';
import { GenericWarmup } from './GenericWarmup';
import { LobbyViews } from './interfaces/LobbyMenu/LobbyViews';
import { RoutedComponent } from './routes';

export function App() {
  return (
    <Provider store={store}>
      <GenericWarmup />
      <RoutedComponent />
      <LobbySurface />
    </Provider>
  );
}

function LobbySurface() {
  const config = useAtomValue(configAtom);
  return config.interface?.name === 'LobbyMenu' ? <LobbyViews /> : null;
}
