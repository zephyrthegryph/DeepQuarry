#!/usr/bin/env bash
# Dumps every station wiki page from the real game into data/wiki_dump/ (gitignored): wiki.json (index, readmes, commit) and
# articles/<n>.json, each exactly what the StationWiki window is sent (wiki_window_data). Runs the focused test dq_wiki_dump (about 6 min).
#   bash tools/wiki_dump.sh
# View it with the live viewer: bun tools/wiki_live/server.ts [port]
set -euo pipefail
cd "$(dirname "$0")/.."

# Keep the last good dump until this one is written, so the viewer never loses its pages to a failed run.
rm -rf data/wiki_dump.prev
[ -d data/wiki_dump ] && mv data/wiki_dump data/wiki_dump.prev
restore() { [ -f data/wiki_dump/wiki.json ] || { rm -rf data/wiki_dump; [ -d data/wiki_dump.prev ] && mv data/wiki_dump.prev data/wiki_dump; }; }
trap restore EXIT
# --force: the focused runner refuses identical arguments on an unchanged tree, but a dump should always be rerunnable.
DQ_SLOTS_DM_COMPILE=1 DQ_SLOTS_TEST_WORLD=1 DQ_SLOTS_CARGO=1 bash tools/dq_focused_test.sh --force /datum/unit_test/dq_wiki_dump
[ -f data/wiki_dump/wiki.json ] || { echo "wiki_dump: the test passed but wrote no data/wiki_dump/wiki.json" >&2; exit 1; }
# Stamp the commit the dump was made from.
sha=$(git rev-parse --short HEAD 2>/dev/null || echo unknown)
dirty=""; [ -n "$(git status --porcelain -- code 2>/dev/null)" ] && dirty="+local changes"
bun -e '
	const fs = require("node:fs");
	const p = "data/wiki_dump/wiki.json";
	const j = JSON.parse(fs.readFileSync(p, "utf8"));
	j.commit = process.argv[1];
	fs.writeFileSync(p, JSON.stringify(j));
' "$sha$dirty"
count=$(ls data/wiki_dump/articles | wc -l)
bytes=$(cat data/wiki_dump/wiki.json data/wiki_dump/articles/*.json | wc -c)
echo "wiki_dump: $count article(s), $bytes bytes in data/wiki_dump/ (commit $sha$dirty)"

rm -rf data/wiki_dump.prev
echo "wiki_dump: view it with: bun tools/wiki_live/server.ts 5310"
