// Dynamic answers replace by default. Only declared sparse maps carry entries
// between revisions. Never recursively merge records: a deletion inside an
// editor, inventory or permission record must take effect immediately.
type Data = Record<string, unknown>;
type Policy = {
  scope: string[];
  maps: string[];
  sparse: string[];
};

const policies = new Map<string, Policy>([
  [
    'PreferencesMenu',
    {
      scope: ['catalog_cache_key', 'structure_version'],
      maps: [
        'current_values',
        'color_links',
        'category_patch',
        'editor_versions',
      ],
      sparse: ['editor_data', 'editor_static_patch'],
    },
  ],
]);

function record(value: unknown): Data {
  return value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Data)
    : {};
}

export function materializePublication(
  name: string | undefined,
  previous: Data,
  incoming: Data,
): Data {
  const result = { ...incoming };
  const policy = name && policies.get(name);
  if (
    !policy ||
    policy.scope.some(
      (key) => incoming[key] == null || incoming[key] !== previous[key],
    )
  )
    return result;
  for (const key of [...policy.maps, ...policy.sparse]) {
    const prior = record(previous[key]);
    const patch = record(incoming[key]);
    let merged = prior;
    for (const [field, value] of Object.entries(patch)) {
      if (value === null && policy.sparse.includes(key)) continue;
      if (Object.hasOwn(prior, field) && prior[field] === value) continue;
      if (merged === prior) merged = { ...prior };
      Object.defineProperty(merged, field, {
        value,
        enumerable: true,
        configurable: true,
        writable: true,
      });
    }
    if (previous[key] !== undefined || incoming[key] !== undefined)
      result[key] = merged;
  }
  if (name === 'PreferencesMenu') {
    const gone = new Set([
      ...(Array.isArray(previous.gone_categories)
        ? previous.gone_categories
        : []),
      ...(Array.isArray(incoming.gone_categories)
        ? incoming.gone_categories
        : []),
    ]);
    if (gone.size) {
      const pages = { ...record(result.category_patch) };
      for (const key of gone) delete pages[key];
      result.category_patch = pages;
      result.gone_categories = [...gone];
    }
    // Retain a catalog only while its version still matches. A version
    // announcement is not delivery of the corresponding catalog.
    const catalogs = record(result.editor_static_patch);
    for (const [key, version] of Object.entries(
      record(incoming.editor_versions),
    )) {
      if (
        record(previous.editor_versions)[key] !== version &&
        !record(incoming.editor_static_patch)[key] &&
        catalogs[key]
      ) {
        if (result.editor_static_patch === catalogs)
          result.editor_static_patch = { ...catalogs };
        delete record(result.editor_static_patch)[key];
      }
    }
    if (
      incoming.character_preview_version ===
        previous.character_preview_version &&
      !incoming.character_preview_assets &&
      previous.character_preview_assets
    )
      result.character_preview_assets = previous.character_preview_assets;
  }
  return result;
}
