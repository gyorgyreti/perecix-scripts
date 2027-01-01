# The installer on a clean Windows, as a user meets it: installed as administrator, a script is approved and started with a
# real mouse, it works in another program's window and in Windows' own password window, then update and uninstall.
# Only for a machine that is thrown away. How the pages work inside: app/test/drive.py.
param([Parameter(Mandatory)][string]$Setup, [string]$Shots = "screenshots")
$ErrorActionPreference = "Stop"
if ($env:GITHUB_ACTIONS -ne "true" -and -not ($env:PERECIX_GUEST -eq "1" -and (Test-Path -LiteralPath 'C:\ProgramData\perecix-disposable' -PathType Leaf))) { throw "Requires a disposable desktop" }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[W]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force $Shots | Out-Null
$Setup = (Resolve-Path $Setup).Path
function Shot($name) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $img = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($img).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $img.Save((Join-Path (Resolve-Path $Shots) "$name.png"))
}
function Fail($m) { Shot "error"; echo "::error title=Trial::$m"; exit 1 }
function Ok($m) { echo "::notice title=Trial::$m" }
function Until($seconds, [scriptblock]$cond) {
  $t = Get-Date
  while (((Get-Date) - $t).TotalSeconds -lt $seconds) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 300 }
  return $false
}

$dir = Join-Path $env:ProgramFiles "Perecix Scripts"
$exe = Join-Path $dir "perecix-scripts.exe"
$data = Join-Path $env:ProgramData "Perecix Scripts"
$files = Join-Path $env:USERPROFILE "Perecix Scripts"
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$entry = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Perecix Scripts"
if ((Test-Path $dir) -or (Test-Path $data)) { Fail "it is already on this computer" }

# --- the app's window, seen as a screen reader sees it, and clicked with the mouse ---
$A = [Windows.Automation.AutomationElement]
$title = "Perecix Scripts"
function Main {
  $named = New-Object Windows.Automation.PropertyCondition $A::NameProperty, $script:title
  foreach ($w in $A::RootElement.FindAll("Children", $named)) { if ((Get-Process -Id $w.Current.ProcessId).ProcessName -eq "perecix-scripts") { return $w } }
}
function Find($text, $kind = "Button", $whole = $false) {
  $w = Main; if (-not $w) { return }
  $of = New-Object Windows.Automation.PropertyCondition $A::ControlTypeProperty, ([Windows.Automation.ControlType]::$kind)
  foreach ($e in $w.FindAll("Descendants", $of)) {
    try {
      $name = $e.Current.Name.Trim()
      if (-not $(if ($whole) { $name -eq $text } else { $name.StartsWith($text) }) -or -not $e.Current.IsEnabled) { continue }
      if (-not $e.Current.IsOffscreen) { return $e }
      $e.GetCurrentPattern([Windows.Automation.ScrollItemPattern]::Pattern).ScrollIntoView()
    } catch {}
  }
}
function Press($x, $y) {
  [W]::SetCursorPos([int]$x, [int]$y) | Out-Null; Start-Sleep -Milliseconds 200
  [W]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 80; [W]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
  Start-Sleep -Milliseconds 500
}
function Click($text, $kind = "Button", $seconds = 30, [switch]$Whole) {
  if (-not (Until $seconds { $script:found = Find $text $kind $Whole; $script:found })) { Fail "it is not in the window: $text" }
  Start-Sleep -Milliseconds 500  # it may still move
  $r = (Find $text $kind $Whole).Current.BoundingRectangle
  Press ($r.X + $r.Width / 2) ($r.Y + $r.Height / 2)
}
function Front {
  if (-not (Until 60 { Main })) { Fail "the window of the app did not open" }
  $h = [IntPtr](Main).Current.NativeWindowHandle
  [W]::ShowWindow($h, 3) | Out-Null; Start-Sleep 1
  # Windows lets no program bring another one forward, only the user: a click on its title bar.
  $r = (Main).Current.BoundingRectangle
  Press ($r.X + $r.Width / 4) ($r.Y + 20)
}

# --- installing, with three made-up scripts already in the folder ---
New-Item -ItemType Directory -Force $files | Out-Null
$head = "# /// script`n# requires-python = `">=3.13`"`n# dependencies = []`n#`n# [tool.perecix]`n# name = `"{0}`"`n# description = `"Trial`"`n# version = 1`n# systems = [`"windows`"]`n# uses = [{1}]`n# ///`n`n"
$fill = ($head -f "Fill in", '"ui:Perecix trial window", "clipboard"') + @'
from perecix import clipboard, result, step, ui

with step("Writing"):
    w = ui.window("Perecix trial window")
    w.field("Name").type("Árvíztűrő 12")
    clipboard.set("pasted űrlap")
    w.field("Other").clear().paste()

with step("Saving"):
    w.button("Save").click()

result(window=w.title)
'@
$sign = ($head -f "Sign in", '"ui:Perecix trial window", "password-window", "clipboard"') + @'
from perecix import clipboard, step, ui

with step("Signing in"):
    ui.window("Perecix trial window").button("Sign in").click()
    w = ui.password_window()
    w.field().type("made-up")
    clipboard.set("Not-a-real-1")
    w.password().paste()
    w.press("Enter")
    w.wait_closed()
'@
# The app has a folder of its own for what is temporary, so the script is told where to write.
$own = ($head -f "Own page", '') + @'
import pathlib
from perecix import page, step

HTML = "<h1>Trial</h1><button class='btn'></button><script>const b = document.querySelector('button'); b.textContent = perecix.data; b.onclick = () => perecix.done(perecix.data + ' pressed')</script>"
with step("Asking"):
    got = [page.show(HTML, name, width=640, height=420) for name in ("First", "Second")]
pathlib.Path(r"OUT").write_text("|".join(map(str, got)))
'@
[IO.File]::WriteAllText("$files\own.py", ($own -replace "`r", "").Replace("OUT", (Join-Path $env:TEMP "perecix-trial-page.txt")))
[IO.File]::WriteAllText("$files\fill.py", ($fill -replace "`r", ""))
[IO.File]::WriteAllText("$files\sign.py", ($sign -replace "`r", ""))

$p = Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
if ($p.ExitCode) { Fail "the installer's exit code is $($p.ExitCode)" }
foreach ($f in "perecix-scripts.exe", "perecix-scripts-mcp.exe", "uv.exe", "uv-LICENSE.txt") {
  if (-not (Test-Path (Join-Path $dir $f))) { Fail "$f is not in $dir" }
}
# Where the Perecix app looks for it.
$e = Get-ItemProperty $entry
if ($e.InstallLocation.Trim('"') -ne $dir -or -not $e.DisplayVersion) { Fail "its entry among the installed programs is not right: $($e.InstallLocation), $($e.DisplayVersion)" }
$app = Start-Process $exe -PassThru
Front
$again = Start-Process $exe -PassThru
if (-not (Until 15 { $again.HasExited })) { Fail "a second one is running" }

# Nobody but an administrator may write where the approved scripts are.
foreach ($f in $data, (Join-Path $data "users"), (Join-Path $data "users\$sid")) {
  $acl = Get-Acl $f
  if ($acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -notin "S-1-5-32-544", "S-1-5-18") { Fail "the owner of $f is $($acl.Owner)" }
  foreach ($r in $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
    if ($r.IdentityReference.Value -in "S-1-5-32-544", "S-1-5-18") { continue }
    if ($r.FileSystemRights -band ([Security.AccessControl.FileSystemRights]"WriteData, AppendData, WriteAttributes, WriteExtendedAttributes, Delete, DeleteSubdirectoriesAndFiles, ChangePermissions, TakeOwnership")) { Fail "$($r.IdentityReference) can write $f" }
  }
}
if (-not (Until 120 { Test-Path (Join-Path $data "python\versions\*\python.exe") })) { Fail "it has not downloaded its Python" }
Shot "1-installed"
Ok "installed as administrator, its folder is protected, its own Python is there"

# --- approving and running with the mouse ---
$out = Join-Path $env:TEMP "perecix-trial"
$window = Start-Process pwsh -ArgumentList "-NoProfile", "-File", "`"$PSScriptRoot\window.ps1`"", "-Out", "`"$out`"" -PassThru -NoNewWindow  # hidden would hide its window too
$byName = New-Object Windows.Automation.PropertyCondition $A::NameProperty, "Perecix trial window"
if (-not (Until 60 { $A::RootElement.FindFirst("Children", $byName) })) { Fail "the trial's own window did not open" }
foreach ($s in @("Fill in", "saved", "Árvíztűrő 12|pasted űrlap"), @("Sign in", "signed", "made-up|Not-a-real-1")) {
  Front
  Click "For approval"
  Click $s[0]
  Start-Sleep 2
  Shot "2-$($s[1])-review"
  if (Test-Path "$out-$($s[1]).txt") { Fail "it ran without being approved" }
  Click "Approve"
  Click "Start" -Whole  # the list beside it has "Start: <name>" for each script
  $f = "$out-$($s[1]).txt"
  if (-not (Until 60 { Test-Path $f })) { Fail "the script '$($s[0])' has not done its work" }
  Start-Sleep 3
  Shot "3-$($s[1])-done"
  $got = [IO.File]::ReadAllText($f)
  if ($got -ne $s[2]) { Fail "the script '$($s[0])' has written: $got" }
}
$window | Stop-Process
Ok "a script writes, pastes and clicks in another window, and fills in Windows' own password window"

# --- a script's own window, in the app that runs as administrator: the second page comes in the place of the first ---
Front
Click "For approval"
Click "Own page"
Start-Sleep 2
Click "Approve"
Click "Start" -Whole
$title = "Own page – Perecix Scripts"
Click "First"
Click "Second"
if (-not (Until 30 { Test-Path "$out-page.txt" })) { Fail "the script's own window has given nothing back" }
$got = [IO.File]::ReadAllText("$out-page.txt")
if ($got -ne "First pressed|Second pressed") { Fail "the script's own window has given back: $got" }
if (-not (Until 15 { -not (Main) })) { Fail "the script's own window stayed open" }
$title = "Perecix Scripts"
Ok "a script opens its own window, and gets back what was pressed in it"

# --- starting with the computer: a scheduled task, as administrator ---
Front
Click "Settings"
Click "Start with the computer" "CheckBox"
if (-not (Until 10 { schtasks /query /tn "Perecix Scripts" 2>$null })) { Fail "there is no scheduled task for starting with the computer" }
if ((schtasks /query /tn "Perecix Scripts" /xml | Out-String) -notmatch "HighestAvailable") { Fail "the task would not start it as administrator" }
Ok "it starts with the computer"

# --- update over the running app: the built-in updater starts the installer with these switches ---
$approved = @(Get-ChildItem (Join-Path $data "users\$sid\approved") -File).Count
$old = (Get-Process perecix-scripts).Id
$p = Start-Process $Setup -ArgumentList "/P", "/UPDATE", "/R", "/ARGS" -PassThru
if (-not $p.WaitForExit(120000)) { Fail "the update got stuck" }
if ($p.ExitCode) { Fail "the update's exit code is $($p.ExitCode)" }
if (-not (Until 30 { $n = Get-Process perecix-scripts -ErrorAction SilentlyContinue; $n -and $n.Id -ne $old })) { Fail "the app did not start again after the update" }
Front
if (-not $approved -or @(Get-ChildItem (Join-Path $data "users\$sid\approved") -File).Count -lt $approved) { Fail "the approved scripts are gone after the update" }
schtasks /query /tn "Perecix Scripts" | Out-Null
if ($LASTEXITCODE) { Fail "it does not start with the computer after the update" }
Shot "4-updated"
Ok "it starts again by itself after an update, the approvals were kept"

# --- uninstalling: the scripts stay ---
$p = Start-Process (Join-Path $dir "uninstall.exe") -ArgumentList "/S" -Wait -PassThru
if (-not (Until 60 { -not (Test-Path $entry) })) { Fail "it is still among the installed programs" }
if (Test-Path $exe) { Fail "the program stayed" }
if (Get-Process perecix-scripts -ErrorAction SilentlyContinue) { Fail "it still runs after uninstalling" }
schtasks /query /tn "Perecix Scripts" 2>$null | Out-Null
if (-not $LASTEXITCODE) { Fail "it would still start with the computer" }
if (-not (Test-Path "$files\fill.py")) { Fail "the user's scripts are gone" }
Ok "uninstalled, the user's scripts stayed"
exit 0
