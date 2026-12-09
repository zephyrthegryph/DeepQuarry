// node tools/lib/test_run_counts.js <data/test-runs/X.json>: prints "<passed> <failed> <skipped>" from a test-run record, or exits 1 with one
// line on stderr saying why the record cannot be read (tools/focused_test.sh then takes the counts from the log's summary line).
//
// The record is written by JSON.stringify (tools/build/lib/bench.ts writeJson), which escapes every control character, so a raw one in the
// file means its bytes changed after the write: the reason names the offset and, for a run of 0 bytes, its length and 4096 alignment (tracked
// and untracked files on E: have been found with whole 4096-byte clusters read back as zeros; tools/lib/zero_fill_repair.sh).
const fs = require('node:fs');

function describeBadBytes(buf) {
  for (let i = 0; i < buf.length; i++) {
    const c = buf[i];
    if (c >= 0x20 || c === 0x0a || c === 0x0d || c === 0x09) continue;
    if (c !== 0) return `a raw control byte 0x${c.toString(16).padStart(2, '0')} at offset ${i}`;
    let j = i;
    while (j < buf.length && buf[j] === 0) j++;
    return `a run of ${j - i} zero bytes at offset ${i} (offset mod 4096 = ${i % 4096}, size ${buf.length})`;
  }
  return null;
}

function readCounts(file) {
  let buf;
  try {
    buf = fs.readFileSync(file);
  } catch (e) {
    return { error: `cannot read ${file}: ${e.message}` };
  }
  let record;
  try {
    record = JSON.parse(buf.toString('utf8'));
  } catch (e) {
    const bad = describeBadBytes(buf);
    return { error: `${file} is not valid JSON (${e.message})${bad ? `; it holds ${bad}` : ''}` };
  }
  const c = record && record.counts;
  if (!c || ![c.passed, c.failed, c.skipped].every((n) => Number.isInteger(n))) return { error: `${file} has no counts` };
  return { counts: [c.passed, c.failed, c.skipped] };
}

module.exports = { readCounts, describeBadBytes };

if (require.main === module) {
  const r = readCounts(process.argv[2]);
  if (r.error) {
    console.error(`test_run_counts: ${r.error}`);
    process.exit(1);
  }
  console.log(r.counts.join(' '));
}
