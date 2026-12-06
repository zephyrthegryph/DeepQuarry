# RustyDream workspace instructions

## Live BYOND safety

- Never simulate, inject, or send keyboard or mouse input. This includes
  `SendKeys`, WScript/CScript, UI Automation, Win32 focus/input APIs, and tools
  that type into or click application windows.
- Never bring BYOND, Dream Seeker, DreamDaemon, or another test application to
  the foreground or change the user's active window.
- Do not launch `dreamseeker.exe` or another GUI client unless the user
  explicitly authorizes a visible live-client test in the current request.
- Prefer capture replay, protocol-level synthetic clients, headless harnesses,
  and offline differential analysis.
- If an explicitly authorized GUI test is required, launch it hidden or
  minimized without activation, track its exact PID, and stop only that PID
  when the test ends.
- Never stop or interact with a pre-existing BYOND process. In particular, PID
  28816 belongs to the user in the current environment unless the user says
  otherwise.

These restrictions apply to the main agent, delegated agents, scripts, and any
external automation they invoke.
