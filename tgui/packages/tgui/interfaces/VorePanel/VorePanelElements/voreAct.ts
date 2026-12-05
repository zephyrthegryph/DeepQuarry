import { createContext, useContext } from 'react';
import { useBackend } from 'tgui/backend';

/** Sends one action of the vore preference buttons. */
export type VoreAct = (action: string, payload?: Record<string, unknown>) => void;

/**
 * Where the preference buttons send their action. The Vore Panel's own window answers them directly (no provider);
 * the Vore tab of character setup provides one that wraps the action for the preferences window.
 */
export const VoreActContext = createContext<VoreAct | null>(null);

export const useVoreAct = (): VoreAct => {
  const { act } = useBackend();
  return useContext(VoreActContext) ?? act;
};
