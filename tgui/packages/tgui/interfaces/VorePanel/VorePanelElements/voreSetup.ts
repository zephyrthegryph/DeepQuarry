import { createContext, useContext } from 'react';

/**
 * Setup mode: the panel edits the character creator's belly setup body (the slot's bellies), not a body in a round. What needs a
 * body in the round (contents, prey, the captured souls, size, the belly overlay preview) is hidden; the server refuses it too.
 */
export const VoreSetupContext = createContext(false);

export const useVoreSetup = (): boolean => useContext(VoreSetupContext);
