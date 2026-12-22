import type { PrefEditorTraitPickerStatic } from '../../../generated/_schemas';

type Catalog = PrefEditorTraitPickerStatic['all_traits'];
export type TraitChoice = { path: string; label: string; rank: number };
export type TraitGroup = {
  name: string;
  multiple: boolean;
  choices: TraitChoice[];
};

// These names are presentation only. The saved value is always the original
// path from the server's bucket, including for older multi-selection saves.
const variants = new Map<string, [string, string, number]>();
function series(name: string, ...labels: string[]) {
  const group = name.toLowerCase();
  labels.forEach((full, i) => {
    const lower = full.toLowerCase();
    let label = full;
    if (lower === group || full === 'Photoresistant') label = 'Standard';
    else if (full === 'Radiation Immunity') label = 'Immunity';
    else if (lower.startsWith(group + ' of '))
      label = full.slice(name.length + 4);
    else if (lower.startsWith(group))
      label = full.slice(name.length).replace(/^[,: ]+/, '');
    else if (lower.endsWith(' ' + group))
      label = full.slice(0, -name.length - 1);
    variants.set(full, [name, label, i]);
  });
}

series('Strength', 'High Strength', 'Inhuman Strength');
series('Attacks', 'Strong Attacks', 'Crushing Attacks', 'Shredding Attacks');
series('Lightweight', 'Lesser Lightweight', 'Lightweight');
series('Aquatic', 'Aquatic', 'Aquatic 2');
series('Photoresistance', 'Photoresistant', 'Photoresistance, Major');
series(
  'Radiation Resistance',
  'Radiation Resistance',
  'Radiation Resistance, Major',
  'Radiation Immunity',
);
series(
  'Loneliness Vulnerability',
  'Minor loneliness vulnerability',
  'Major loneliness vulnerability',
);
series(
  'Filling',
  'Barely Filling',
  'Slightly Filling',
  'Highly Filling',
  'Extremely Filling',
);
series(
  'Liver',
  ...[
    'Air',
    'Lilies',
    'Tulips',
    'Unremarkableness',
    'Iron',
    'Steel',
    'Durasteel',
  ].map((v) => 'Liver of ' + v),
);
series(
  'Metabolism',
  'Metabolism, Slow',
  'Metabolism, Fast',
  'Metabolism, Apex',
  'Metabolism, Singularity',
);
series(
  'Breather',
  'Phoron Breather',
  'Nitrogen Breather',
  'Methane Breather',
  'Carbon Dioxide Breather',
);
series(
  'Climber',
  'Climber, Amateur',
  'Climber, Natural',
  'Climber, Professional',
);
series('Blood Volume', 'Blood Volume, High', 'Blood Volume, Very High');
series(
  'Allergen Reaction',
  'Allergen Reaction: Reduced Intensity',
  'Allergen Reaction: Increased Intensity',
);

const levels = [
  'Slight',
  'Minor',
  'Standard',
  'Moderate',
  'Strong',
  'Heavy',
  'Major',
  'Greater',
  'Extreme',
  'Obligate',
];
const suffix = new RegExp('^(.+), (' + levels.join('|') + ')$');
const prefix = /^(Major|Extreme) (.+)$/;

function variant(name: string): [string, string, number, boolean?] {
  const exact = variants.get(name);
  if (exact) return exact;
  const multi =
    /^(Addiction|Food Preference|Allergy|Allergy Reaction|Phobia)(?: - |: )(.+)$/.exec(
      name,
    );
  if (multi) return [multi[1], multi[2], 0, true];
  const subtype =
    /^((?:Xenochimera: )?(?:Autohiss|Temp\. Adapted)|Body Temp\.|Xenomorph Hybrid|Special Attack|Colorblindness)(?: \(|, |: )(.+?)\)?$/.exec(
      name,
    );
  if (subtype) return [subtype[1], subtype[2], 0];
  const tail = suffix.exec(name);
  if (tail) return [tail[1], tail[2], levels.indexOf(tail[2])];
  const head = prefix.exec(name);
  if (head) return [head[2], head[1], levels.indexOf(head[1])];
  return [name, 'Standard', levels.indexOf('Standard')];
}

export function traitGroups(
  paths: string[],
  selected: string[],
  catalog: Catalog,
) {
  const groups = new Map<string, TraitGroup>();
  for (const path of new Set([...paths, ...selected])) {
    const meta = catalog[path];
    if (!meta) continue;
    const [name, label, rank, multiple = false] = variant(meta.name);
    const group = groups.get(name) ?? {
      name,
      multiple,
      choices: [] as TraitChoice[],
    };
    group.choices.push({ path, label, rank });
    groups.set(name, group);
  }
  for (const group of groups.values())
    group.choices.sort((a, b) => a.rank - b.rank);
  return [...groups.values()];
}
