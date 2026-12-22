import { createContext } from 'react';

import type { LobbyContextType } from './types';

export const LobbyContext = createContext<LobbyContextType>({
  uiVolume: 100,
  animationsDisabled: false,
  animationsFinished: false,
});
