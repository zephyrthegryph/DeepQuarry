import { createContext } from 'react';

import type { LobbyContextType } from './types';

export const LobbyContext = createContext<LobbyContextType>({
  audioDisabled: false,
  animationsDisabled: false,
  animationsFinished: false,
});
