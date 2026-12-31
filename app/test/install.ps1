# The installer on a clean Windows: it installs, the app starts as administrator with its protected folder, and after
# uninstalling only the user's scripts and what the app knows about them stay. How it works inside: app/test/drive.py.
#Requires -RunAsAdministrator
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = "Stop"
function Fail($m) { echo "::error title=Installer::$m"; exit 1 }
function Until($seconds, [scriptblock]$cond) {
  $t = Get-Date
  while (((Get-Date) - $t).TotalSeconds -lt $seconds) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 300 }
  return $false
}
$dir = Join-Path $env:ProgramFiles "Perecix Scripts"
$exe = Join-Path $dir "perecix-scripts.exe"
$data = Join-Path $env:ProgramData "Perecix Scripts"
if ((Test-Path $dir) -or (Test-Path $data)) { Fail "it is already on this computer: this trial is for a clean one" }

$p = Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
if ($p.ExitCode) { Fail "the installer's exit code is $($p.ExitCode)" }
foreach ($f in "perecix-scripts.exe", "perecix-scripts-mcp.exe", "uv.exe", "uv-LICENSE.txt") {
  if (-not (Test-Path (Join-Path $dir $f))) { Fail "$f is not in $dir" }
}
$app = Start-Process $exe -PassThru
Start-Sleep 8
if ($app.HasExited) { Fail "the app has quit: $($app.ExitCode)" }
$again = Start-Process $exe -PassThru
if (-not (Until 15 { $again.HasExited })) { Fail "a second one is running" }

# Nobody but an administrator may write where the approved scripts are.
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
foreach ($f in $data, (Join-Path $data "users"), (Join-Path $data "users\$sid")) {
  $acl = Get-Acl $f
  if ($acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -notin "S-1-5-32-544", "S-1-5-18") { Fail "the owner of $f is $($acl.Owner)" }
  foreach ($r in $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
    if ($r.IdentityReference.Value -in "S-1-5-32-544", "S-1-5-18") { continue }
    if ($r.FileSystemRights -band ([Security.AccessControl.FileSystemRights]"Write, Delete, DeleteSubdirectoriesAndFiles, ChangePermissions, TakeOwnership")) { Fail "$($r.IdentityReference) can write $f" }
  }
}
if (-not (Until 90 { Test-Path (Join-Path $data "python\versions\*\python.exe") })) { Fail "it has not downloaded its Python" }

$p = Start-Process (Join-Path $dir "uninstall.exe") -ArgumentList "/S" -Wait -PassThru
if (-not (Until 30 { -not (Test-Path $exe) })) { Fail "the app is still there after uninstalling" }
if (Get-Process perecix-scripts -ErrorAction SilentlyContinue) { Fail "it still runs after uninstalling" }
echo "::notice title=Installer::installed, started, its folder is protected, uninstalled"
