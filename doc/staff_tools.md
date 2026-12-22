# Staff tools review

## Finding a tool

Open **Staff → Admin Verbs** to search by command, category or description. Pin frequent actions there. The status panel also searches unpinned verbs. Pinned and recent lists are personal. Which tools appear depends on your current permissions, visibility flags and round state.

For a nearby target, examine it and use **Inspect → Staff**. A command with a map picker can also be armed from the verb browser, then applied with a plain left click. Right-click or Escape cancels. Context-only actions such as Mark Object are available from Inspect even when absent from the browser. The server checks the current target, view and rights when the action runs.

## Workflows

| Task | Where to start | Follow-up tools |
| --- | --- | --- |
| Respond to a ticket | Staff tickets or Player Panel | Admin PM, Player Notes, Check Player Logs, Investigate |
| Inspect a nearby mob | Show Player Panel, Check Mob Logs, Check Contents | Direct Narrate, Give Modifier, Resize, Rejuvenate |
| Investigate a stuck interaction | Explain Interaction | Explain Type, List Activations, View Variables, Why Redrawn |
| Track an object | Mark Object or Tag Datum | View Tags, Check Access List for machinery, Show Heat Links |
| Move between scenes | Aghost, Jump to Area, Jump to Coordinate | Teleport To, Jump to Mob, Get Mob |
| Run a scene | Event Manager Panel, Spawn Panel, Map Message - Create | Local Narrate, Z Narrate, Direct Narrate, Make Sound, Configure Collector |
| Manage a round | Game Panel, Check Antagonists, Delay | Start Vote, Modify Shift End, Shuttle Control Panel |
| Diagnose a stall | Tick Report, Scheduler Profiler | Controller Overview, View Runtimes, View Round Logs |

## Environmental messages

Admin, moderator, event and fun rights reveal the author account next to each entry in hover and examine. An ordinary viewer receives the text alone. **Map Message - Remove** requires fun rights. Pick one entry by location, account and text. Other entries survive. Reopen the prompt if the text or position changed. The game and admin logs record the removal.

## Player Panel

**Player Panel** opens the searchable roster. The old **Player Panel New** pin and recent entry resolve to that command. Refresh and Check Antagonists work even without a selected row. Edit, PM and Traitor use the character on the selected row. **Show Player Panel** on Inspect still opens that character's individual admin controls.

## Command dialogs

The status panel and Admin Verbs browser use the same picker. A canceled dialog stops the command. Permission and available choices are checked again when you submit.

- Select Equipment takes a human, then an outfit. Player Effects lists connected characters. The crystal commands list player humans.
- Narrate Entity takes a saved entity, Speak or Emote, then the message. Use Narrate Entity (Add ref) to register a nearby target first.
- Staff chat uses a text box. SDQL2 accepts multiline queries. Spawn Mail and Drop Pod Atom accept partial type paths.
- Tick Report, Restart Controller, Debug Antagonist and Trigger Event offer their command-specific options.
- Play Server Sound lists server audio. Uploading audio still uses the client's file chooser. Drop Pod Deploy starts at its existing target prompt.
- Possess Obj takes a visible object. Release Object uses the currently possessed object.

Map picking excludes nested items, HUD objects and mismatched target types. Broad actions such as mass deletion and arbitrary procedure calls remain outside the map picker.
