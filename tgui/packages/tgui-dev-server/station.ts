import { randomUUID } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import rspack from '@rspack/core';
import base, {
  TguiChunkManifestPlugin,
  TguiWindowManifestPlugin,
} from '../../rspack.config';
import { buildWindowGeometryManifest } from '../../windowGeometryManifest';

const run = process.env.RD_TGUI_RUN;
if (!run || !path.isAbsolute(run) || !fs.existsSync(path.join(run, 'data'))) {
  throw new Error('Launch through host_station.ps1 -LiveUI');
}
const data = path.join(run, 'data');
const output = path.join(data, 'ui-build');
const root = path.join(data, 'asset-store', 'rd-ui');
const marker = path.join(data, 'rd-ui-current');
const chunks = 'tgui-chunk-manifest.json';
const windows = 'tgui-window-manifest.json';
const shells = ['tgui.bundle.js', 'tgui.bundle.css', 'tgui-panel.bundle.js', 'tgui-panel.bundle.css'];
const compiler = rspack.rspack({
  ...base,
  optimization: { ...base.optimization, minimize: false, splitChunks: false },
  output: { ...base.output, path: output, clean: true, publicPath: 'auto' },
  plugins: [
    ...(base.plugins ?? []).filter(
      (plugin) =>
        !(plugin instanceof TguiChunkManifestPlugin) &&
        !(plugin instanceof TguiWindowManifestPlugin) &&
        !(plugin instanceof rspack.DefinePlugin),
    ),
    new TguiChunkManifestPlugin(path.join(output, chunks)),
  ],
});
fs.mkdirSync(root, { recursive: true });
const history: string[] = [];
let lastHash: string | null = null;

// Watch serializes this callback with emission. Never link to files Rspack
// overwrites on its next pass, or serve a mixture of two compilations.
compiler.watch({ aggregateTimeout: 150 }, (error, stats) => {
  if (error || !stats || stats.hasErrors()) {
    console.error(error || stats?.toString({ all: false, errors: true }));
    return;
  }
  if (stats.hash && stats.hash === lastHash) return;
  const id = randomUUID().replaceAll('-', '');
  const stage = path.join(data, 'ui-' + id);
  try {
    const files = new Set(stats.compilation.getAssets().map(a => a.name));
    const manifest = JSON.parse(fs.readFileSync(path.join(output, chunks), 'utf8'));
    const routes = Object.values(manifest);
    const incomplete = routes.some(
      route => !Array.isArray(route) || !route.length || route.some(file => !files.has(file)),
    );
    if (!routes.length || incomplete || shells.some(file => !files.has(file))) {
      throw new Error('Incomplete shell or chunk manifest');
    }
    fs.mkdirSync(stage);
    files.add(chunks);
    for (const file of files) {
      if (path.basename(file) !== file || file.includes(':')) {
        throw new Error('Unexpected asset path ' + file);
      }
      fs.copyFileSync(path.join(output, file), path.join(stage, file));
    }
    const geometry = JSON.stringify(
      buildWindowGeometryManifest(path.resolve('packages/tgui/interfaces')),
    );
    fs.writeFileSync(path.join(stage, windows), geometry);
    // The production DefinePlugin freezes geometry at compiler startup. Use
    // the same freshly scanned values for DM and the page on every edit.
    const shell = path.join(stage, 'tgui.bundle.js');
    fs.writeFileSync(shell, 'var __TGUI_WINDOW_GEOMETRY_MANIFEST__=' + geometry + ';\n' + fs.readFileSync(shell, 'utf8'));
    fs.renameSync(stage, path.join(root, id));
    fs.writeFileSync(marker + '.tmp', id);
    fs.renameSync(marker + '.tmp', marker);
    lastHash = stats.hash;
    console.log('Published', id, files.size, 'assets');
    history.push(id);
    if (history.length > 5) {
      const expired = history.shift();
      if (expired) fs.rmSync(path.join(root, expired), { recursive: true, force: true });
    }
  } catch (err) {
    console.error('UI publication failed', err);
    fs.rmSync(stage, { recursive: true, force: true });
  }
});
setInterval(() => {
  if (fs.existsSync(path.join(data, 'rd-ui-stop'))) process.exit(0);
}, 1000);
