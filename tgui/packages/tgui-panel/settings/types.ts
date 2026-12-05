import * as z from 'zod/mini';
import type { ChatPages } from '../chat/types';

const viewSchema = z.object({
  activeTab: z.string(),
  visible: z.boolean(),
});

export const settingsSchema = z.object({
  adminMusicVolume: z.number(),
  initialized: z.boolean(),
  logEnable: z.boolean(),
  logLimit: z.number(),
  logLineCount: z.number(),
  logRetainRounds: z.number(),
  storedTypes: z.record(z.string(), z.boolean()),
  ttsCategories: z.record(z.string(), z.boolean()),
  ttsVoice: z.string(),
  version: z.number(),
  view: viewSchema,
});

export type SettingsState = z.infer<typeof settingsSchema>;

// Full exported settings with chatpages
export interface ExportedSettings extends SettingsState, ChatPages {}
