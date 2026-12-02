// Capture a fixture window owned by the reference or the exact test process.
import AppKit
import CoreGraphics
import Dispatch
import Foundation
import ImageIO

let arguments = Array(CommandLine.arguments.dropFirst())
if arguments.first == "--quit-riina" {
    guard arguments.count == 2, let pid = pid_t(arguments[1]),
          let player = NSRunningApplication(processIdentifier: pid),
          player.bundleIdentifier == "org.riina.player", player.terminate() else {
        exit(5)
    }
    exit(0)
}
if arguments.first == "--open-riina" {
    guard arguments.count >= 3, let pid = pid_t(arguments[1]), pid > 0 else { exit(64) }
    let running = NSRunningApplication.runningApplications(withBundleIdentifier: "org.riina.player")
    guard running.count == 1, let player = running.first,
          player.processIdentifier == pid, let bundle = player.bundleURL else {
        FileHandle.standardError.write(Data("Expected exactly the Riina instance started for the smoke test.\n".utf8))
        exit(6)
    }
    let documents = arguments.dropFirst(2).map { URL(fileURLWithPath: $0) }
    let configuration = NSWorkspace.OpenConfiguration()
    configuration.activates = false
    configuration.addsToRecentItems = false
    configuration.createsNewApplicationInstance = false
    NSWorkspace.shared.open(documents, withApplicationAt: bundle, configuration: configuration) { app, error in
        if let error {
            FileHandle.standardError.write(Data("\(error.localizedDescription)\n".utf8))
            exit(7)
        }
        guard app?.processIdentifier == pid else { exit(8) }
        exit(0)
    }
    dispatchMain()
}
guard arguments.count >= 2 else { exit(64) }
let output = URL(fileURLWithPath: arguments[0], isDirectory: true)
let fixture = arguments[1]
let captureOption = Array(arguments.dropFirst(2))
let riinaPID: pid_t?
if captureOption.count == 2 && captureOption[0] == "--riina-pid" {
    guard let pid = pid_t(captureOption[1]), pid > 0 else { exit(64) }
    riinaPID = pid
} else {
    guard captureOption.isEmpty || captureOption == ["--wait-window"] else { exit(64) }
    riinaPID = nil
}

try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
let permitted = CGPreflightScreenCaptureAccess()
func playerCandidates() -> [[String: Any]] {
    let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
    return windows.filter { window in
        guard (window[kCGWindowLayer as String] as? Int) == 0 else { return false }
        if let pid = riinaPID {
            return (window[kCGWindowOwnerPID as String] as? pid_t) == pid
        }
        return (window[kCGWindowOwnerName as String] as? String) == "IINA"
    }
}
var candidates = playerCandidates()
var record: [String: Any] = [
    "schema_version": 1,
    "captured_at_utc": ISO8601DateFormatter().string(from: Date()),
    "screen_recording_preflight": permitted,
    "fixture": fixture,
    "theme": UserDefaults.standard.string(forKey: "AppleInterfaceStyle") ?? "Light",
    "screens": NSScreen.screens.map { screen in
        ["frame": NSStringFromRect(screen.frame), "scale": screen.backingScaleFactor] as [String: Any]
    },
    "candidate_windows": candidates,
    "visual_acceptance": "unreviewed; capture success alone is not a verified baseline",
]
if let pid = riinaPID {
    record["riina_pid"] = pid
    let displays = NSScreen.screens.compactMap { screen -> (bounds: CGRect, workArea: CGRect)? in
        guard let number = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber else {
            return nil
        }
        // Convert AppKit's bottom-left insets to the window server's coordinates.
        let bounds = CGDisplayBounds(number.uint32Value)
        let visible = screen.visibleFrame
        let workArea = CGRect(x: bounds.minX + visible.minX - screen.frame.minX,
                              y: bounds.minY + screen.frame.maxY - visible.maxY,
                              width: visible.width, height: visible.height)
        return (bounds, workArea)
    }
    func rectData(_ rect: CGRect) -> [String: Double] {
        ["X": Double(rect.minX), "Y": Double(rect.minY),
         "Width": Double(rect.width), "Height": Double(rect.height)]
    }
    record["display_bounds"] = displays.map { rectData($0.bounds) }
    record["display_work_areas"] = displays.map { rectData($0.workArea) }
} else {
    record["reference_version"] = "1.5.0"
    record["playback_request"] = ["paused": true, "position_seconds": 2]
}
func saveRecord() throws {
    let data = try JSONSerialization.data(withJSONObject: record, options: [.prettyPrinted, .sortedKeys])
    try data.write(to: output.appendingPathComponent("capture-metadata.json"), options: .atomic)
}
guard permitted else {
    record["failure"] = "Screen-recording permission is unavailable; no permission request or change attempted"
    try saveRecord()
    exit(2)
}
func mediaWindows() -> [[String: Any]] {
    candidates.filter {
        ($0[kCGWindowName as String] as? String)?.contains(fixture) == true
    }
}
// Engine media readiness precedes the actual AppKit window. Probe this boundary
// before pausing startup, without replacing it with an assumed launch delay.
let windowDeadline = Date().addingTimeInterval(15)
while mediaWindows().isEmpty && Date() < windowDeadline {
    Thread.sleep(forTimeInterval: 0.1)
    candidates = playerCandidates()
}
record["candidate_windows"] = candidates
guard mediaWindows().count == 1, let window = mediaWindows().first,
      let number = window[kCGWindowNumber as String] as? UInt32 else {
    record["failure"] = "Expected exactly one visible player window named for the fixture"
    try saveRecord()
    exit(3)
}
record["selected_window"] = window
if captureOption == ["--wait-window"] {
    record["capture_mode"] = "window-readiness only; no image captured"
    record.removeValue(forKey: "playback_request")
    try saveRecord()
    exit(0)
}
let destination = output.appendingPathComponent(riinaPID == nil ? "iina-1.5.0-paused.png" : "riina.png")
// Window readiness may take seconds. Record the actual capture interval instead
// of labelling the earlier metadata initialization time as the image time.
record["capture_started_at_utc"] = ISO8601DateFormatter().string(from: Date())
let capture = Process()
capture.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
capture.arguments = ["-x", "-o", "-l", String(number), destination.path]
try capture.run()
capture.waitUntilExit()
record["capture_completed_at_utc"] = ISO8601DateFormatter().string(from: Date())
record["capture_exit_code"] = capture.terminationStatus
guard capture.terminationStatus == 0, FileManager.default.fileExists(atPath: destination.path) else {
    try saveRecord()
    exit(4)
}
record["image"] = destination.lastPathComponent
if riinaPID != nil {
    record["video_marker"] = movingSquare(in: destination)
}
try saveRecord()

func movingSquare(in imageURL: URL) -> [String: Double]? {
    guard let source = CGImageSourceCreateWithURL(imageURL as CFURL, nil),
          let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
          let space = CGColorSpace(name: CGColorSpace.sRGB),
          let pixels = CGContext(data: nil, width: image.width, height: image.height,
                                 bitsPerComponent: 8, bytesPerRow: image.width * 4, space: space,
                                 bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
                                     | CGBitmapInfo.byteOrder32Big.rawValue),
          let storage = pixels.data else { return nil }
    pixels.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    let bytes = storage.assumingMemoryBound(to: UInt8.self)
    let width = image.width
    let height = image.height
    var count = 0
    var sumX = 0
    for y in stride(from: height / 3, to: height * 2 / 3, by: 4) {
        for x in stride(from: width / 12, to: width * 11 / 12, by: 4) {
            let offset = y * pixels.bytesPerRow + x * 4
            let red = bytes[offset]
            let green = bytes[offset + 1]
            let blue = bytes[offset + 2]
            if red >= 205 && (125...220).contains(green) && blue <= 123 {
                count += 1
                sumX += x
            }
        }
    }
    guard count >= max(24, width * height / 5000) else { return nil }
    return ["x_fraction": Double(sumX) / Double(count * width), "samples": Double(count)]
}
