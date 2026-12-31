"""hidden.py <log> <program> [args]: runs it on a Windows desktop of its own that is never shown, so a trial does not get in
the way of who works at the computer. The clipboard is shared: a trial run so must leave it alone."""
import ctypes, subprocess, sys
from ctypes import wintypes as w
class SI(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("r1", w.LPWSTR), ("desk", w.LPWSTR), ("title", w.LPWSTR), *[(n, w.DWORD) for n in ("x", "y", "xs", "ys", "xc", "yc", "fill", "flags")], ("show", w.WORD), ("r2", w.WORD), ("r3", ctypes.c_void_p), ("i", w.HANDLE), ("o", w.HANDLE), ("e", w.HANDLE)]
class PI(ctypes.Structure):
    _fields_ = [("p", w.HANDLE), ("t", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]
import msvcrt, os
u, k = ctypes.WinDLL("user32", use_last_error=True), ctypes.WinDLL("kernel32", use_last_error=True)
u.CreateDesktopW.restype = w.HANDLE
name = f"perecix-trial-{os.getpid()}"
d = u.CreateDesktopW(name, None, None, 0, 0x10000000, None); assert d, ctypes.get_last_error()
f = open(sys.argv[1], "w"); h = msvcrt.get_osfhandle(f.fileno()); os.set_handle_inheritable(h, True)
n = open(os.devnull); nh = msvcrt.get_osfhandle(n.fileno()); os.set_handle_inheritable(nh, True)
s = SI(); s.cb = ctypes.sizeof(s); s.desk = name; s.flags = 0x100; s.i, s.o, s.e = nh, h, h
p = PI()
ok = k.CreateProcessW(None, ctypes.create_unicode_buffer(subprocess.list2cmdline(sys.argv[2:])), None, None, True, 0x08000000, None, None, ctypes.byref(s), ctypes.byref(p)); assert ok, ctypes.get_last_error()
k.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
k.WaitForSingleObject(p.p, 600000)
c = w.DWORD(); k.GetExitCodeProcess(w.HANDLE(p.p), ctypes.byref(c)); f.close(); print("exit", c.value); sys.exit(c.value)
