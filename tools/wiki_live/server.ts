// Live viewer for the Station Wiki: bun tools/wiki_live/server.ts [port]   (default 5310; assets rebuilt on source changes)
// Bundles the CURRENT interfaces/StationWiki.tsx and its styles from source (client.tsx is the backend shim, route.ts the hash routing), with the real compiled tgui CSS. Pages come from data/wiki_dump/ when it exists
// (published by tools/wiki_live/publish.ts); otherwise from the StationWiki test fixture, which has one article.
// It is also the wiki's text editor: /api/source and /api/save (api.ts) read and write the page's string in the game source, in this worktree only.
import { existsSync, readFileSync, watch } from "node:fs";
import { join } from "node:path";
import { handleApi } from "./api";
import { buildCss, buildJs, faDir, pageHtml, repo } from "./lib";

const port = Number(process.argv[2] ?? 5310);
const dumpDir = process.env.WIKI_DUMP ?? join(repo, "data", "wiki_dump");
/** The dump to serve: publish.ts keeps the last one as wiki_dump.prev while it writes a new one, so serve that meanwhile. */
function liveDump(): string {
  if (existsSync(join(dumpDir, "wiki.json"))) return dumpDir;
  const prev = `${dumpDir}.prev`;
  return existsSync(join(prev, "wiki.json")) ? prev : dumpDir;
}
const fixturePath = join(
  repo,
  "tgui/packages/tgui/interfaces/__fixtures__/windows/StationWiki.json",
);
const type = (p: string) =>
  p.endsWith(".css")
    ? "text/css"
    : p.endsWith(".json")
      ? "application/json"
      : "application/octet-stream";

function fixtureResponse(path: string): Response | null {
  const f = JSON.parse(readFileSync(fixturePath, "utf8"));
  if (path === "wiki.json")
    return Response.json({
      index: f.index,
      readmes: f.readmes,
      generated: "fixture",
    });
  const n = Number(path.match(/^articles\/(\d+)\.json$/)?.[1] ?? NaN);
  const id = f.index[n]?.[0];
  if (id === undefined) return null;
  return Response.json(
    id === f.article.id
      ? { requested: id, article: f.article }
      : { requested: id, article: null },
  );
}

// Compile once before listening. Keep serving the last successful pair
// while the editor or the shared in-game renderer is being rebuilt.
async function bundle() {
  const [js, css] = await Promise.all([buildJs(true), buildCss("compressed")]);
  if (js.startsWith("document.body.innerText")) throw new Error(js);
  return { js, css };
}
let assets = await bundle();
let timer: ReturnType<typeof setTimeout>;
let revision = 0;
for (const dir of [import.meta.dir, join(repo, "tgui/packages/tgui")]) {
  watch(dir, { recursive: true }, (_, name) => {
    if (!name || !/\.(tsx?|scss)$/.test(name) || name.includes("node_modules"))
      return;
    const current = ++revision;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        const next = await bundle();
        if (revision === current) assets = next;
      } catch (error) {
        console.error("Wiki bundle rebuild failed", error);
      }
    }, 250);
  });
}

Bun.serve({
  hostname: "127.0.0.1",
  port,
  async fetch(req, server) {
    const api = await handleApi(req, server.requestIP(req)?.address, repo);
    if (api) return api;
    const path = decodeURIComponent(new URL(req.url).pathname).replace(
      /^\/+/,
      "",
    );
    if (path === "app.css")
      return new Response(assets.css, {
        headers: { "content-type": "text/css" },
      });
    if (path === "app.js")
      return new Response(assets.js, {
        headers: { "content-type": "text/javascript" },
      });
    if (path === "fa/all.min.css")
      return new Response(Bun.file(join(faDir, "css", "all.min.css")), {
        headers: { "content-type": "text/css" },
      });
    if (/^fa\/[\w.-]+\.woff2$/.test(path))
      return new Response(Bun.file(join(faDir, "webfonts", path.slice(3))));
    if (path.startsWith("wiki/")) {
      const rel = path.slice(5);
      const dump = liveDump();
      const file = join(dump, rel);
      if (
        existsSync(join(dump, "wiki.json")) &&
        /^(wiki\.json|articles\/\d+\.json)$/.test(rel)
      )
        return existsSync(file)
          ? new Response(Bun.file(file), {
              headers: { "content-type": type(file) },
            })
          : new Response("Not found", { status: 404 });
      return fixtureResponse(rel) ?? new Response("Not found", { status: 404 });
    }
    return new Response(pageHtml(), {
      headers: { "content-type": "text/html" },
    });
  },
});
console.log(
  `Station Wiki preview on http://127.0.0.1:${port}/ (${existsSync(join(liveDump(), "wiki.json")) ? "real dump" : "fixture"})`,
);
