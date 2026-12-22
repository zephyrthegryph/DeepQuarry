# Mapping an exploration workplace

Open a .dmm in MapStudio. Edit the layout and its same-name JSON anchors together. Start with Shears for a principal site or Plant for a support suite. Coordinates are one-based from the bottom left in the original orientation.

* Leave the outside approach to outer clear. Entry is a usable landing position inside. Reserve space for open doors, fixtures and a person standing beside each workstation.
* For a principal site, put shutter on the main gate, objective on an accessible work tile and via on the route around the shutter. Walk from entry through the open gate, then shut it and try again via the alternate approach. Leave the pull route usable. A truss exposes the party to vacuum.
* A door must have open tiles on both sides along its movement axis. Staff chairs and stools face a table or console. A waiting seat may also face a clear floor tile. In DM directions north is 1, south 2, east 4 and west 8. Test every new map with the authored_approaches_and_seating test even if the current gallery never rolls it.
* Plant, Watch and Dynamos share the Plant room label. The utility planner installs four source devices in that room. Leave sufficient clear floor away from the threshold. Cabins and Bistro similarly keep the Barracks and Mess labels.
* Use the explicit terrain and object vocabulary in tools/build/workplaces.py. Keep one fixture per cell. The bake carries facing and area grouping. Service installation happens in the game. Arbitrary DM instance state and prewired machinery are outside this format.
* New suites need a cost, purpose and placement policy in verdigris/gen/layout/src/station_layout/expedition.rs. A map in the directory alone does not enroll it in selection.

Run `python tools/build/workplaces.py` at the checkout root and include the resulting workplaces.json with the source edits. Check with `python tools/build/workplaces.py --check`. Rebuild Verdigris before using changed maps. See the [review procedure](../../../doc/rewrite/proposals/expedition_samples/README.md) for the native batch and gallery.

## Outfitting

A room name selects a work kit in expedition.rs. Keep authored fixtures essential to the room and leave work surfaces available. The generator reserves the controller and approach tiles first. It pairs equipment along walls and fits a small work island only when a walking lane surrounds it. A table, reinforced table or shelf may carry one or two portable item IDs in the optional fifth fixture field. Add new item IDs to workplace_supply_type and refresh the MapStudio sprite export. Seated staff should use table rather than reinforced_table for the facing check.

Arcade and Gallery are the public hall scenes. They both label their walkable cells Concourse. The maintenance pass uses available outside wall sockets. Keep a band of space outside suitable walls and avoid marking private rooms as public utility connections. Department controls have reserved control-<owner> anchors. Both their final location and the utility reserve come from these coordinates.
