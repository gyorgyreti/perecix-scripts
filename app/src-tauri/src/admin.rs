//! The app runs as administrator, so what it runs must not be changed by a program that does not: its folder can be written
//! only by administrators, and what other programs could set for it is not taken over.

use std::path::{Path, PathBuf};

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        GetSecurityDescriptorDacl, GetTokenInformation, TokenUser, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
        TOKEN_USER,
    };
    use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain([0]).collect()
    }

    unsafe fn sid_text(sid: *mut core::ffi::c_void) -> String {
        let mut p = std::ptr::null_mut();
        if unsafe { ConvertSidToStringSidW(sid, &mut p) } == 0 {
            return String::new();
        }
        let n = (0..200).take_while(|i| unsafe { *p.add(*i) } != 0).count();
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
        unsafe { LocalFree(p.cast()) };
        s
    }

    /// Who is signed in.
    pub fn user_sid() -> String {
        unsafe {
            let mut t: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) == 0 {
                return String::new();
            }
            // As numbers of 8 bytes, for the pointer at its beginning.
            let (mut b, mut n) = ([0u64; 32], 0);
            let ok = GetTokenInformation(t, TokenUser, b.as_mut_ptr().cast(), 256, &mut n) != 0;
            CloseHandle(t);
            if ok { sid_text((*b.as_ptr().cast::<TOKEN_USER>()).User.Sid) } else { String::new() }
        }
    }

    /// A list of rights from its text form.
    pub struct Rights(PSECURITY_DESCRIPTOR);
    unsafe impl Send for Rights {}

    impl Rights {
        pub fn new(sddl: &str) -> std::io::Result<Self> {
            let mut d = std::ptr::null_mut();
            let ok = unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(sddl).as_ptr(), 1, &mut d, std::ptr::null_mut()) };
            if ok == 0 { Err(std::io::Error::last_os_error()) } else { Ok(Self(d)) }
        }
        pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
            SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: self.0, bInheritHandle: 0 }
        }
    }
    impl Drop for Rights {
        fn drop(&mut self) {
            unsafe { LocalFree(self.0) };
        }
    }

    fn owner(path: &Path) -> String {
        unsafe {
            let (mut sid, mut d) = (std::ptr::null_mut(), std::ptr::null_mut());
            if GetNamedSecurityInfoW(wide(path).as_ptr(), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, &mut sid, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut d) != 0 {
                return String::new();
            }
            let s = sid_text(sid);
            LocalFree(d);
            s
        }
    }

    /// A folder that only administrators can write. `reader` (a SID, or `BU` for every user) may look into it.
    pub fn protected(path: &Path, reader: &str) -> std::io::Result<()> {
        const ADMINS: [&str; 2] = ["S-1-5-32-544", "S-1-5-18"];
        let rights = Rights::new(&format!("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;{reader})"))?;
        // Anybody can make a folder in ProgramData. One that was not made by us may have anything in it, or be a link elsewhere.
        if let Ok(m) = std::fs::symlink_metadata(path) {
            if m.file_type().is_symlink() || !m.is_dir() || !ADMINS.contains(&owner(path).as_str()) {
                let aside = path.with_extension(format!("not-ours-{}", scripts_core::now()));
                std::fs::rename(path, aside)?;
            }
        }
        if !path.exists() {
            let a = rights.attributes();
            if unsafe { CreateDirectoryW(wide(path).as_ptr(), &a) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        let (mut there, mut dacl, mut by_default) = (0, std::ptr::null_mut(), 0);
        let r = unsafe {
            GetSecurityDescriptorDacl(rights.0, &mut there, &mut dacl, &mut by_default);
            SetNamedSecurityInfoW(wide(path).as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, std::ptr::null_mut(), std::ptr::null_mut(), dacl, std::ptr::null())
        };
        if r != 0 || !ADMINS.contains(&owner(path).as_str()) {
            return Err(std::io::Error::other("the folder of the app could not be protected"));
        }
        Ok(())
    }

    /// The folders of the app: what every user shares (Python), and what is this user's.
    pub fn folders() -> std::io::Result<(PathBuf, PathBuf)> {
        // Not from the environment, which the user's other programs can set.
        let key = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders")?;
        let base = PathBuf::from(key.get_value::<String, _>("Common AppData")?).join("Perecix Scripts");
        let sid = user_sid();
        if sid.is_empty() {
            return Err(std::io::Error::other("the user is not known"));
        }
        protected(&base, "BU")?;
        protected(&base.join("users"), "BU")?;
        let own = base.join("users").join(&sid);
        protected(&own, &sid)?;
        // An update is downloaded into the folder of temporary files and started from there. In the user's own one another
        // program could change it between the two.
        let temp = own.join("temp");
        std::fs::create_dir_all(&temp)?;
        let old = |f: &std::fs::DirEntry| f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 86_400));
        for f in std::fs::read_dir(&temp)?.flatten().filter(old) {
            let _ = if f.path().is_dir() { std::fs::remove_dir_all(f.path()) } else { std::fs::remove_file(f.path()) };
        }
        std::env::set_var("TEMP", &temp);
        std::env::set_var("TMP", &temp);
        Ok((base.join("python"), own))
    }

    /// The user's other programs could open the app's pages with these for themselves.
    pub fn clean_environment() {
        for (k, _) in std::env::vars_os() {
            let name = k.to_string_lossy().to_uppercase();
            // The trials take their pictures through this one.
            if name.starts_with("WEBVIEW2_") && !cfg!(feature = "drive") || name.starts_with("PYTHON") || name.starts_with("UV_") {
                std::env::remove_var(k);
            }
        }
    }

    // ---- Starting with the system. Windows starts a program as administrator only from a scheduled task.

    const TASK: &str = "Perecix Scripts";

    fn schtasks(args: &[&str]) -> bool {
        let system = PathBuf::from(r"C:\Windows\System32\schtasks.exe");
        Command::new(system).args(args).creation_flags(0x0800_0000).output().is_ok_and(|o| o.status.success())
    }
    pub fn autostart() -> bool {
        schtasks(&["/query", "/tn", TASK])
    }
    pub fn set_autostart(on: bool, dir: &Path) -> bool {
        if !on {
            return !autostart() || schtasks(&["/delete", "/tn", TASK, "/f"]);
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let file = dir.join("autostart.xml");
        let text: Vec<u8> = std::iter::once(0xFEFF).chain(task(&exe.to_string_lossy(), &user_sid()).encode_utf16()).flat_map(u16::to_le_bytes).collect();
        let ok = std::fs::write(&file, text).is_ok() && schtasks(&["/create", "/tn", TASK, "/xml", &file.to_string_lossy(), "/f"]);
        let _ = std::fs::remove_file(file);
        ok
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn folders() -> std::io::Result<(PathBuf, PathBuf)> {
        Err(std::io::Error::other("the Mac comes later"))
    }
    pub fn clean_environment() {}
    pub fn autostart() -> bool {
        false
    }
    pub fn set_autostart(_on: bool, _dir: &Path) -> bool {
        false
    }
}

pub use imp::*;

/// With no time limit, also on battery; the usual settings of a task would stop the app after three days.
#[cfg_attr(not(windows), allow(dead_code))]
fn task(exe: &str, sid: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{exe}"</Command><Arguments>{}</Arguments></Exec></Actions>
</Task>"#,
        perecix_desktop::autostart::ARG
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_task_runs_this_program_as_administrator() {
        let t = super::task(r"C:\Program Files\A & B\x.exe", "S-1-5-21-1");
        assert!(t.contains(r#"<Command>"C:\Program Files\A &amp; B\x.exe"</Command><Arguments>--autostart</Arguments>"#) && t.contains("HighestAvailable") && t.contains("PT0S"));
    }

    #[cfg(windows)]
    #[test]
    fn who_is_signed_in() {
        assert!(super::user_sid().starts_with("S-1-"));
        assert!(super::Rights::new("D:P(A;;GA;;;BA)").is_ok() && super::Rights::new("nothing").is_err());
    }
}
