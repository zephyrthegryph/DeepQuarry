// Pieces of the live wiki viewer (server.ts): the compiled tgui CSS, the bundle of client.tsx and the page shell.
import { existsSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

export const repo = join(import.meta.dirname, '..', '..');
export const tguiRoot = join(repo, 'tgui');

const sass = await import(
  pathToFileURL(
    join(tguiRoot, 'node_modules', 'sass-embedded', 'dist', 'lib', 'index.mjs'),
  ).href
);

/** The real compiled tgui stylesheet (main.scss, every interface's styles included). */
export async function buildCss(
  style: 'expanded' | 'compressed' = 'expanded',
): Promise<string> {
  const core = Bun.resolveSync(
    'tgui-core/components',
    join(tguiRoot, 'packages/tgui'),
  ).replace(/[\\/]dist[\\/].*$/, '');
  const result = await sass.compileAsync(
    join(tguiRoot, 'packages/tgui/styles/main.scss'),
    {
      importers: [
        {
          findFileUrl(url: string) {
            if (!url.startsWith('~tgui-core')) return null;
            const rest = join(core, url.slice('~tgui-core/'.length));
            return pathToFileURL(
              existsSync(rest) && statSync(rest).isDirectory()
                ? join(rest, 'main.scss')
                : rest,
            );
          },
        },
      ],
      style,
      silenceDeprecations: ['import', 'global-builtin', 'mixed-decls'],
      quietDeps: true,
      loadPaths: [
        join(tguiRoot, 'node_modules'),
        join(tguiRoot, 'packages/tgui/node_modules'),
      ],
      logger: sass.Logger.silent,
    },
  );
  return result.css;
}

/** Bundles client.tsx for the browser; returns the JS text (or JS that shows the build error). */
export async function buildJs(minify = false): Promise<string> {
  const bun = join(tguiRoot, 'node_modules', '.bun');
  const find = (prefix: string) => {
    const dir = new Bun.Glob(`${prefix}@*`)
      .scanSync({ cwd: bun, onlyFiles: false })
      .next().value as string;
    return join(bun, dir, 'node_modules', prefix);
  };
  const reactDir = find('react');
  const domDir = find('react-dom');
  // react is not hoisted in this install: point every react import at the one copy.
  const alias = {
    name: 'react-alias',
    setup(b: any) {
      b.onResolve({ filter: /^react(-dom)?(\/.*)?$/ }, (a: any) => {
        const dom = a.path.startsWith('react-dom');
        const sub = a.path.replace(/^react(-dom)?/, '');
        return {
          path: Bun.resolveSync(
            `${dom ? domDir : reactDir}${sub}`.replace(/\\/g, '/'),
            '/',
          ),
        };
      });
    },
  };
  try {
    const r = await Bun.build({
      entrypoints: [join(import.meta.dirname, 'client.tsx')],
      target: 'browser',
      plugins: [alias],
      minify,
      define: {
        'process.env.NODE_ENV': minify ? '"production"' : '"development"',
      },
    });
    if (!r.success)
      return `document.body.innerText = ${JSON.stringify(r.logs.join('\n'))}`;
    return await r.outputs[0].text();
  } catch (e) {
    return `document.body.innerText = ${JSON.stringify(String(e) + '\n' + ((e as any).errors ?? []).join('\n'))}`;
  }
}

/** The page shell. */
/** The page shell, built per request: its styles are page.css, read fresh, so a style change shows on reload. */
export const pageHtml = () => `<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Station Wiki</title>
<link rel="preload" href="wiki/wiki.json" as="fetch" crossorigin>
<link rel="stylesheet" href="fa/all.min.css">
<link rel="stylesheet" href="app.css">
<style>${readFileSync(join(import.meta.dirname, 'page.css'), 'utf8')}</style></head><body>
<script>window.Byond={windowId:"wiki",documentId:"wiki",storageCdn:null,crumbs:[],crumb:null,TRIDENT:null,BLINK:1,sendMessage(){},winset(){},winget(){return Promise.resolve({})},subscribeTo(){return function(){}},topic(){},call(){},iconRefMap:{},mousePosition:{x:0,y:0},sendMessageThen(){}};</script>
<div id="root" class="theme"></div>
<script type="module" src="app.js"></script>
</body></html>
`;

export const faDir = join(repo, 'html', 'font-awesome');
