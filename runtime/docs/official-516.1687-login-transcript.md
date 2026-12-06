# Official BYOND 516.1687 login transcript

Source: `captures/official-516.1687-login.json`. This is a controlled,
unauthenticated loopback connection between official Dream Seeker and
DreamDaemon 516.1687 running the protocol probe world. RUNSUB bodies below are
shown decrypted. Unknown data remains hex rather than receiving guessed names.

Both directions use post-handshake key `5488e1c8`; checksum state starts at zero
for each frame. Ordinary declared lengths include the checksum and the displayed
plaintext is therefore one byte shorter, including client `0x001a`.

| Capture | Direction | Sequence | Type | Plaintext / annotation |
|---:|:---:|:---:|:---:|---|
| 0 | C→S | — | `0001` | Client handshake: version 516, minimum 276, modified key `2c8e4a0e`, first sequence `83ce`, build 1687, extension `0000a0c0`; no bytes follow the declared frame. |
| 1 | S→C | — | `0001` | Server handshake: version 516, minimum 490, flags `01 01 01`, three first-padding words, contribution `26e695b6`, five second-padding words. |
| 2 | C→S | `83ce` | `001a` | `0000dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc647160000000000` (50-byte opaque phase-one response). |
| 3 | S→C | — | `003b` | `00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000`; contains NUL-terminated `Commands`, otherwise opaque phase two. |
| 3 | S→C | — | `00ef` | `ffffffff000000` (opaque phase three). |
| 3 | S→C | — | `000e` | Empty desktop-client cache-list payload. |
| 3 | S→C | — | `006a` | `0400000000000000` (opaque). |
| 3 | S→C | — | `00cd` | Empty (opaque phase/control packet). |
| 4 | C→S | `1c8a` | `00b7` | Empty. Sequence is the documented successor of `83ce`. |
| 5 | S→C | — | `0037` | `6400000064000000`. |
| 5 | S→C | — | `00c8` | `200020000000`. |
| 5 | S→C | — | `003e` | Twelve LE view/bounds words: `[3,3,15,15,7,7,5,5,1,1,1,1]`. |
| 5 | S→C | — | `008d` | Empty. |
| 5 | S→C | — | `00af` | `00000000`. |
| 5 | S→C | — | `0072` | Begins NUL-terminated world name `RustyDream 516.1687 Protocol Probe`; remaining 76 bytes opaque. |
| 5 | S→C | — | `0071` | `00000000`. |
| 5 | S→C | — | `0027` | NUL-terminated incoming text `PROBE login\n`. |
| 5 | S→C | — | `0011` | Verb index 3 LE, NUL-terminated name `Protocol Ping`, metadata `0000ff000400`. |
| 5 | S→C | — | `0026` | Appearance id 5, name `BigBadE`, six-byte fixed prefix, 37 opaque bytes. |
| 5 | S→C | — | `0009` | `000000000500000000`. |
| 5 | S→C | — | `0026` | Appearance id 2, name `client`, six-byte fixed prefix, 35 opaque bytes. |
| 5 | S→C | — | `0038` | `020000000000000000000000`. |
| 5 | S→C | — | `003e` | Twelve LE view/bounds words: `[3,3,17,17,9,9,5,5,2,2,2,2]`. |
| 5 | S→C | — | `0026` | Appearance id 0, name `probe turf`, six-byte fixed prefix, 35 opaque bytes. |
| 5 | S→C | — | `0061` | `00000000000000000000ffffffff07`. |
| 5 | S→C | — | `0026` | Appearance id 1, name `area`, six-byte fixed prefix, 36 opaque bytes. |
| 5 | S→C | — | `0020` | `00000000ffffffff0701000000000001000000`. |
| 5 | S→C | — | `0008` | `010000000000000000000000`. |
| 5 | S→C | — | `0007` | 12-byte mixed-endian structural prefix plus 116 opaque map bytes. |
| 6 | S→C | — | `006a` | `0901030000000001000500000001040000000000000000000000`. |
| 7 | C→S | `31b8` | `000b` | `00000000`. |
| 7 | C→S | `1a03` | `000d` | `7f00`. Two frames shared one TCP write but retain independent checksums. |
| 8 | C→S | `bad8` | `0019` | Empty. |
| 9 | S→C | — | `0009` | `000000000500000000`. |
| 9 | S→C | — | `0018` | Empty initialization/phase-five completion. |

The observed client sequences are exactly the documented progression:
`83ce → 1c8a → 31b8 → 1a03 → bad8`.
