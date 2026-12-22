// FluffAdd — wire shape for the new auto-rendered Character Setup window.
// Mirrors /datum/preference_middleware/character_setup.get_ui_data() on the DM side.

import type { PreferencesMenuData } from '../../generated/PreferencesMenu';

export type PrefWidgetKind =
  | 'auto'
  | 'text'
  | 'longtext'
  | 'number'
  | 'slider'
  | 'boolean'
  | 'color'
  | 'dropdown'
  | 'radio'
  | 'thumbgrid'
  | 'multi'
  | 'palette'
  | 'editor'
  | 'hidden';

export type PrefWidgetItem = {
  type: 'widget';
  key: string;
  /// Optional UI-side label override. When null the auto-renderer titleCases the key.
  label?: string | null;
  widget: PrefWidgetKind;
  value?: unknown;
  props: Record<string, unknown>;
  choices?: string[] | Record<string, string>;
  thumbnails?: Record<string, PrefThumbnail>;
};

/// One sprite of a layered thumbnail, bottom first. `color` "skin" is the character's skin colour, filled in by the page.
export type ThumbLayer = {
  icon: string;
  icon_state: string;
  color?: string | null;
  /// How the colour tints the sprite: "multiply" (the default) or "add", as the species' body does.
  blend?: 'multiply' | 'add';
};

export type PrefThumbnail = {
  icon?: string;
  icon_state?: string;
  /// Drawn instead of icon/icon_state: the character's body (None, Normal and Digitigrade legs).
  layers?: ThumbLayer[];
  /// On the None entry: its layers sit under every other style's sprite, so each option shows on the body.
  base?: number | boolean;
  /// A hair sprite this thumbnail (a hair gradient) is drawn on.
  hair_icon?: string;
  hair_state?: string;
  /// Colour channels this style draws.
  channels?: number;
  /// This tail style is a taur body.
  taur?: number;
};

export type PrefEditorItem = {
  type: 'editor';
  key: string;
  sort_order: number;
  display_name: string | null;
};

export type PrefGroupItem = PrefWidgetItem | PrefEditorItem;

export type PrefGroup = {
  group: string;
  items: PrefGroupItem[];
};

export type PrefCategory = {
  category: string;
  groups: PrefGroup[];
};

export type CharacterPreviewAssets = {
  south?: string;
  north?: string;
  east?: string;
  west?: string;
  bg?: string;
};

export type CharacterSetupData = {
  active_slot?: number;
  persistence?: 'memory' | 'unreadable' | 'failed' | 'available';
  preview_mode?: boolean | number;
  saved_notification?: boolean;
  pref_categories?: PrefCategory[];
  category_index?: string[];
  category_patch?: Record<string, PrefCategory>;
  /// Tabs this window asked for that have no page for the player: dropped, never asked for again.
  gone_categories?: string[];
  open_category?: string;
  catalog_cache_key?: string;
  structure_version?: number;
  current_values?: Record<string, unknown>;
  /// Linkable pref key -> the palette slot it follows ("" = its own colour).
  color_links?: Record<string, string>;
  editor_data?: PreferencesMenuData['editor_data'];
  /// A shared catalog is versioned by its cache key (string), a per-player one by a counter.
  editor_versions?: PreferencesMenuData['editor_versions'];
  /// Bumped server-side when the preview changes; the frames ship only when this window's copy is older.
  character_preview_version?: number;
  editor_static_patch?: PreferencesMenuData['editor_static_patch'];
  character_preview_background?: string;
  /// Each authorized direction carries either a bounded layer recipe or PNG.
  character_preview_assets?: CharacterPreviewAssets;
};
