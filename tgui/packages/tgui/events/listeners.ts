import { loadStyleSheet } from 'common/assets';
import { EventBus } from 'tgui-core/eventbus';
import { warmChunkPublicPath } from '../chunkPublicPath';
import { handleLoadAssets } from './handlers/assets';
import {
  acknowledgePayloadChunk,
  oversizePayloadResponse,
} from './handlers/chunking';
import { openShell, reserveShell } from './handlers/navigation';
import { ping } from './handlers/ping';
import { auditIdle, suspend } from './handlers/suspense';
import { update } from './handlers/update';
import { commandResult } from './snapshot';
import { store } from './store';

/**
 * A string/handler map.
 * Ideally, these reference a function named after the respective event type.
 */
const listeners = {
  // Assets
  'asset/mappings': handleLoadAssets,
  'asset/stylesheet': loadStyleSheet,
  // Connection-local lobby operations
  'session/standby': reserveShell,
  'session/open': openShell,
  'session/idle': auditIdle,
  'command/result': (payload: unknown) => commandResult(store, payload),
  // Standard window events
  ping,
  suspend,
  update,
  'chunk/warm': warmChunkPublicPath,
  // Chunking
  oversizePayloadResponse,
  acknowledgePayloadChunk,
} as const;

export const bus = new EventBus(listeners);
