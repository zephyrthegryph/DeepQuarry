// bun tools/wiki_live/publish.ts <RustyDream test run>/data/wiki_dump
// Validate every file before switching the viewer to a new export.
import { existsSync, readFileSync, renameSync, writeFileSync, cpSync } from "node:fs";
import { join, resolve, sep } from "node:path";

const root = resolve(import.meta.dir, "../..");
const dest = join(root, "data/wiki_dump");
const prev = dest + ".prev";
const src = resolve(process.argv[2] || "");
if (!process.argv[2] || src === dest || src.startsWith(dest + sep))
  throw new Error("Expected a separate wiki_dump directory");
const read = (file: string) =>
  JSON.parse(readFileSync(join(src, file), "utf8"));
const meta = read("wiki.json");
if (
  !meta.index?.length ||
  meta.index.length !== meta.articles ||
  !meta.readmes?.[""]
) {
  throw new Error("Incomplete wiki index or home page");
}
const ids = new Set();
for (const [n, row] of meta.index.entries()) {
  const data = read("articles/" + n + ".json");
  if (
    data.article?.id !== row[0] ||
    data.requested !== row[0] ||
    ids.has(row[0])
  ) {
    throw new Error("Unexpected wiki article at " + n);
  }
  ids.add(row[0]);
}
const stage = dest + ".staging-" + process.pid;
cpSync(src, stage, { recursive: true, force: false, errorOnExist: true });
// Source paths are resolved by /api/source. The reader needs only the index
// and folder text, including the generated tails of editable folders.
delete meta.sources;
delete meta.readme_sources;
writeFileSync(join(stage, 'wiki.json'), JSON.stringify(meta));
if (existsSync(prev)) renameSync(prev, prev + "-" + Date.now());
if (existsSync(dest)) renameSync(dest, prev);
try {
  renameSync(stage, dest);
} catch (error) {
  if (existsSync(prev) && !existsSync(dest)) renameSync(prev, dest);
  throw error;
}
console.log(
  "Published",
  ids.size,
  "articles and",
  Object.keys(meta.readmes).length,
  "folder pages",
);
