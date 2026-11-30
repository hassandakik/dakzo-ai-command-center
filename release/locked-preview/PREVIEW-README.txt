DAKZO LOCKED RELEASE PREVIEW 0.1.0 (LOCAL OWNER ONLY)
===================================================
This is an unsigned, side-by-side Windows x64 preview, not a production or
unrestricted autonomous coding assistant. It contains only the packaged status
UI, blocked synthetic request registry and persisted stop latch. No model,
worker, shell, repository, Git remote, or general execution is available.
The accepted development/lab source remains separate.

Requirements: Windows x64, existing Microsoft Edge WebView2 Runtime, standard
current-user permissions. No prerequisites are automatically downloaded.
Do not disable or bypass Windows security warnings or protections. If the
binary is blocked or a runtime is missing, stop and report the issue.

Keep the original release ZIP and its independently reviewed SHA-256. Extract
into a NEW directory. Check the ZIP SHA-256 before extracting and check
package-manifest.json SHA-256 against the qualification acceptance record.
The installer is a PowerShell side-by-side file-copy installer, not MSI/NSIS.
It does not elevate, create a service, add startup entries, or change policy.
From the extracted package directory (ordinary PowerShell):
  & .\Install-DAKZO-LockedPreview.ps1 -Action Install -Confirmed -ExpectedManifestSha256 '<verified manifest SHA256>'
  & .\Install-DAKZO-LockedPreview.ps1 -Action Launch -Confirmed -ExpectedManifestSha256 '<verified manifest SHA256>'
Use the same command with -Action Verify to verify installed files. To roll
back this exact preview version, close it normally and use -Action Retire.
This moves its binary package into a separate retired folder without deletion.
-Action Restore restores it, with full hash readback. Never run rollback from
inside the installed folder; use the original extracted package.

Install root: %LOCALAPPDATA%\DAKZO-LockedPreview\versions\<run-id>
Retired versions: %LOCALAPPDATA%\DAKZO-LockedPreview\retired\<run-id>
Preview app data: %LOCALAPPDATA%\com.dakzo.releasepreview11f
The preview app-data directory is shared by versions of THIS locked preview
and is deliberately preserved on retire/restore. Do not import or point the
preview at the development database (%LOCALAPPDATA%\com.dakzo.foundationpreview).
No migration of old user data is provided or authorized.

In the GUI, Create blocked sample request stores one inert synthetic metadata
record. Emergency stop records a durable latch, not a guarantee of any worker
termination (there is no worker in this preview). Close normally with X.

DEPENDENCIES.json is a lockfile inventory, NOT a vulnerability or license
review, runtime SBOM, or proof of trusted dependency provenance. This is not
approved for redistribution or public release. RELEASE-LIMITATIONS.json lists
remaining production gates. File hashes support integrity review, not signer
identity. No signing certificate or timestamping service was used.

Browser extensions and devtools are configured off. General browser keyboard
shortcut suppression is not implemented or certified on the pinned Tauri version.
Do not treat UI restrictions as an OS-level security boundary.
