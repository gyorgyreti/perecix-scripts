# Only for a machine that is thrown away: closes the first questions of a new Windows, gives this user the new Notepad, and
# runs the tests of scripts-desk that need a real screen and keyboard.
if ($env:GITHUB_ACTIONS -ne "true") { throw "Requires a disposable desktop" }
$ErrorActionPreference = "Continue"
cmd /c "cargo test -p scripts-desk --no-run 2>&1" | Select-Object -Last 3
Get-Process | Where-Object { $_.ProcessName -match "WWAHost|OOBE|CloudExperience" } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep 5
$n = Get-AppxPackage -AllUsers *WindowsNotepad*
"Notepad $($n.Version)"
Add-AppxPackage -DisableDevelopmentMode -Register "$($n.InstallLocation)\AppxManifest.xml"
$env:PERECIX_TEST_NOTEPAD = "$env:LOCALAPPDATA\Microsoft\WindowsApps\notepad.exe"
if (-not (Test-Path $env:PERECIX_TEST_NOTEPAD)) { "::error::the new Notepad is not here"; exit 1 }
cmd /c "cargo test -p scripts-desk -- --ignored --nocapture --test-threads 1 2>&1"
exit $LASTEXITCODE
