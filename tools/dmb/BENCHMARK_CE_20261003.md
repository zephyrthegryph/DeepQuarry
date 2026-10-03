# DeepQuarry CE bounded lazy binding prototype — 2026-10-03

CaptureSHA256 `6200a43afc291721087df56d622a31919055ed6c1a457c5cdf630733be1cb759`; latest `1cf0dccb3f` after explicit Unavailable memo fix; Cargo passed4m49. Focused existingBOcache baseline/addvar2workers/3072MiB, report `E:/dmb-bench-20261003-ce/iteration.json`; full harness exit0. No tests or DreamDaemon.

Existinginitial408.443748s; variable185.539557s; revert11.808514s; freshcached0.452734s. Not clean cold; performance regressed.

Actual lazy restoration reports46693owners/256descriptorpages/zero eager owner payloads and56860metadata bytes. Snapshot serialized19,618,363bytes/3.273s versus prior~24.3MB. End-to-end scalar/member lookup now uses explicit guarded unavailable errors rather than treating missing durable rows as semantic absence.

Principal regression: snapshot selected46.296→procedure fact refresh120.200 (~73.9s header/output allocation), versusBZ27.450→31.812 (~4.36s). Compiler166.356s, portableprojection9.408s. Defaults29.397/wire18.943. Thus lazy accessor/header workload needs profiling/shared guard correction; snapshot size reduction does not justify a speed claim.

A preceding180second first-error diagnostic timed out before compilation completed. It logged **no Store open failure**: initial output-fragments recovery succeeded7.977s then opens0.001–0.003s and writesApplied. Therefore CD's repeated recovery is not established corruption; available disk restoration and clean completion must be considered. Full CE completed with no open error after one recovery caused by killed diagnostic. No permanent failed-open latch was introduced in the absence of a failure. All durable caches retained. Mandatory binding reads remain explicit errors.
