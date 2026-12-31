// The hands of mac-trial.sh: a window of its own that a script fills in, and pressing buttons of the app with a real mouse.
//   trial trusted                    may it do this at all
//   trial window <file>              a window with two fields; its button writes what is in them into the file
//   trial click <process> <text>     the button (or check box) whose text begins with this; "=text": is exactly this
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
    }
    @objc func save(_: Any) {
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
    // The keys of the clipboard come from the Edit menu.
    let edit = NSMenuItem(), menu = NSMenu(title: "Edit")
    menu.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
    menu.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
    edit.submenu = menu
    app.mainMenu!.addItem(edit)
    app.run()
case "click":
    exit(click(pid_t(args[2])!, args[3]) ? 0 : 1)
case "windows":
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    for w in all where w["kCGWindowOwnerPID"] as? Int == Int(args[2]) { print(w["kCGWindowLayer"]!, w["kCGWindowBounds"]!) }
default:
    exit(2)
}
