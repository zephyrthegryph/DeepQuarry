import type { GameConnectedPayload } from 'tgui-panel/game/types';
import {
  chatlogApiEndpointAtom,
  databaseBackendEnabledAtom,
  databaseStoredRoundsAtom,
  roundIdAtom,
  staffFiltersAtom,
} from '../../game/atoms';
import { store } from '../store';

export function connected(payload: GameConnectedPayload) {
  store.set(staffFiltersAtom, !!payload.staff_filters);
  store.set(roundIdAtom, payload.round_id);
  store.set(databaseBackendEnabledAtom, payload.chatlog_db_backend);
  store.set(chatlogApiEndpointAtom, payload.chatlog_api_endpoint);
  store.set(databaseStoredRoundsAtom, payload.chatlog_stored_rounds);
}
