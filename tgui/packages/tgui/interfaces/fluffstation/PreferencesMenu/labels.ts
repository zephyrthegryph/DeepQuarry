// FluffAdd — user-facing names for character setup categories, groups and prefs (shared by the
// page renderer and the settings search).

export const titleCase = (s: string) =>
  s.replace(
    /(^|[_\s])([a-z])/g,
    (_, sep, ch) => (sep ? ' ' : '') + ch.toUpperCase(),
  );

// User-facing names for groups that don't pretty-print well via titleCase.
// titleCase("ooc_notes") yields "Ooc Notes" (looks wrong); titleCase("mind_body")
// yields "Mind Body" (should be "Mind & Body"). Keys match the `group` field
// emitted by tag_pref on the DM side.
export const GROUP_LABELS: Record<string, string> = {
  name: 'Name & Details',
  ooc_notes: 'OOC Notes',
  speech_verbs: 'Speech Verbs',
  starting_kit: 'Starting Kit',
  mind_body: 'Mind & Body',
  size_voice: 'Size & Voice',
  pai: 'pAI Card',
  nif: 'NIF',
  background: 'Background',
  shadekin: 'Shadekin',
  taste_smell: 'Taste & Smell',
  chassis: 'Cyborg Chassis',
  sensors: 'Suit Sensors',
  backup: 'Backup & Resleeving',
  capture: 'Capture Crystals',
  borg: 'Borgs',
};

export const labelForGroup = (key: string) =>
  GROUP_LABELS[key] ?? titleCase(key);

// User-facing names for prefs whose DM-side savefile_key is short/cryptic
// (h_style, s_tone, etc.) and whose display_label isn't set. titleCase("s_tone")
// produces "S Tone" which is unhelpful; this map fixes the common cases without
// requiring a DM-side touch on every pref. If a pref has display_label set on
// the DM side (item.label), that always wins.
export const PREF_KEY_LABELS: Record<string, string> = {
  skin_color: 'Skin Color',
  eyes_color: 'Eye Color',
  hair_color: 'Hair Color',
  grad_color: 'Gradient Color',
  facial_color: 'Facial Hair Color',
  h_style: 'Hair Style',
  f_style: 'Facial Hair Style',
  grad_style: 'Hair Gradient',
  ear_style: 'Ear Style',
  ear_secondary_style: 'Secondary Ear Style',
  ears_color1: 'Ear Color (Primary)',
  ears_color2: 'Ear Color (Secondary)',
  ears_color3: 'Ear Color (Tertiary)',
  ears_alpha: 'Ear Opacity',
  tail_style: 'Tail Style',
  tail_color1: 'Tail Color (Primary)',
  tail_color2: 'Tail Color (Secondary)',
  tail_color3: 'Tail Color (Tertiary)',
  tail_alpha: 'Tail Opacity',
  wing_style: 'Wing Style',
  wing_color1: 'Wing Color (Primary)',
  wing_color2: 'Wing Color (Secondary)',
  wing_color3: 'Wing Color (Tertiary)',
  wing_alpha: 'Wing Opacity',
  b_type: 'Blood',
  blood_color: 'Color',
  blood_reagents: 'Restored By',
  real_name: 'Name',
  nickname: 'Nickname',
  custom_say: 'Say',
  custom_whisper: 'Whisper',
  custom_ask: 'Ask',
  custom_exclaim: 'Exclaim',
  autohiss: 'Autohiss',
  birthplace: 'Birthplace',
  citizenship: 'Citizenship',
  home_system: 'Home System',
  religion: 'Religion',
  economic_status: 'Economic Status',
  med_record: 'Medical',
  sec_record: 'Security',
  gen_record: 'General',
  digitigrade: 'Digitigrade Legs',
  faction: 'Faction',
  preferred_language: 'Preferred Language',
  ooc_notes: 'General',
  ooc_notes_likes: 'Likes',
  ooc_notes_dislikes: 'Dislikes',
  ooc_notes_favs: 'Favorites',
  ooc_notes_maybes: 'Maybes',
  ooc_notes_style: 'Use Stylized Display',
  // The DM savefile_keys for OOC notes use CamelCase and one has a typo
  // ("OOC_Notes_Disikes"). Map every actual key emitted so the UI is consistent.
  OOC_Notes: 'General',
  OOC_Notes_Likes: 'Likes',
  OOC_Notes_Disikes: 'Dislikes',
  OOC_Notes_Maybes: 'Maybes',
  OOC_Notes_Favs: 'Favorites',
  OOC_Notes_System: 'Use Stylized Display',
  hair_style_name: 'Hair Style',
  facial_style_name: 'Facial Hair Style',
  grad_style_name: 'Hair Gradient',
  secondary_ears_alpha: 'Secondary Ear Opacity',
  preflang: 'Preferred Language',
  preview_loadout: 'Show Loadout in Preview',
  preview_job: 'Show Job in Preview',
  animations_toggle: 'Preview Animations',
  voice_freq: 'Voice Frequency',
  voice_sound: 'Voice Sound',
  custom_speech_bubble: 'Speech Bubble',
  custom_footstep: 'Footsteps',
  species_sound: 'Species Sounds',
  fuzzy: 'Fuzzy Rendering',
  offset_override: 'Override Pixel Offset',
  spawnpoint: 'Spawn Point',
  gender: 'Gender',
  resleeve_scan: 'Allow Resleeve Scan',
  mind_scan: 'Allow Mind Scan',
  capture_crystal: 'Use Capture Crystal',
  resleeve_lock: 'Lock Resleeve',
  auto_backup_implant: 'Auto Backup Implant',
  borg_petting: 'Allow Borg Petting',
  ignore_shoes: 'Ignore Shoes',
  sensorpref: 'Sensor Default',
  vore_taste: 'Taste',
  vore_smell: 'Smell',
  directory_gendertag: 'Gender',
  directory_sexualitytag: 'Sexuality',
  flicker_time: 'Flicker Time',
  flicker_color: 'Flicker Color',
  flicker_break_chance: 'Bulb Break Chance',
  flicker_distance: 'Flicker Distance',
  show_in_directory: 'Show in Vore Directory',
  directory_tag: 'Vore Tag',
  directory_erptag: 'ERP Tag',
  directory_ad: 'Directory Ad',
  pai_name: 'pAI Name',
  pai_description: 'Description',
  pai_role: 'Role',
  pai_ad: 'Ad Text',
  pai_comments: 'Comments',
  pai_eye_color: 'Eye Color',
  pai_chassis: 'Chassis',
  pai_emotion: 'Default Emotion',
  // Actual savefile_keys for pAI prefs are CamelCase (Pai_Name, Pai_Desc, etc.).
  Pai_Name: 'pAI Name',
  Pai_Desc: 'Description',
  Pai_Role: 'Role',
  Pai_Ad: 'Ad Text',
  Pai_Comments: 'Comments',
  Pai_EyeColor: 'Eye Color',
  Pai_Chassis: 'Chassis',
  Pai_Emotion: 'Default Emotion',
};

export const labelForKey = (key: string, override?: string | null) =>
  override ?? PREF_KEY_LABELS[key] ?? titleCase(key);

// Consolidated, shorter labels so all tabs fit on one row at the default window width.
// Keys match /datum/preference.category values written by tag_pref(). Categories without
// an override here fall back to titleCase(category).
export const CATEGORY_LABELS: Record<string, string> = {
  identity: 'Identity',
  factions: 'Factions',
  appearance: 'Looks',
  // Renamed from "Body" so the new Mind & Body specialty tab can own that word; the
  // size_voice category is really size sliders + voice prefs, "Size" is closer anyway.
  size_voice: 'Size',
  loadout: 'Loadout',
  occupation: 'Jobs',
  traits: 'Traits',
  mind_body: 'Mind & Body',
  preferences: 'Preferences',
  game: 'Game',
  misc: 'Misc',
};

export const labelForCategory = (key: string) =>
  CATEGORY_LABELS[key] ?? titleCase(key);
