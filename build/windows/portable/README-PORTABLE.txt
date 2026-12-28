========================================================================
BLOCKADS DESKTOP: PORTABLE MODE DISTRIBUTION
========================================================================

Welcome to BlockAds Desktop (Portable Edition).

1. WHAT IS PORTABLE MODE?
-------------------------
In Portable Mode, BlockAds Desktop operates self-contained. All persistent
application state, including the SQLite database (blockads.db), filter
snapshots, query logs, and user configuration, is stored inside a local
"data" directory right next to blockads-desktop.exe.

Portable Mode activates automatically because "portable.marker" is
present in this directory.

2. RUNTIME PREREQUISITES
-------------------------
- Operating System: 64-bit Windows 10 or Windows 11 (x64).
- WebView2 Runtime: Microsoft Edge WebView2 Runtime is required by Tauri v2.
  (Preinstalled on Windows 11 and up-to-date Windows 10 systems.
  If missing, download the Evergreen Bootstrapper from:
  https://developer.microsoft.com/en-us/microsoft-edge/webview2/)
- Directory Permissions: Place this folder in a writable location (for
  example, C:\Tools\BlockAds or a writable USB flash drive). Read-only
  locations are refused rather than falling back to host app data.

3. HOW TO RUN
-------------
Double-click `blockads-desktop.exe` to launch the application.
On first run, it initializes `data/blockads.db` and binds the local DNS
engine on loopback port 53 (or an ephemeral loopback port if port 53 is
already in use by another DNS service).

To route Windows system-wide DNS through BlockAds, run the app as
administrator and toggle protection on in the dashboard.

4. BACKUP AND RESTORATION
-------------------------
- To back up your settings, custom rules, and filter subscriptions, copy
  the entire `data/` folder.
- To move BlockAds Desktop to another PC or USB drive, copy the entire
  portable directory.
- No files are written to %APPDATA% or %LOCALAPPDATA% in portable mode.

5. START WITH WINDOWS IN PORTABLE MODE
---------------------------------------
If you enable "Start with Windows" in Settings while in portable mode, the
application registers its current executable path in your personal Windows
Run registry key (HKCU). If you move the portable folder later, Settings
reports that the stored path points to another location or a missing file.

6. SYSTEM PRIVACY AND BOUNDARIES
---------------------------------
BlockAds Desktop does not install kernel drivers or Windows services, and
it never modifies Windows adapter DNS settings unless you explicitly turn
on protection with administrator privileges. Allowed queries are forwarded
over encrypted DNS-over-HTTPS (DoH) without plaintext DNS fallback.

========================================================================
Project repository: https://github.com/RusdiEneri/BlockAds-Desktop
License: MIT License
========================================================================
