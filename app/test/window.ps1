# A window for the trial: what is written into it goes into $Out when Save is pressed; Sign in opens Windows' own password
# window, which signs in nowhere, and writes there what it was given.
param([Parameter(Mandatory)][string]$Out)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Ask {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Info { public int Size; public IntPtr Parent; public string Message, Caption; public IntPtr Banner; }
  [DllImport("credui.dll", CharSet = CharSet.Unicode, EntryPoint = "CredUIPromptForWindowsCredentialsW")]
  static extern int Prompt(ref Info i, int error, ref uint package, IntPtr a, uint b, out IntPtr data, out uint size, ref bool save, int flags);
  [DllImport("credui.dll", CharSet = CharSet.Unicode, EntryPoint = "CredUnPackAuthenticationBufferW")]
  static extern bool Unpack(int flags, IntPtr data, uint size, StringBuilder user, ref int u, StringBuilder domain, ref int d, StringBuilder word, ref int w);
  public static string Open(IntPtr parent) {
    var i = new Info { Parent = parent, Caption = "Trial", Message = "Only a trial" }; i.Size = Marshal.SizeOf(typeof(Info));
    uint package = 0, size; IntPtr data; bool save = false;
    int code = Prompt(ref i, 0, ref package, IntPtr.Zero, 0, out data, out size, ref save, 1);
    if (code != 0) return "closed: " + code;
    int u = 512, d = 512, w = 512; StringBuilder user = new StringBuilder(u), domain = new StringBuilder(d), word = new StringBuilder(w);
    return Unpack(0, data, size, user, ref u, domain, ref d, word, ref w) ? user + "|" + word : "not readable";
  }
}
"@
$form = New-Object Windows.Forms.Form -Property @{ Text = "Perecix trial window"; ClientSize = "420,150"; StartPosition = "Manual"; Location = "560,500" }
$name = New-Object Windows.Forms.TextBox -Property @{ AccessibleName = "Name"; Left = 12; Top = 12; Width = 390 }
$other = New-Object Windows.Forms.TextBox -Property @{ AccessibleName = "Other"; Text = "old"; Left = 12; Top = 48; Width = 390 }
$save = New-Object Windows.Forms.Button -Property @{ Text = "Save"; Left = 12; Top = 92; Width = 120; Height = 34 }
$sign = New-Object Windows.Forms.Button -Property @{ Text = "Sign in"; Left = 150; Top = 92; Width = 120; Height = 34 }
$save.Add_Click({ [IO.File]::WriteAllText("$Out-saved.txt", "$($name.Text)|$($other.Text)") })
$sign.Add_Click({ [IO.File]::WriteAllText("$Out-signed.txt", [Ask]::Open($form.Handle)) })
$form.Controls.AddRange(@($name, $other, $save, $sign))
[void]$form.ShowDialog()
