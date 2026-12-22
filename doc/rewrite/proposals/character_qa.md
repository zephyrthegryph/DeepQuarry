# Character setup follow-up

- [x] Clear stale world hovers on reconnect and missed exits.
- [x] Double background rows and align palette colors.
- [x] Replace manual save with slot-specific preview, commit or discard and remove the zero.
- [x] Contain text scrolling, move counters and support single Escape.
- [x] Use the numeric age control and move directory gender to identity.
- [x] Restore species portraits and keep the close control visible.
- [x] Raise dropdown tooltips, keep logical choice order, and always style OOC notes.
- [x] Check the build and reconcile the original QA notes.

- [x] Provide immediate portraits for Human, Alraune and Zaddat.
- [x] Group abilities and label cooldowns. Hide inactive voting, move ghost speed to Ghost Options and put the directory under Round.
- [x] Remove manual automated advice, empty categories and the extra connection container.
- [x] Align prompt controls and remove the eye from prompts and Late Join.
- [x] Open the locker door and grid together on right-click. Show stored items in the world while open.

- [x] Remove area lighting from hidden sky tiles and restore it on reveal. Packet tests cover repeated transitions.
- [ ] Verify wall brightness in the pictured room on a live client.

## Earlier QA notes

Numbers refer to lines in the supplied notes. A partial fix stays here until the rest is checked.

### Windows, input and chat

- [ ] 6–8, 47, 98 — Verify saved size, docking and top-bar alignment on real displays after the resize and snap changes.
- [x] 9, 67 — Trace ignored actions and isolate rapid preference edits from the gameplay budget.
- [ ] Reproduce a dropped action in a live session and capture its rejection reason.
- [ ] 84–87 — Narrow chat tabs, prevent accidental chat closure, fix lobby channel controls and test filter behavior.
- [x] Confirm screenshot controls are gone and Status scrolling works.
- [ ] 91–94 — Finish reviewing settings and add icons.
- [x] Display the revision on login.
- [ ] 96–97 — Improve changelog layout.

### Identity, text and defaults

- [x] 12 — Allow manual age entry through 300.
- [ ] 17–19 — Review defaults outside languages, add custom background and citizenship entries and prune old choices.
- [ ] 28–32 — Add sound previews, review spellcheck and custom vocabulary, verify flavor text height and line endings across body-part switches.
- [ ] 34 — Audit length limits and counters beyond the character text editors.
- [ ] 38–42 — Validate the directory tag at join, diagnose “Character not ready”, supply record templates and pin inputs and previews correctly while scrolling.
- [ ] 45, 49 — Check first-open note sizing and padding and add remaining setup and note icons.

### Appearance, equipment and traits

- [ ] 26–27 — Verify odd/even offset behavior and fuzzy rendering.
- [ ] 51 — Measure and remove remaining background-cycle round trip. Composition is local, selection still goes to the server.
- [ ] 56, 58–66 — Check color picker previews, marking swaps and refresh, body-part previews, front and back views, clipping, second ears, Unathi tails and layer order.
- [ ] 69–73 — Verify loadout and occupation updates end to end, including alternate titles. Check clothing digestibility defaults and persistence.
- [ ] 74, 76–80 — Disable unavailable trait additions with reasons, address combinations, borders and small fonts, and review default and xeno traits.

## Verification on December 16

The production build, changed-file analysis, TypeScript and 124 frontend tests passed.
All 11 focused RustyDream tests passed, including disk save/discard, hover ordering
and all picker portraits. The ownership audit reported zero findings. These checks
do not cover visual inspection in Dream Seeker. Closing the editor during Preview
discards its draft. Use Preview again to choose Save or Discard before closing.

## Second character setup pass

- [x] Remove routine save messages and the preview warning. Keep failure recovery.
- [x] Use General, Favorites, Likes, Maybes, Dislikes and preserve supplied choice order.
- [x] Keep records expanded and use a common field background with inside used/limit counters.
- [x] Hide unlisted directory settings, remove ad editing and display, and place directory last.
- [x] Merge spawn into Name & Details, stack blood below species, combine speech and senses with inline Autohiss, and remove the kg conversion.
- [x] Keep preview and pending status out of the layout during updates.
- [x] Give the lobby divider an explicit themed border and set the shared divider border.
- [x] Check the production build, changed-file analysis, TypeScript and 128 frontend tests.

## Lighting review

The monitor diagnosis is separate from the four lighting fixes. Visual checks in Dream Seeker remain open.

- The bar wall at (119,103,2) has an entertainment monitor (Southern Cross map key cWj). The map asks for frame. The entertainment_monitor atlas has screen, pinboard, mask and glass. The separately drawn pinboard can remain even if the frame is missing. The blue display immediately west is a newscaster shifted up 30 pixels.
- [x] Keep the sky spread (plane 25) with the projected tile alongside the other masks. Test artwork with a pixel offset and verify the original mask stays independent.
- [x] Check visible open space in station and detached grid coordinates. A visible berth or another hull cannot serve as a sky source.
- [x] Refresh the ordinary turf replacement neighborhood once after post_change. Keep the move and explosion batches separate.
- [x] Sample opening tiles before ordinary work. Reserve the first redraw batch for transitions and retain the old mask until the new sample and redraw are complete. Cancel the pending release on reclosure.

## Trait and locker follow-up

- [x] Put Directory under speech, keep counters clear of scrollbars, match field borders and constrain the species picker.
- [x] Group trait variants with a consistent add button, restrict Xenochimera choices, wrap long labels and remove repeated group names.
- [x] Animate the locker door over the open housing and switch back to the closed sprite once the door finishes closing.
- [x] Keep locker items and placements across door cycles, leave loose floor items outside and gate grid access on the door. All 11 focused RustyDream checks passed.
