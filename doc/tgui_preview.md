# Rendering tgui windows (preview, fixtures, sprites, regression)

Every tgui window can be rendered in headless Chrome from fixture data, with real game sprites, in one command. Use it to look at
a window while you change it, to sweep every window for crashes, blank or clipped layouts, and to diff against a baseline.

## One command

```sh
bun tools/tgui_preview/render.ts Vending                  # one window (and its presets), standard + narrow width
bun tools/tgui_preview/render.ts Ntos --reuse             # every window whose name contains "Ntos", reusing the last bundle
bun tools/tgui_preview/render.ts                          # every fixture (~600 shots, about a minute)
```

Output: `E:/fluff-cache/tgui-preview/runs/latest/` (`--label x` writes `runs/x`, `--out` anywhere): one PNG per shot
(`<Window>[.<variant>][@narrow].png`), `report.json`, and `index.html`, the contact sheet (problems first, a filter box, a
"problems only" toggle). Open the PNGs directly (an agent can Read them) or the sheet in a browser.

A preset (`tgui/packages/tgui/interfaces/__fixtures__/windows/<Window>.<variant>.json`) is laid over the window's base fixture and
names only the keys it changes. Four keys are the harness's, not the window's: `__shared` presets useSharedState values,
`__base` names another preset of the same window to lay this one over (one full payload, several views of it), `__click` lists
buttons, by their exact text, clicked in order once the window is drawn and before the shot (a view that is the window's own
state, such as a picked section: `PreferencesMenu.prefs_options.json`), and `__check` lists interaction checks run with real
input after the clicks, at every width, each failure a `check:<step>:<why>` problem: `{"click": "<text>"}` (the element under the
button's centre must be the button, then a real CDP mouse click there), `{"update": true}` (the window's data delivered again
through the real update handler, as a server push), `{"sent": N}` (exactly N acts sent since the checks began) and
`{"expect": "<selector>"}` (something matches). `PreferencesMenu.prefs_add_rule.json` checks that "Add a rule" opens the form,
sends nothing, and keeps it open across an update.

Options: `--jobs N` parallel pages (default 6, one browser), `--widths std,narrow` (narrow is 360 px), `--theme <name>` draws
every window in one theme (`console` is the default dark look; `ntos`, `paper`, `retro`, ...), `--reuse` skips the bundle
rebuild (about 40 s; rebuild after editing TSX/SCSS).

Each shot is checked for: a JS exception or console error, a blank render (one colour over 99% of the shot, or no text), a
window that has no export, horizontal page overflow, elements running off the right edge (`off-right:N(innermost offenders)`; a LabeledList's designed 1em overhang is not counted), a titled section with nothing in it and no word saying so (`empty-section:N(titles)`, use `EmptyState`), and content a section scrolls sideways (`h-scroll`, the narrow fallback of `styles/kit/narrow.scss`; reported, not a failure).
Exit status is 1 on exceptions, blank renders, missing exports or overflow.

## Window fit

Every window fits its height to its content at run time (`tgui/packages/tgui/layouts/fitWindow.ts` `measureFitHeight`, used by
`layouts/Window.tsx`): after it opens and whenever its content changes, it measures the content with every scroll box and fill
layout released to what it holds, and resizes to that, at least 120 px and at most 90% of the screen (a longer list scrolls).
Width fits too: the content's unwrapped width (`measureFitWidth`, max-content with fill layouts released, so it comes from the
content), at least 240 px and at most the window's declared width; wider only when even the wrapped content does not fit
(`fitWidthTarget`). The opening size is fitted before the window is shown (measured at the target width, whatever the hidden
shell's size), so there is no jump; later content changes refit the height. It stops for good once the player resizes the window (a saved geometry carries `sized`), and a window whose content fills
whatever it gets (a camera or map view, `ByondUi`) passes `autoFit={false}`. Docked in the right-hand column, an entry the
player has not sized takes its content's height the same way (`tgui-panel/column/Column.tsx`, the model's `fit` action), up to
the room the chat leaves.

The render check reports `slack:Npx` / `slack-x:Npx` (space under or beside the content) and `overfull:Npx` / `overfull-x:Npx` (content cut off or scrolling while the
window could still grow) over 16 px, at the window's own width and docked (`--widths std,dock`: `?dock=1` renders the window
in the real column above a stand-in for the chat).

## Prompt size check

```sh
bash tools/build/build.sh tgui-fit            # or: bun tools/tgui_preview/prompts.ts [--reuse]
```

The prompt windows (`AlertModal`, `TextInputModal`, `NumberInputModal`, `ListInputModal`, `KeyComboModal`, `BitfieldInput`,
`CheckboxInput`, `ColorPickerModal`: everything `tgui_alert()` / `tgui_input_*()` opens) are rendered with every preset
(`__fixtures__/windows/<Window>.<variant>.json`: an empty, short and long message; two, three, many and long-labelled buttons; a
two-item, a 60-item and a long-labelled list; a multi-line entry) at the size each opens at, and the check fails on any of:

- `slack:Npx` / `slack-x:Npx`: more than 16 px of empty space under or beside the content (a fixed size where the content wanted less);
- `overfull:Npx` / `overfull-x:Npx`: content cut off or scrolling while the window could still grow;
- `cut-off:N(...)`: text clipped by its own box, which the fit height cannot see because it measures at the size the layout gave
  it: an `overflow:hidden` element or an entry field whose content is longer than it shows, and a section title running under the
  buttons drawn over its end (`Section__buttons` is absolutely placed);
- `scroll-for-columns:Npx(...)`: a list that scrolls although the window is still narrower than the screen allows by a whole column
  (140 px). A long list flows into columns, top to bottom then left to right, and the window grows wider with each
  (`interfaces/common/columns.ts` `planColumns`, `ColumnGrid.tsx`; used by `ListInputModal`, `CheckboxInput`, `BitfieldInput`); it
  scrolls only when even a window 90% of the screen wide cannot hold the list. A new list prompt uses the same layout;
- the usual render problems (exception, blank, off the edge), and `double-rule:Npx` (on every render, not only the prompts): the title
  bar's own rule with a framed section's border a few pixels under it, the stray second line under the bar. The console theme's title
  bar draws no rule or glow of its own (`styles/themes/console.scss`); the section frame below it is the edge.

It also fails when a prompt keeps fewer than two presets, so the range it is judged over cannot quietly shrink. The same flag is on
the renderer (`render.ts <Window> --fit-fail`) for any other window; without it `slack`, `overfull` and `cut-off` are reported only.
A prompt must be sized by its content: a new prompt window, or a new kind of call (a long message, many buttons), gets a preset
in the same change. Presets are modelled on real calls (`code/library/ui/tgui_input/`, `tgui_alert(...)` in `code/`); the DM side
always sends `large_buttons` and `swapped_buttons` true.

## Regression mode

```sh
bun tools/tgui_preview/render.ts --save-baseline E:/fluff-cache/tgui-preview/baseline      # once, on master
bun tools/tgui_preview/render.ts --reuse --baseline E:/fluff-cache/tgui-preview/baseline  # after a change
```

A shot whose share of differing pixels (any channel off by more than 16/255) exceeds `--threshold` (default 0.005, 0.5%) is
`REGRESSED:<pct>`. To make shots repeatable the page seeds `Math.random`, runs CSS animations to their end at once, turns transitions off, and in regression mode
takes a second frame 0.5 s later and ignores pixels that moved between the two (GIFs, clocks). Measured over two runs of all 733
shots of the same tree (2026-11-18): 728 differ by 0 pixels; the largest remaining difference is 0.38% (RecyclerInterface, whose
GIF frame period is longer than the 0.5 s gap), so the default sits above that.

## Reviewing many windows

```sh
bun tools/tgui_preview/montage.ts E:/fluff-cache/tgui-preview/runs/latest --per 12 --scale 0.5    # grids of 12 shots, NN.png + NN.txt
bun tools/tgui_preview/compare.ts <beforeRun> <afterRun>                                       # before/after sheet of what changed
```

`montage.ts` packs a run's shots into labelled grids (an agent can read one image instead of a dozen); `--only-problems`,
`--narrow`. `compare.ts` pairs the shots that differ between two runs, most changed first, plus the shots only the newer run
has, into `<afterRun>/compare/index.html` with the PNGs copied beside it. To shoot an older version of the windows, build a bundle
from it into another folder and pass `--bundle <dir> --reuse`.

## Fixtures

The preview picks a window's data, first found:

1. `tgui/packages/tgui/interfaces/__fixtures__/windows/<Window>.json`: hand-written, every ui_shape key set (renderAll.test checks it).
2. `__fixtures__/captured/<Window>.json`: real data captured from the game by the census (below).
3. `__fixtures__/ui_data.json`: the unit-test capture (`/datum/unit_test/tgui_ui_data_fixtures`).

**Presets** (variants per window) are `__fixtures__/windows/<Window>.<variant>.json` (`Vending.empty.json`, `ChemMaster.full.json`,
`Fax.error.json`): only the keys that differ, laid over the base data. The renderer shoots each as `<Window>.<variant>.png`;
renderAll.test renders each too. In a browser: `index.html?w=<Window>&v=<variant>` (`v=captured` forces the capture).

**Capture real data** for every window:

```sh
bun tools/tgui_preview/capture.ts           # runs the ui_census bench, then writes the fixtures and the sprite cache
bun tools/tgui_preview/capture.ts --skip-bench
```

The ui_census bench (`code/tests/benchmarks/ui_census.dm`) builds every declared window for a dummy viewer and writes
`data/tgui_fixtures/census.json`; capture.ts writes one fixture per window with volatile values made stable (refs renumbered per
window, numeric `ref`/`*_ref` ids renumbered, the dummy's name replaced, clock and timer readings zeroed), so a recapture diffs only
where the data changed. Measured over two captures of the same tree (2026-11-18): 320 of 326 fixtures identical. Of the six,
three (a map control id, a chat session stamp, a minutes clock) are normalised since; the profiler windows (OmProfiler,
SchedulerProfiler, ControllerOverview) still change, since their numbers are the measurement itself. Commit the result.

## Sprites

The census also generates every spritesheet (legacy and iconforge batched). capture.ts copies the CSS and PNGs into
`E:/fluff-cache/tgui-sprites/current` (its own cache table, so evicting render runs never takes it) with their URLs pointed at the copies and writes `sprites/index.json`; the preview page loads
every sheet's CSS and maps `resolveAsset()` names to the copies, so `classes(['vending32x32', ...])` and asset images show the real
sprites. `DmIcon` needs no capture: the preview's `Byond.iconRefMap` maps every `.dmi` path to `dmi/<path>`, and the render server
crops that state/dir/frame out of `icons/gen/<path>` (`tools/tgui_preview/png.ts`). States it cannot find are listed in
`report.json` (`missingSprites`).

## Files

- `tgui/packages/tgui/preview/` the page (`index.tsx`), the BYOND stand-in (`byond.ts`), the alignment checks.
- `tools/tgui_preview/render.ts` the renderer (CDP over one WebSocket, no npm packages), `capture.ts`, `png.ts`, `montage.ts`, `compare.ts`.
- `tools/tgui_preview/check.ts` the older alignment sweep, `shoot.ts` and `sheet.ts` the older one-process-per-shot shooter.
- Cache: `E:/fluff-cache/tgui-preview` (`[cache.tgui-preview]` in `tools/ci/disk_budget.toml`).
