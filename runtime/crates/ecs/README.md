# RustyDream Bevy ECS prototype

This crate executes the initial verified-MIR subset with fibers and globals in
a Bevy `World`, and generates a fixed project's ECS representation.

The sharded generator separates DM type identity from physical storage:

- every DM path has compact `GeneratedTypeInfo` metadata;
- a path gets a Rust component only when it introduces instance fields or is a
  native-queryable capability (`datum`, `atom`, `movable`, `area`, `turf`,
  `obj`, `mob`, or `client`);
- inherited fields remain in their declaring component;
- changed child defaults are counted separately from introduced storage;
- compact `C{id}` component names avoid embedding paths in Rust symbols;
- component declarations and insertion dispatch are sharded by the first two
  type-path segments and capped at 384 components per module; and
- one metadata-driven constructor walks the ancestry chain, replacing a spawn
  function for every concrete type.

The generated runtime now includes `TYPE_INFO`, `FIELD_INFO`, and `PROC_INFO`,
lossless declaration defaults and inherited overrides, sharded static field
get/set/remove dispatch, subtype and inherited-procedure resolution, and
component-preserving type transitions. `ProjectRuntime` implements the VM's
`GeneratedRuntime` contract, so allocation and MIR field places operate on the
generated Bevy components. Unsupported MIR still fails explicitly.

CHOMP currently generates 3,765 physical components for 43,431 paths, with
21,312 introduced fields and 156,565 default assignments. Components and
defaults are independently sharded; the complete generated crate passes
`cargo check` and its ancestry constructor test.
