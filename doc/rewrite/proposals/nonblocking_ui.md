# Proposal: opening a tgui window and asking for a file never sleep the caller

Status: approved by the user for building (the last two blocking keeps in the UI layer). Scope: doc section 2 (requests), section 13 (windows, prompts),
`code/library/ui/tgui/tgui_window.dm`, `code/content/client/dx_exec.dm`, `code/library/prompts/`.

Evidence base: `origin/master` at `1e14e5b4b6` (3 Nov 2026). The two keeps this removes were read at that commit.

## 0. Summary

1. **`tgui_window.initialize()` read three `winexists()` answers in the same proc.** `winexists()` is a client round trip, so the proc suspended its caller and
   every caller of `tgui_interact()` carried an `INVOKE_ASYNC`/`set waitfor = FALSE` with an `ALLOW(scheduler)` (11 sites in 9 files), and three more
   `winexists()` calls in `code/world/systems/tgui.dm` (window teardown) carried their own.
2. **`input() as file` is BYOND's only way to receive a client file.** Five sites (the two eventkit spawners, four calls, and the circuit printer import)
   each suspended the admin's or player's proc on the dialog.

## 1. Opening a window using known controls

The skin declares all nine pooled windows as MAINs with a browser child. The chat panel, lobby, media, tooltip and belly overlay are
dedicated BROWSER controls. Column parts share their host's transport. A window knows its output address when it is created.

`initialize()` records its arguments, sets `status = TGUI_WINDOW_LOADING`, mints a new `document_id`, sends assets and browses
the page without waiting for the client. The first message confirming the current page is active releases the queued messages in order.
A late ready from a replaced or closed page cannot flush that queue.

Dedicated pages use the silent-page watch. If the page stays silent, the watch logs the delay and resends it with a fresh document
token, retaining queued messages. The watch backs off and ends when the page reports ready or closes. Pooled windows keep the
prewarm and UI ping timeouts. A full close discards the queue.

**Callers.** `tgui_interact()` and the lobby, shock, media and say windows now return at once, so the `INVOKE_ASYNC` wrappers and `waitfor = FALSE`
come off. `force_close_all_windows`, `reconcile_client_windows` and `force_close_window` hide a stale window from a `dx_winexists()` callback.

## 2. A file prompt kind

`/datum/prompt/file` is a request kind like `text` or `number`; `asks(/datum/prompt/file, fields = list("question" = ..., "extensions" = list("png")))`
and `open_request(src, /datum/prompt/file, PROC_REF(done), answerer = M, ...)` both work. Its answer is the uploaded file (`A.answer.value`).

`begin()` hands the dialog to `prompt_file_dialog()`, the one proc that runs `input(...) as null|file` (`set waitfor = FALSE`, annotated once). It
delivers through `prompt_window_answer()` / `prompt_window_closed()` like a window does, so `normalize()`/`refusal()` (is a file, within `max_bytes`,
extension allowed) apply and a refusal asks again. An answer that lands after the request ended (timeout, owner gone) is dropped. Test drivers and AIs
answer with `request_answer()` as for any prompt, so the kind is testable with a stubbed file.

Callers converted: eventkit item and structure (the setup stages gain `icon`/`icon2` steps; a cancelled or timed-out upload means no custom sprite, as
before), and the circuit printer import (re-checks adjacency when the file arrives).

## 3. Tests

* `tgui_window_open_does_not_sleep` checks ordered delivery before and after a pooled window becomes ready.
* `tgui_window_open_stale_and_timeout` checks silent-page recovery, queue preservation across retries and late ready handling after closure.
* `prompt_file_answers_and_refuses`: the kind through `request_answer()` with a stub file: accepted, refused by extension, cancelled.

## 4. Counts

ALLOW annotations before and after are in the landing report.
