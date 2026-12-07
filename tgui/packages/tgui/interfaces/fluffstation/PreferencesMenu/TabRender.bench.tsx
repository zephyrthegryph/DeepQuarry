// Developer measurement (no save, no run): how long React takes to mount each character setup tab from the payload that
// the `ui_capture_prefs` DM test writes to data/ui_capture/prefs.json (see code/tests/unit_tests/ui_capture.dm).
//   bash tools/focused_test.sh /datum/unit_test/ui_capture_prefs && bun test ./TabRender.bench.tsx (not part of the suite: no .test name)
import { afterEach, describe, it } from 'bun:test';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { cleanup, render } from '@testing-library/react';
import { Activity } from 'react';
import { CategoryPage } from './CategoryPage';

afterEach(cleanup);

const CAPTURE = resolve(
  import.meta.dir,
  '../../../../../../data/ui_capture/prefs.json',
);

describe.skipIf(!existsSync(CAPTURE))('tab mount time', () => {
  it('mounts every tab from the captured payload', () => {
    const captured = JSON.parse(readFileSync(CAPTURE, 'utf8'));
    const staticCache: Record<string, unknown> = {};
    const dataCache: Record<string, unknown> = {};
    const values: Record<string, unknown> = {};
    for (const payload of Object.values<any>(captured.categories)) {
      for (const [k, v] of Object.entries(payload.editor_static_patch ?? {})) {
        if (v != null) staticCache[k] = v;
      }
      for (const [k, v] of Object.entries(payload.editor_data ?? {})) {
        if (v != null) dataCache[k] = v;
      }
      Object.assign(values, payload.current_values);
    }
    for (const [name, payload] of Object.entries<any>(captured.categories)) {
      const page = payload.category_patch?.[name];
      if (!page) continue;
      const times: number[] = [];
      let nodes = 0;
      for (let i = 0; i < 3; i++) {
        const started = performance.now();
        const { container, unmount } = render(
          <CategoryPage
            page={page}
            staticData={staticCache as never}
            values={values}
            editorData={dataCache as never}
          />,
        );
        times.push(performance.now() - started);
        nodes = container.querySelectorAll('*').length;
        unmount();
      }
      console.info(
        `[tab mount] ${name}: first ${times[0].toFixed(0)} ms, then ${times
          .slice(1)
          .map((t) => t.toFixed(0))
          .join(', ')} ms, ${nodes} DOM nodes`,
      );
    }
  });

  it('shows a tab that was mounted hidden in the background', async () => {
    const captured = JSON.parse(readFileSync(CAPTURE, 'utf8'));
    const staticCache: Record<string, unknown> = {};
    const dataCache: Record<string, unknown> = {};
    const values: Record<string, unknown> = {};
    for (const payload of Object.values<any>(captured.categories)) {
      for (const [k, v] of Object.entries(payload.editor_static_patch ?? {})) {
        if (v != null) staticCache[k] = v;
      }
      for (const [k, v] of Object.entries(payload.editor_data ?? {})) {
        if (v != null) dataCache[k] = v;
      }
      Object.assign(values, payload.current_values);
    }
    for (const name of ['appearance', 'loadout']) {
      const page = captured.categories[name].category_patch[name];
      const tree = (mode: 'visible' | 'hidden') => (
        <Activity mode={mode}>
          <CategoryPage
            page={page}
            staticData={staticCache as never}
            values={values}
            editorData={dataCache as never}
          />
        </Activity>
      );
      const { rerender, unmount, container } = render(tree('hidden'));
      // The hidden tree is rendered at low priority; give the background work time to finish, as it has before a click.
      await new Promise((done) => setTimeout(done, 1000));
      const prerendered = container.querySelectorAll('*').length;
      const hiddenNodes = Array.from(
        container.querySelectorAll<HTMLElement>('[style*="display: none"]'),
      );
      const rawStart = performance.now();
      for (const n of hiddenNodes) n.style.display = 'none';
      console.info(
        `[raw] ${hiddenNodes.length} hidden roots, no-op style write ${(performance.now() - rawStart).toFixed(0)} ms`,
      );
      const started = performance.now();
      rerender(tree('visible'));
      console.info(
        `[tab show] ${name}: ${(performance.now() - started).toFixed(0)} ms from a hidden mount (${prerendered} nodes already rendered)`,
      );
      unmount();
    }
  });

  it('redraws a shown tab on an update that changes nothing', () => {
    const captured = JSON.parse(readFileSync(CAPTURE, 'utf8'));
    const staticCache: Record<string, unknown> = {};
    const values: Record<string, unknown> = {};
    const dataCache: Record<string, unknown> = {};
    for (const payload of Object.values<any>(captured.categories)) {
      for (const [k, v] of Object.entries(payload.editor_static_patch ?? {})) {
        if (v != null) staticCache[k] = v;
      }
      for (const [k, v] of Object.entries(payload.editor_data ?? {})) {
        if (v != null) dataCache[k] = v;
      }
      Object.assign(values, payload.current_values);
    }
    for (const name of ['appearance', 'loadout']) {
      const page = captured.categories[name].category_patch[name];
      const tree = (data: Record<string, unknown>) => (
        <CategoryPage
          page={page}
          staticData={staticCache as never}
          values={values}
          editorData={data as never}
        />
      );
      const { rerender, unmount } = render(tree(dataCache));
      const started = performance.now();
      // The server rebuilds the editor data on every update: same content, new objects.
      rerender(tree(JSON.parse(JSON.stringify(dataCache))));
      console.info(
        `[tab update] ${name}: ${(performance.now() - started).toFixed(0)} ms`,
      );
      unmount();
    }
  });
});
