# Trial: does Windows' own password window accept input from another program?
# It opens its own password window and sends made-up text to it. It signs in nowhere, needs no real name or password,
# and prints only yes or no.
param([switch]$CheckOnly)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class PasswordWindowTrial {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct UiInfo { public int Size; public IntPtr Parent; public string Message; public string Caption; public IntPtr Banner; }
    [StructLayout(LayoutKind.Sequential)]
    struct Key { public ushort Vk; public ushort Scan; public uint Flags; public uint Time; public IntPtr Extra; }
    [StructLayout(LayoutKind.Sequential)]
    struct Mouse { public int X, Y; public uint Data, Flags, Time; public IntPtr Extra; }
    [StructLayout(LayoutKind.Explicit)]
    struct Either { [FieldOffset(0)] public Key Key; [FieldOffset(0)] public Mouse Mouse; }
    [StructLayout(LayoutKind.Sequential)]
    struct Input { public uint Type; public Either Data; }

    [DllImport("credui.dll", CharSet = CharSet.Unicode, EntryPoint = "CredUIPromptForWindowsCredentialsW")]
    static extern int Prompt(ref UiInfo info, int error, ref uint package, IntPtr inBuffer, uint inSize,
        out IntPtr outBuffer, out uint outSize, ref bool save, int flags);
    [DllImport("credui.dll", CharSet = CharSet.Unicode, SetLastError = true, EntryPoint = "CredUnPackAuthenticationBufferW")]
    static extern bool Unpack(int flags, IntPtr buffer, uint size, StringBuilder user, ref int userSize,
        StringBuilder domain, ref int domainSize, StringBuilder password, ref int passwordSize);
    [DllImport("ole32.dll")] static extern void CoTaskMemFree(IntPtr p);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint count, Input[] inputs, int size);

    public static volatile bool Closed;
    public static int Code = -1;
    public static string User = "", Password = "";

    public static void Open(IntPtr parent, string caption, string message) {
        var thread = new Thread(() => {
            var info = new UiInfo { Parent = parent, Caption = caption, Message = message };
            info.Size = Marshal.SizeOf(typeof(UiInfo));
            uint package = 0, size = 0; IntPtr buffer = IntPtr.Zero; bool save = false;
            Code = Prompt(ref info, 0, ref package, IntPtr.Zero, 0, out buffer, out size, ref save, 1);
            if (Code == 0) {
                int u = 512, d = 512, p = 512;
                StringBuilder user = new StringBuilder(u), domain = new StringBuilder(d), password = new StringBuilder(p);
                if (Unpack(0, buffer, size, user, ref u, domain, ref d, password, ref p)) {
                    User = user.ToString(); Password = password.ToString();
                }
                CoTaskMemFree(buffer);
            }
            Closed = true;
        });
        thread.IsBackground = true;
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
    }

    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, uint id);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool GetTokenInformation(IntPtr token, int kind, IntPtr data, int size, out int needed);
    [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthority(IntPtr sid, int index);
    [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthorityCount(IntPtr sid);

    // 8192 is an ordinary program, 12288 one that runs as administrator.
    public static string Level(uint id) {
        IntPtr process = OpenProcess(0x1000, false, id), token;
        if (process == IntPtr.Zero) return "not readable, error " + Marshal.GetLastWin32Error();
        try {
            if (!OpenProcessToken(process, 8, out token)) return "no token, error " + Marshal.GetLastWin32Error();
            int size; IntPtr data = Marshal.AllocHGlobal(256);
            try {
                if (!GetTokenInformation(token, 25, data, 256, out size)) return "no level, error " + Marshal.GetLastWin32Error();
                IntPtr sid = Marshal.ReadIntPtr(data);
                return Marshal.ReadInt32(GetSidSubAuthority(sid, Marshal.ReadByte(GetSidSubAuthorityCount(sid)) - 1)).ToString();
            } finally { Marshal.FreeHGlobal(data); CloseHandle(token); }
        } finally { CloseHandle(process); }
    }
    public static uint Front() { uint id; GetWindowThreadProcessId(GetForegroundWindow(), out id); return id; }
    public static string Target = "";
    public static bool InFront() {
        try { return Process.GetProcessById((int)Front()).ProcessName == Target; } catch { return false; }
    }
    static Input Press(ushort vk, ushort scan, uint flags) {
        var i = new Input { Type = 1 };
        i.Data.Key = new Key { Vk = vk, Scan = scan, Flags = flags };
        return i;
    }
    // Every sending looks first at what is in front, so nothing can get into another window.
    static bool Send(Input[] keys) {
        return InFront() && SendInput((uint)keys.Length, keys, Marshal.SizeOf(typeof(Input))) == keys.Length;
    }
    public static bool Type(string text) {
        foreach (char c in text) {
            if (!Send(new[] { Press(0, c, 4), Press(0, c, 6) })) return false;
            Thread.Sleep(15);
        }
        return true;
    }
    public static bool Tab() { return Send(new[] { Press(9, 0, 0), Press(9, 0, 2) }); }
    public static bool Paste() {
        return Send(new[] { Press(0x11, 0, 0), Press(0x56, 0, 0), Press(0x56, 0, 2), Press(0x11, 0, 2) });
    }
}
'@


Add-Type -AssemblyName System.Drawing
$log = Join-Path $env:TEMP 'perecix-password-window-trial.log'
Set-Content $log 'trial' -Encoding utf8
function Write-Log([string]$Text) { Add-Content $log $Text -Encoding utf8; Write-Output $Text | Out-Host }
function Wait-Pumping([scriptblock]$Test, [double]$Seconds) {
    $end = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $end) {
        [System.Windows.Forms.Application]::DoEvents()
        if (& $Test) { return $true }
        Start-Sleep -Milliseconds 50
    }
    $false
}
function Send-Text {
    $typed = [PasswordWindowTrial]::Type('keys-')
    [void](Wait-Pumping { $false } 0.4)
    [System.Windows.Forms.Clipboard]::SetText('paste-')
    $pasted = [PasswordWindowTrial]::Paste()
    [void](Wait-Pumping { $false } 0.6)
    [System.Windows.Forms.Clipboard]::Clear()
    "typing sent: $typed, paste sent: $pasted"
}
function Get-Seen([string]$Text) { "typing arrived: $($Text.Contains('keys-')), paste arrived: $($Text.Contains('paste-'))" }

$form = New-Object System.Windows.Forms.Form -Property @{
    Text = 'Perecix próba'; ClientSize = New-Object System.Drawing.Size(460, 150); StartPosition = 'CenterScreen'
    TopMost = $true; FormBorderStyle = 'FixedDialog'; MaximizeBox = $false; Font = New-Object System.Drawing.Font('Segoe UI', 10)
}
$label = New-Object System.Windows.Forms.Label -Property @{
    Text = 'Nyomd meg az Indítást, utána kb. 5 másodpercig ne nyúlj semmihez.'; Left = 14; Top = 14; Width = 430; Height = 44 }
$box = New-Object System.Windows.Forms.TextBox -Property @{ Left = 14; Top = 62; Width = 430 }
$button = New-Object System.Windows.Forms.Button -Property @{ Text = 'Indítás'; Left = 334; Top = 102; Width = 110; Height = 34 }
$form.Controls.AddRange(@($label, $box, $button))

$run = {
    try {
        $button.Enabled = $false
        # First our own field: it shows that the sending itself works.
        [PasswordWindowTrial]::Target = (Get-Process -Id $PID).ProcessName
        [void]$box.Focus()
        [void](Wait-Pumping { $false } 0.3)
        Write-Log "own field: $(Send-Text); $(Get-Seen $box.Text)"

        [PasswordWindowTrial]::Target = 'CredentialUIBroker'
        [PasswordWindowTrial]::Open($form.Handle, 'Perecix próba', 'Ez csak próba. Igazi jelszót ne írj ide.')
        $front = Wait-Pumping { [PasswordWindowTrial]::InFront() } 10
        $name = try { (Get-Process -Id ([PasswordWindowTrial]::Front())).ProcessName } catch { '?' }
        Write-Log "password window in front: $front (in front: $name)"
        foreach ($broker in @(Get-Process CredentialUIBroker -ErrorAction SilentlyContinue)) {
            Write-Log "level of the password window: $([PasswordWindowTrial]::Level($broker.Id)), ours: $([PasswordWindowTrial]::Level($PID))"
        }
        [void](Wait-Pumping { $false } 1.5)
        Write-Log "user name: $(Send-Text)"
        Write-Log "tab sent: $([PasswordWindowTrial]::Tab())"
        [void](Wait-Pumping { $false } 0.4)
        Write-Log "password: $(Send-Text)"
        $label.Text = 'Kész, nyomd meg a jelszóablakban az OK-t.'
        if (Wait-Pumping { [PasswordWindowTrial]::Closed } 180) {
            Write-Log "window closed with $([PasswordWindowTrial]::Code)"
            Write-Log "user name: $(Get-Seen ([PasswordWindowTrial]::User))"
            Write-Log "password: $(Get-Seen ([PasswordWindowTrial]::Password))"
        } else { Write-Log 'nobody closed the window' }
    } catch { Write-Log "error: $_" }
    $form.Close()
}
$button.Add_Click($run)
if ($CheckOnly) {
    $form.Add_Shown({ [PasswordWindowTrial]::Target = 'x'; Write-Log "shown; $(Send-Text); level $([PasswordWindowTrial]::Level($PID))"; $form.Close() })
}
$limit = New-Object System.Windows.Forms.Timer -Property @{ Interval = 480000 }
$limit.Add_Tick({ if ($button.Enabled) { Write-Log 'not started'; $form.Close() } })
$limit.Start()
[void]$form.ShowDialog()
