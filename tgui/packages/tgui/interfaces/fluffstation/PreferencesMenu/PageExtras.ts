import { createContext, type ReactNode } from 'react';

/// What a full-height page (the Loadout tab) holds besides its one big editor: the other groups of the page (the suit sensors, the NIF),
/// which that editor places itself (under its slots).
export const PageExtrasContext = createContext<ReactNode>(null);
