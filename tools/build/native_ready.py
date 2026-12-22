"""Build a launch-ready RustyDream station and report wall time. Does not boot it."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import time

ROOT = Path(__file__).resolve().parents[2]


def main():
    start = time.monotonic()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path, help="new external output directory")
    parser.add_argument("--variant", choices=["production", "test", "full"], default="production")
    parser.add_argument("--compiler-profile", choices=["dev-fast", "release", "local-native"],
                        default="dev-fast", help="local-native targets this CPU and must stay on this machine")
    args = parser.parse_args()
    bundle = args.bundle.resolve()
    if bundle.exists() or bundle.is_relative_to(ROOT):
        parser.error("choose a fresh directory outside the checkout")
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "tools/dmb/target")).resolve()
    runtime = Path(os.environ.get("RUSTYDREAM_TARGET_DIR", ROOT / "runtime/target")).resolve()
    suffix = ".exe" if os.name == "nt" else ""
    native = args.compiler_profile == "local-native"
    profile = "release" if native else args.compiler_profile
    compiler = target / profile / ("dmbc" + suffix)
    server = runtime / "lane" / ("rustydream" + suffix)
    timings = {}
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), NATIVE_COMPILER=str(compiler),
               RUSTYDREAM_BUNDLE=str(bundle), DMB_TIMINGS_DETAIL="1")

    def run(stage, cmd, **extra):
        before = time.monotonic()
        subprocess.run(cmd, cwd=ROOT, env={**env, **extra}, check=True)
        timings[stage] = round(time.monotonic() - before, 3)

    cargo = ["bash", "tools/machine_slots.sh", "run", "cargo", "--", "cargo", "build",
             "--locked", "--message-format=short", "--manifest-path"]
    settings = {"RUSTFLAGS": "-Ctarget-cpu=native", "CARGO_PROFILE_RELEASE_STRIP": "debuginfo"} if native else {}
    run("compiler", [*cargo, "tools/dmb/Cargo.toml", "--profile", profile,
                     "-p", "dmbc", "--bin", "dmbc", "--features", "rd-native-compiler"], **settings)
    # The server links Verdigris in-process, including its native registrations.
    run("runtime_and_verdigris", [*cargo, "runtime/Cargo.toml", "--profile", "lane",
                                  "--bin", "rustydream"], CARGO_TARGET_DIR=str(runtime))
    run("station", ["bash", "tools/build/build.sh", "native-ready",
                    f"--prewarm-variant={args.variant}"])
    for output in (compiler, server, bundle / "program.rdpack", bundle / "program.rsc",
                   bundle / "program.target.json", ROOT / "tgui/public/tgui.bundle.js",
                   ROOT / "tgui/public/tgui-panel.bundle.js"):
        if not output.is_file() or not output.stat().st_size:
            raise RuntimeError(f"Missing output {output}")
    timings["total"] = round(time.monotonic() - start, 3)
    print(json.dumps(dict(seconds=timings, variant=args.variant, bundle=str(bundle),
                          executable=str(server)), sort_keys=True), flush=True)


if __name__ == "__main__":
    main()
