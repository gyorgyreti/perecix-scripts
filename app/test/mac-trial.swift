// The hands of mac-trial.sh: a window of its own that a script fills in, and pressing buttons of the app with a real mouse.
//   trial trusted                    may it do this at all
//   trial window <file>              a window with two fields; its button writes what is in them into the file
//   trial click <process> <text>     the button (or check box) whose text begins with this; "=text": is exactly this
//   trial why <process>              after a paste that got lost: what is on the clipboard, and which way of pasting works in the
//                                    window of the trial (its own log, <file>.log, has the keys it has got)
//   trial free                       whether no key is held, as far as the system knows
//   trial windows <process>          the layer and the size of what is on the screen
import AppKit
import ApplicationServices

let args = CommandLine.arguments

func value(_ e: AXUIElement, _ name: String) -> CFTypeRef? {
    var v: CFTypeRef?
    return AXUIElementCopyAttributeValue(e, name as CFString, &v) == .success ? v : nil
}
func text(_ e: AXUIElement) -> [String] {
    let own = ["AXTitle", "AXDescription", "AXValue"].compactMap { value(e, $0) as? String }
    // The text of a button of a web page may be only in what is in it.
    let inside = (value(e, "AXChildren") as? [AXUIElement] ?? []).compactMap { value($0, "AXValue") as? String }
    return (own + [inside.joined(separator: " ")]).map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
}
func find(_ e: AXUIElement, _ wanted: String, _ depth: Int = 0) -> AXUIElement? {
    if depth > 60 { return nil }
    if ["AXButton", "AXCheckBox"].contains(value(e, "AXRole") as? String ?? ""), value(e, "AXEnabled") as? Bool != false {
        let whole = wanted.hasPrefix("="), w = whole ? String(wanted.dropFirst()) : wanted
        if text(e).contains(where: { whole ? $0 == w : $0.hasPrefix(w) }) { return e }
    }
    for c in value(e, "AXChildren") as? [AXUIElement] ?? [] {
        if let f = find(c, wanted, depth + 1) { return f }
    }
    return nil
}
func frame(_ e: AXUIElement) -> CGRect {
    var p = CGPoint.zero, s = CGSize.zero
    if let v = value(e, "AXPosition") { AXValueGetValue(v as! AXValue, .cgPoint, &p) }
    if let v = value(e, "AXSize") { AXValueGetValue(v as! AXValue, .cgSize, &s) }
    return CGRect(origin: p, size: s)
}
func click(_ pid: pid_t, _ wanted: String) -> Bool {
    let app = AXUIElementCreateApplication(pid), end = Date().addingTimeInterval(30)
    while Date() < end {
        AXUIElementSetAttributeValue(app, "AXFrontmost" as CFString, kCFBooleanTrue)
        if let e = find(app, wanted) {
            AXUIElementPerformAction(e, "AXScrollToVisible" as CFString)
            usleep(600_000)  // it may still move
            let r = frame(e), at = CGPoint(x: r.midX, y: r.midY)
            if r.width > 0 {
                for kind in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
                    CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: at, mouseButton: .left)?.post(tap: .cghidEventTap)
                    usleep(120_000)
                }
                usleep(500_000)
                return true
            }
        }
        usleep(300_000)
    }
    return false
}

/// Every way of pasting into the second field of the window, one after the other.
func why(_ pid: pid_t) {
    let board = NSPasteboard.general
    print("clipboard: number \(board.changeCount), types \((board.types ?? []).map(\.rawValue)), text \(board.string(forType: .string) ?? "none")")
    print("may post keys: \(CGPreflightPostEventAccess()), keyboard: \(CGEventSource.flagsState(.hidSystemState).rawValue)")
    let app = AXUIElementCreateApplication(pid)
    AXUIElementSetAttributeValue(app, "AXFrontmost" as CFString, kCFBooleanTrue)
    let fields = (value(app, "AXWindows") as? [AXUIElement] ?? []).flatMap { value($0, "AXChildren") as? [AXUIElement] ?? [] }.filter { value($0, "AXRole") as? String == "AXTextField" }
    guard let field = fields.first(where: { value($0, "AXDescription") as? String == "Other" }) else { return print("no field: \(fields.count)") }
    let command = CGEventFlags.maskCommand.rawValue
    func keys(_ source: CGEventSourceStateID?, _ tap: CGEventTapLocation, _ flags: UInt64, _ held: Bool, _ gap: UInt32) {
        let s = source.flatMap { CGEventSource(stateID: $0) }
        for (code, down) in held ? [(55, true), (9, true), (9, false), (55, false)] : [(9, true), (9, false)] {
            let e = CGEvent(keyboardEventSource: s, virtualKey: CGKeyCode(code), keyDown: down)!
            e.flags = CGEventFlags(rawValue: code == 55 && !down ? 0 : flags)
            e.post(tap: tap)
            usleep(gap)
        }
    }
    let ways: [(String, () -> Void)] = [
        ("as the app does it", { keys(nil, .cghidEventTap, command, true, 15_000) }),
        ("slower", { keys(nil, .cghidEventTap, command, true, 80_000) }),
        ("with the mark of the left key", { keys(nil, .cghidEventTap, command | 8, true, 15_000) }),
        ("without the key itself", { keys(nil, .cghidEventTap, command, false, 15_000) }),
        ("from a source", { keys(.hidSystemState, .cghidEventTap, command, true, 15_000) }),
        ("to the session", { keys(.combinedSessionState, .cgSessionEventTap, command, true, 15_000) }),
        ("from the menu", {
            let bar = value(app, "AXMenuBar").map { $0 as! AXUIElement }
            for m in bar.flatMap({ value($0, "AXChildren") as? [AXUIElement] }) ?? [] {
                for i in (value(m, "AXChildren") as? [AXUIElement] ?? []).flatMap({ value($0, "AXChildren") as? [AXUIElement] ?? [] }) where value(i, "AXTitle") as? String == "Paste" {
                    print("the menu item: enabled \(value(i, "AXEnabled") as? Bool ?? false), pressed \(AXUIElementPerformAction(i, "AXPress" as CFString) == .success)")
                }
            }
        }),
    ]
    for (name, paste) in ways {
        AXUIElementSetAttributeValue(field, "AXValue" as CFString, "" as CFString)
        AXUIElementSetAttributeValue(field, "AXFocused" as CFString, kCFBooleanTrue)
        usleep(300_000)
        paste()
        usleep(500_000)
        print("\(name): \(value(field, "AXValue") as? String ?? "none")")
    }
    // The same in a program that is not ours.
    let file = NSTemporaryDirectory() + "perecix-trial-note.txt"
    try! "".write(toFile: file, atomically: true, encoding: .utf8)
    let open = Process()
    open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    open.arguments = ["-a", "TextEdit", file]
    try! open.run()
    sleep(6)
    guard let edit = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.TextEdit").first else { return print("TextEdit does not run") }
    keys(nil, .cghidEventTap, command, true, 15_000)
    usleep(800_000)
    func area(_ e: AXUIElement, _ depth: Int = 0) -> AXUIElement? {
        if value(e, "AXRole") as? String == "AXTextArea" { return e }
        return depth > 8 ? nil : (value(e, "AXChildren") as? [AXUIElement] ?? []).lazy.compactMap { area($0, depth + 1) }.first
    }
    let e = AXUIElementCreateApplication(edit.processIdentifier)
    print("in TextEdit, in front \(edit.isActive): \(area(e).flatMap { value($0, "AXValue") as? String } ?? "none")")
    edit.forceTerminate()
}

final class Form: NSObject, NSApplicationDelegate {
    let window = NSWindow(contentRect: NSRect(x: 80, y: 120, width: 420, height: 200), styleMask: [.titled], backing: .buffered, defer: false)
    let name = NSTextField(), other = NSTextField(string: "to be cleared")
    func applicationDidFinishLaunching(_: Notification) {
        window.title = "Perecix trial window"
        for (i, (label, field)) in [("Name", name), ("Other", other)].enumerated() {
            field.setAccessibilityLabel(label)
            field.frame = NSRect(x: 20, y: 140 - i * 40, width: 380, height: 24)
            window.contentView!.addSubview(field)
        }
        let save = NSButton(title: "Save", target: self, action: #selector(save(_:)))
        save.frame = NSRect(x: 20, y: 20, width: 120, height: 32)
        window.contentView!.addSubview(save)
        window.orderFrontRegardless()
        NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .flagsChanged]) { [self] e in
            log("key \(e.keyCode), held \(String(e.modifierFlags.rawValue, radix: 16)), \(e.type == .keyDown ? e.charactersIgnoringModifiers ?? "" : "-"), clipboard \(NSPasteboard.general.changeCount), first \(window.firstResponder.map { "\(type(of: $0))" } ?? "none"), window has the keys: \(window.isKeyWindow)")
            return e
        }
    }
    func log(_ line: String) {
        let f = args[2] + ".log"
        if !FileManager.default.fileExists(atPath: f) { FileManager.default.createFile(atPath: f, contents: nil) }
        let h = FileHandle(forWritingAtPath: f)!
        h.seekToEndOfFile()
        h.write((line + "\n").data(using: .utf8)!)
        h.closeFile()
    }
    @objc func save(_: Any) {
        log("save: \(name.stringValue)|\(other.stringValue)")
        try! "\(name.stringValue)|\(other.stringValue)".write(toFile: args[2], atomically: true, encoding: .utf8)
    }
}

switch args.count > 1 ? args[1] : "" {
case "trusted":
    exit(AXIsProcessTrusted() ? 0 : 1)
case "window":
    let app = NSApplication.shared, form = Form()
    app.setActivationPolicy(.regular)
    app.delegate = form
    app.mainMenu = NSMenu()
    // The first menu is always the one with the name of the program; the keys of the clipboard come from the Edit menu.
    let own = NSMenuItem()
    own.submenu = NSMenu()
    app.mainMenu!.addItem(own)
    let edit = NSMenuItem(), menu = NSMenu(title: "Edit")
    menu.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
    menu.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
    edit.submenu = menu
    app.mainMenu!.addItem(edit)
    app.run()
case "click":
    exit(click(pid_t(args[2])!, args[3]) ? 0 : 1)
case "why":
    why(pid_t(args[2])!)
case "free":
    let held = CGEventSource.flagsState(.hidSystemState).intersection([.maskCommand, .maskShift, .maskAlternate, .maskControl, .maskSecondaryFn, .maskNumericPad])
    print("held: \(String(held.rawValue, radix: 16))")
    exit(held.isEmpty ? 0 : 1)
case "windows":
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    for w in all where w["kCGWindowOwnerPID"] as? Int == Int(args[2]) { print(w["kCGWindowLayer"]!, w["kCGWindowBounds"]!) }
default:
    exit(2)
}
