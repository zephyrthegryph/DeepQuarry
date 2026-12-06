# Known differences between bvm and DreamDaemon

Each heading is a snippet name; the block gives the exact difference (golden is DreamDaemon).

## err_text_index_call

Different compile-time error text for calling a member of a text value.

- golden: Some(["!! library call must use a constant library name or call_ext()"])
- ours:   Some(["!! undefined proc: text.foo()"])

## flow_args_named_list

Error text for a bad named argument in args list differs.

- golden: Some(["!! bad arg name 'a'"])
- ours:   Some(["!! list index out of bounds"])

## rand_float_values

The bvm RNG is not BYOND's seeded generator, so the sequence differs; only the distribution is comparable.

- golden: Some(["0.417022 0.997185"])
- ours:   Some(["0.280835 0.671137"])

## rand_pick_list_values

The bvm RNG is not BYOND's seeded generator, so the sequence differs; only the distribution is comparable.

- golden: Some(["aaabbaccba"])
- ours:   Some(["ccabcaccaa"])

## rand_pick_values

The bvm RNG is not BYOND's seeded generator, so the sequence differs; only the distribution is comparable.

- golden: Some(["1321232424"])
- ours:   Some(["4424341333"])

## rand_pick_weighted_values

The bvm RNG is not BYOND's seeded generator, so the sequence differs; only the distribution is comparable.

- golden: Some(["abaaabacacca"])
- ours:   Some(["ccacccabcbca"])

## rand_prob_values

The bvm RNG is not BYOND's seeded generator, so the sequence differs; only the distribution is comparable.

- golden: Some(["01001100010111111110"])
- ours:   Some(["01101011010010101011"])

## rand_roll

The bvm RNG is not BYOND's seeded generator, so the sequence differs; only the distribution is comparable.

- golden: Some(["3 3 6 8"])
- ours:   Some(["6 4 6 7"])

## rand_shuffle_builtin

The bvm RNG is not BYOND's seeded generator, so the sequence differs; only the distribution is comparable.

- golden: Some(["9951"])
- ours:   Some(["2554"])

## rand_values

The bvm RNG is not BYOND's seeded generator, so the sequence differs; only the distribution is comparable.

- golden: Some(["42 100 73 94"])
- ours:   Some(["29 68 73 31"])

## regex_anchors

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["0 1"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_empty_match

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["-a-b-c-"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_find

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["2 2  abbbc"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_find_global

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["3"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_find_none

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["0  1"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_find_start

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["3 0"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_flags_i

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["2"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_multiline_flag

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["3"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_replace

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["f00 b00"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_replace_group

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["baba"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_replace_nog

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["f0o boo"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_replace_proc

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["a1b22"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_special

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["3 12 ab"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_split_via_replace

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["a;b;c"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_text_proc

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["aXc 3"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## regex_text_var

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some([" "])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## text_findtext_regex

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["2 2 bbb"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## text_macro_icon

\icon needs the world icon cache; bvm prints nothing.

- golden: Some(["a<IMG CLASS=icon SRC=[0x0]>b"])
- ours:   Some(["ab"])

## text_macro_ref

\ref prints the real object id; bvm ids differ.

- golden: Some(["[0xf000008]"])
- ours:   Some(["[0x50000f2]"])

## text_macro_th

\th ordinal suffix needs the preceding number, not yet parsed.

- golden: Some(["1st 2nd 3rd 4th 11th 21st"])
- ours:   Some(["th th th th th th"])

## text_replacetext_regex

Regex (opcode 0x13a) is not implemented in the bvm MemHost; the real result is the golden line.

- golden: Some(["a1b22c333"])
- ours:   Some(["!! mem host: opcode 0x13a unsupported"])

## types_dynamic_var_missing

Object vars list / dynamic var access (vars[...]) is not implemented on the host.

- golden: Some(["!! undefined variable /datum/t2a/var/nosuch"])
- ours:   Some(["!! cannot read from list"])

## types_dynamic_var_read

Object vars list / dynamic var access (vars[...]) is not implemented on the host.

- golden: Some(["1"])
- ours:   Some(["!! cannot read from list"])

## types_new_args_order

new() arg order and the Del at scope end (refcount drop) is not modelled by the bvm.

- golden: Some(["1-2", "del 1-2"])
- ours:   Some(["1-2"])

## types_new_named_args

new() arg order and the Del at scope end (refcount drop) is not modelled by the bvm.

- golden: Some(["6-5", "del 6-5"])
- ours:   Some(["6-5"])

## types_vars_list

Object vars list / dynamic var access (vars[...]) is not implemented on the host.

- golden: Some(["1 1"])
- ours:   Some(["!! cannot read from list"])

## types_vars_names

Object vars list / dynamic var access (vars[...]) is not implemented on the host.

- golden: Some(["ab"])
- ours:   Some([""])

## types_vars_write

Object vars list / dynamic var access (vars[...]) is not implemented on the host.

- golden: Some(["77"])
- ours:   Some(["!! Cannot modify null[...]"])
