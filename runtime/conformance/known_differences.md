# Known differences between bvm and DreamDaemon

Each heading is a snippet name; the block gives the exact difference (golden is DreamDaemon).

## text_macro_ref

`\ref[list()]` prints the object's id. DreamDaemon's is the allocation index in its own tables (8 here); the bvm id is its list arena index. The tag (`0xf` for lists, `0x2` for datums) matches; the index cannot, because it depends on how many objects DreamDaemon had allocated.

- golden: Some(["[0xf000008]"])
- ours:   Some(["[0xf000000]"])

## types_new_args_order

`new()` arg order is right; the difference is the `Del()` DreamDaemon runs when the last reference to the object goes (the local `h` at the end of the snippet). The bvm has no reference counts, so an object is only deleted by `del()` or `qdel`-style code. Missing piece: a refcount (or tracing GC) over `Value::Obj` held in locals, lists, vars and the stack.

- golden: Some(["1-2", "del 1-2"])
- ours:   Some(["1-2"])

## types_new_named_args

Same cause as `types_new_args_order`: `Del()` at scope end.

- golden: Some(["6-5", "del 6-5"])
- ours:   Some(["6-5"])
