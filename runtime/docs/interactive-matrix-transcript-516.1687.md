# Interactive matrix capture transcript (BYOND 516.1687)

Source: `captures/official-516.1687-interactive-matrix.json`.
SHA-256: `A68A4C35F1C9694B8B15335171D8DC2FBA3E3731AA8A6671EE46E4B7FFABC204`.

This was one controlled desktop Dream Seeker session. The user manually
answered the prompt and alert, pressed the four arrow keys, and invoked the
two registered verbs. The fixture's red objects were not visible, so this
capture contains no mouse click or drag/drop sample.

## Client action packets

| Order | Type | Plaintext body | Proven interpretation |
|---:|---:|---|---|
| 1 | `0x0062` | `02 74 65 73 74 69 6e 67 21 00 00 00 00 00` | Text `testing!`, prompt id 0 |
| 2 | `0x0092` | `00 00 00 00 4f 6e 65 00` | Alert id 0, button `One` |
| 3 | `0x0002` | `00 00 04 00 00 00 ff ff 00 00` | Cardinal direction bit 4 |
| 4 | `0x0002` | `00 00 08 00 00 00 ff ff 00 00` | Cardinal direction bit 8 |
| 5 | `0x0002` | `00 00 01 00 00 00 ff ff 00 00` | Cardinal direction bit 1 |
| 6 | `0x0002` | `00 00 02 00 00 00 ff ff 00 00` | Cardinal direction bit 2 |
| 7 | `0x0002` | `02 00 04 00 02 00 00 00 00 01 01 00 00 f6 42` | Verb index 4, one number `123.0` |
| 8 | `0x0002` | `02 00 03 00 02 00 00 00 00 01 02 54 65 73 74 69 6e 67 20 76 65 72 62 21 00` | Verb index 3, one text `Testing verb!` |
| 9 | `0x0000` | empty | Clean quit |

Initialization traffic before these rows matches the established 516.1687
state machine and adds no new packet shapes.

## Server differentials

The movement packets are paired with ordinary server world deltas rather than
a dedicated acknowledgement. Three update groups followed the four-command
burst. The capture did not record the user's physical arrow order, and the
server may coalesce input, so it cannot correlate each individual direction
bit with one particular update. The four varying values do exhaust DM's
cardinal direction-bit set.

Prompt and alert requests use server types `0x0062` and `0x0092`; this capture
proves that desktop replies reuse the corresponding selector. This differs
from the historical WebClient `0x00d6` reply mechanism.

The checked-in capture timestamps have a roughly 82-second pause before the
prompt answer. Ordering, not wall-clock spacing, is the reliable action
correlation.
