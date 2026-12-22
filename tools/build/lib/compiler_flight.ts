import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { tryDirLock } from './claim_lock';
import { dmbcBuildInputs } from './dmbc_inputs';

// Share only overlapping private builds. Ordinary invocations still ask Cargo
// about its registry, build scripts and incremental dependency graph.
export function compilerRevision(root: string, profile: string): string | null {
  try {
    const inputs = dmbcBuildInputs(root);
    const files = new Set(inputs.files);
    for (const dir of inputs.dirs) {
      for (const file of fs.readdirSync(path.join(root, dir), { recursive: true, encoding: 'utf8' })) {
        const relative = path.join(dir, file);
        if (fs.statSync(path.join(root, relative)).isFile()) files.add(relative);
      }
    }
    const rust = spawnSync(process.env.RUSTC || 'rustc', ['-vV'], { cwd: root, windowsHide: true, encoding: 'utf8' });
    if (rust.status !== 0) return null;
    const hash = createHash('sha256').update(JSON.stringify([root, profile, rust.stdout,
      Object.entries(process.env).filter(([k]) => /^(CARGO|RUST|CC|CXX|LIB|LINK|PATH|INCLUDE)/i.test(k)).sort()]));
    for (const config of ['.cargo/config', '.cargo/config.toml', 'rust-toolchain.toml']) {
      if (fs.existsSync(path.join(root, config))) files.add(config);
    }
    for (const file of [...files].sort()) {
      const data = fs.readFileSync(path.join(root, file));
      hash.update(JSON.stringify([file, data.length])).update(data);
    }
    return hash.digest('hex');
  } catch {
    return null;
  }
}

function identity(file: string) {
  try {
    const s = fs.statSync(file, { bigint: true });
    return [s.dev, s.ino, s.size, s.mtimeNs, s.ctimeNs].join('/');
  } catch {
    return null;
  }
}

export async function compilerFlight(target: string, profile: string, binary: string, revision: () => string | null) {
  fs.mkdirSync(target, { recursive: true });
  const lock = path.join(target, '.compiler-flight');
  const receipt = path.join(target, '.compiler-result-' + profile);
  const initial = identity(receipt);
  let held = tryDirLock(lock, 6 * 3600_000);
  while (!held) {
    await new Promise((resolve) => setTimeout(resolve, 150));
    held = tryDirLock(lock, 6 * 3600_000);
  }
  const rev = revision();
  const artifact = identity(binary);
  let joined = false;
  if (rev && artifact && initial !== identity(receipt)) {
    try { joined = fs.readFileSync(receipt, 'utf8') === JSON.stringify([rev, artifact]); } catch { /* rebuild */ }
  }
  return {
    joined,
    release: held.release,
    publish() {
      const result = identity(binary);
      if (!rev || !result || revision() !== rev) return;
      const tmp = receipt + '.' + process.pid;
      fs.writeFileSync(tmp, JSON.stringify([rev, result]));
      fs.renameSync(tmp, receipt);
    },
  };
}
