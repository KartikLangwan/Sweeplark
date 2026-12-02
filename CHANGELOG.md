# Changelog

## 1.4.2

**Max Optimize, customizable auto-clean, deeper cleaning, and a quiet sign-in start.**

New
- **Max Optimize (Home):** One-Click now does real optimizing, not only cleaning. Pick a profile (**Balanced**, **Max performance**, **Gaming**, **Battery**), review one list of cleaning, Windows tweaks, startup apps and RAM, untick anything you do not want, and press Optimize. One restore point is made first, every change is recorded, the result shows each item (with the real error if one fails) and any restart needed, and **Undo all of this** reverts the tweaks and startup changes in one click. Items above your trust level are shown but never run.
- **Customizable auto-clean (Auto):** junk cleaning has its own schedule: every few hours (1 hour to 30 days), every day at a time, or on the weekdays you choose. Presets: Light, Balanced, Deep (hourly). Conditions: only when the PC is idle, not on battery, not during a fullscreen app, catch up after the PC was off, and also when the system drive is nearly full. Limits: most to clean per run, only files older than N hours, and **preview only** (looks and tells you, deletes nothing). The last clean is remembered across restarts. "Ask first" cleaners (Office cache, IDE caches, Chrome offline cache, ...) can run unattended only if you tick them one by one, each with its warning.
- **Deep clean (Clean):** "Safe only" and "Deep" quick selections. Deep ticks everything found except browsing data; risky items still need your confirmation. Cleaners that overlap now count and remove each file once.
- **More junk found:** icon and Microsoft Store caches, old DISM, setup and Windows Update logs, kernel reports, Prefetch (asks first), Office file cache, Visual Studio / JetBrains / Unity / Android caches, Telegram and Skype caches, Chrome / Edge / Firefox extra caches, and the cache of other Chromium and Electron apps (Notion, Figma, Obsidian, Postman, ...). Anything slow to rebuild is off by default.
- **Optimizer:** faster shutdown for stuck services (asks first), Windows Spotlight off on the lock screen.

Fixed
- **Sign-in start stays quiet:** at sign-in the app stays in the tray. If the tray icon is not ready yet it retries for two minutes instead of opening the window. A sign-in start while the app already runs no longer opens it, and a failed window build can no longer leave "Open" doing nothing. The window is shrunk to fit scaled screens and never starts maximized or fullscreen. A portable copy no longer takes over start-with-Windows from the installed copy.
- **Settings are not lost:** an unreadable settings file is kept as a copy instead of being overwritten with defaults, saves use a unique temp file, and a panic elsewhere no longer makes the app run with default settings.
- **Safer AI actions and Optimizer:** the assistant's Clean action only runs cleaners a fresh scan offers, within your trust level, never browsing data; switching a tweak on respects the trust level; "Show in Explorer" refuses network paths.
- **Updates:** correct version order (1.5.0 is newer than 1.5.0-beta.2, upper-case V tags work), only the installer named for that version is downloaded, and only from GitHub.
- **Health:** a disk that reports "Warning" is shown as a warning, not critical; a firewall profile set to "not configured" is no longer reported as off.
- **Background jobs keep running:** a failure in one agent or Game mode tick no longer stops reports, alerts or the RAM guard for the rest of the session.
- **Command line:** `--json` never asks questions or prints prose; `clean` and `optimize` need `--yes` there and print valid JSON even when there is nothing to do.
- **Daily/weekly slots** are no longer skipped on the day clocks move forward.
- CI now fails if a `--background` start opens a window.

Changed
- Junk cleaning in Auto now follows its own schedule instead of the RAM-check interval (default: every 6 hours, only when idle). The RAM/CPU check keeps its interval.

Also in this release (shipped after 1.4.1)

**More Auto, accurate security status.**
- **Auto, more:** it can also calm background apps that keep the GPU busy (own limit), and empty Windows' standby memory when freeing RAM (administrator only). Everything is off until you choose it, and each action is recorded in Messages and History.
- **Security is shown accurately:** if another antivirus (or firewall) is on, Microsoft Defender (or the Windows firewall) being off is no longer reported as a problem on Home, Health, alerts or the health score; the page shows the active product instead. Values Windows could not read are hidden rather than guessed.
- **Home:** the first CPU/RAM numbers use the live Task Manager-style reading, and an Auto status strip links to the Auto page.

**Auto mode, accurate Monitor, clearer errors.**
- **Auto (new page):** set once, then it works in the background. Every 5 min to 6 h (you choose) it checks RAM and, above your limit, frees RAM from background apps; it cleans only the *safe* junk you tick (never files that look like yours); optionally calms busy background apps when the CPU stays high (undoable in History). Each time it does something it leaves a message in Messages and, if allowed, a notification. Optional offline AI (off by default, your choice of downloaded model) can word that message; it loads for a moment only when RAM is not tight, then unloads.
- **Monitor now matches Task Manager:** CPU % uses Windows' "Processor Utility", speed is the real current clock, the process count is Windows' own, GPU % is the busiest engine (not 3D only; per process too), memory is the private working set, and VRAM no longer adds integrated + dedicated together. CPU temperature still needs a sensor reader (LibreHardwareMonitor), because Windows has no built-in CPU temperature.
- **Clean:** everything that has files can be ticked, including items whose app is running or that need administrator; each one shows a warning and a confirm step, and files Windows refuses to delete are listed with the exact error. Sizes now agree everywhere (your-own-looking files are not counted).
- **Errors are never hidden:** any failure (startup, Optimizer, Clean, AI download, unexpected errors) shows the full message, stays until closed, and can be selected and copied. Startup and Optimizer switches are no longer blocked without administrator; they try and show the real error.
- **Organized UI:** sidebar grouped (Speed up, Clean up, Your PC, Assistant), Settings split into tabs, a new "AI models" page ("Install AI model" opens it directly with the three download buttons), clearer download progress and errors on model cards, loading and error states instead of blank pages.

## 1.4.1

**Faster, lighter, safer.** A full audit of 1.4.0 with every finding fixed.

AI update (new downloads of 1.4.1)
- **New models:** Balanced is now Granite 4.0 H Tiny (7B, 1B active) and High is LFM2 8B-A1B (8.3B, 1.5B active) — both small mixture-of-experts (MoE) models under 10B: fast and light, made for tool calling. Lite is Qwen3.5 2B (the 0.8B model looped and repeated itself).
- **No more repeated answers:** loops are cut while the answer streams, a reply that copies the previous one is asked again, and every model uses its maker's recommended settings.
- **Chat scrolling fixed:** a hidden gap under each answer pushed the chat around. The chat now follows new text while you are at the bottom, stays put when you scroll up to read, and has a "Latest" button.
- **The AI sees the whole app:** folders (any path, or Downloads/Desktop/Documents …), junk per cleaner, startup, Optimizer, live CPU/network/disk, hardware details and the app's own settings, plus buttons to every page.
- **Tool calling with confirm:** Balanced, High and API models run these checks themselves and suggest changes (cleanup, startup, tweaks, Boost, Efficiency mode, end app, Windows tools). Each one is labelled Safe / Check first / Risky by the app; nothing runs until you tick it and press Confirm, and "Select all" is there. Lite shows "tool calling not supported on this model".
- **Startup round:** the model loads when the Assistant opens and gets measured facts before every answer, kept short so the context window never overflows.
- **Your own AI service:** OpenAI, Google Gemini, Groq, OpenRouter, Ollama, LM Studio or any OpenAI-compatible server; load the model list, test the connection; the key is stored encrypted and never exported.
- Lighter engine: 8-bit memory for the model's context, smaller batches, thinking off where the model allows it.

Hotfix (new downloads of 1.4.1)
- **Sweeplark opens again.** Opening the window from the tray, from the Start menu while Sweeplark already ran in the background, or after closing the window could freeze the app. The window now always opens.
- If Sweeplark can't start, it says why (and writes it to the log) instead of disappearing.
- A problem in one background task no longer closes the whole app.
- The WebView2 message only appears when the window really can't be shown.
- Faster start: live-stats sensors are read only when first needed.
- Messages and approvals load without making the window wait.
- Every release is now started on a real Windows PC before it is published, to check that the window opens.

New
- **Apps page:** uninstall programs with their own uninstaller, then remove the folders they leave behind (to the Recycle Bin). Shows app updates from winget, one by one or all at once.
- **Duplicate finder** in Storage: finds files with exactly the same content (not just the same name). The oldest copy is kept, and at least one copy of every file always stays.
- **Background jobs:** scans, storage analysis, duplicates, cleaning, Boost and AI downloads keep running when you open another page. A progress bar with percentage and time left is shown everywhere, plus tips while you wait.
- **Game mode:** when a game runs full screen, heavy background apps are calmed, and put back when the game closes (off by default).
- **RAM guard:** frees RAM from background apps by itself when memory stays nearly full (off by default).
- **Deep RAM clean** (administrator): writes pending changes to disk and clears the standby list.
- **Restore point** before the first system-level Optimizer change of a session, plus a "Create restore point" tool.
- **Startup** now also lists scheduled tasks that start apps at sign-in.
- **Assistant** can now see Optimizer tweaks, the graphics card, background apps and installed apps, and gives buttons to open the right page. The chat stays when you switch pages.
- More cleaners: new Microsoft Teams, Spotify, Zoom, OneDrive logs, Adobe media cache, Brave shader cache. New tool: clean old Windows update files (DISM).
- "Restart as admin" banner wherever something needs administrator rights; Sweeplark comes back to the same page.
- Settings: export/import, "Never touch these apps" list, open logs, report a problem (prefilled GitHub issue, user name hidden).

Fixed
- AI model and update downloads no longer fail after 60 seconds on slower connections.
- Boost no longer slows down the app you were using (it used to treat Sweeplark's own window as "the app in front").
- Unticking all apps in Boost no longer boosts every app.
- Boost never touches Sweeplark's own WebView, voice chat, streaming, anti-cheat, security or driver helpers.
- Boost and Efficiency mode can be undone (old priority and power plan come back); Efficiency mode off hands control back to Windows.
- "Fix Windows Update" no longer leaves update services stopped when run twice.
- Ending an app asks first, and can never end Sweeplark's own window.
- Quitting while the AI is answering no longer freezes; the AI engine always closes with Sweeplark, even after a crash.
- The window no longer freezes during undo, settings changes or live stats (all run in the background now).
- A damaged settings file is kept as a backup instead of silently losing your whitelist.
- Files that look like yours, when you approve deleting them, go to the Recycle Bin.
- Storage refuses to remove Windows, program or whole profile folders, and drives without a Recycle Bin.
- CPU temperature: the motherboard sensor is no longer shown as the CPU temperature. The real CPU temperature is read from LibreHardwareMonitor when it runs.
- Scheduled task state is read in a way that works on every Windows language.
- Update check retries after 30 minutes when the PC was offline at start-up.
- Optimizer page loads faster; Home and Health refresh with the light live monitor.
- Windows tools are started by full path from System32.

Second full audit (every file read again) — also fixed
- App leftovers never offer shared vendor folders (like `AppData\Microsoft` or `Google`), links or system folders; big folders are not ticked by default, and only offered folders can be removed.
- Cleaning: no folder link can be swapped in between preview and delete; files only the AI called junk go to the Recycle Bin; totals no longer count files that wait for your tick; a History write problem no longer hides what was cleaned.
- Boost: the real app behind Store-app windows (Calculator, Photos) is left alone, a game left open in the background is not slowed, Efficiency mode never leaves a process at idle priority without a way back, and Boost no longer makes the live stats wait.
- Game mode: a maximized window is no longer taken for a game, and a game you can't read (running as admin) is not taken as closed.
- The background agent can no longer cut off a chat answer; the AI status no longer waits for an answer; an AI download can't start twice.
- Settings changed in the tray or by an AI download are no longer overwritten by an open Settings page; one bad value no longer resets all settings; times are checked.
- "Restart as admin": if you say No to Windows, Sweeplark keeps running.
- Optimizer: switching a tweak off can't get stuck after it was applied twice; tweaks for other hardware or needing admin are refused cleanly; DirectX game settings keep your other entries; the Ultimate plan is found on non-English Windows; Edge update services are no longer "recommended"; side effects are shown for 7 more tweaks.
- Notifications: the daily limit counts only pop-ups really shown; a report caught up after midnight covers the right day; no flood of "new startup app" alerts.
- AI guard: catches made-up measurements, more ways of saying "turn off Defender", and "I did it" claims in reports; questions match whole words ("program" is not "RAM").
- Network reset and icon cache tools always finish their steps; slow Windows tools time out instead of hanging; winget can't hang the app.
- UI: dialogs closed with ✕ open again, Esc and keyboard focus work in dialogs, switches never show a state that didn't save, shutdown timer asks first, deep RAM clean is no longer pre-ticked, clearer error states, stronger text contrast, and History files Optimizer changes under Optimizer.
- Releases check that all version numbers match and only run from main; CI lints the desktop app.

Lighter
- Closing the window frees the WebView (~100 MB); Sweeplark keeps running in the tray. Starting with Windows creates no window at all.
- The tray reads CPU/RAM/GPU only while your mouse is over the icon.
- The local AI engine is started with a private key, so other programs can't use it.

Changed
- "Recommended" no longer includes Fast Startup off, background apps off or Edge AI policies (each has side effects; still available).
- Releases run all tests and the UI type check before building.

## 1.4.0

First public release: cleaner, Boost, Optimizer (104 tweaks), Monitor, Storage, Startup, Health, Tools, offline AI assistant, background agent, tray, updates.
