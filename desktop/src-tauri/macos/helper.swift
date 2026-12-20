// whisperlm-mac: the parts of WhisperLM that need Apple's own frameworks.
//   list [previews]                     screens and open apps as JSON
//   record <target|-> <audio|-> <mp4|-> system sound on stdout, screen video to a file, until stdin closes
//   decode <media> <wav>                any sound macOS can read, as 16 kHz mono WAV
//   mux <video> <wav> <mp4>             puts the recorded sound on the recorded video
import AVFoundation
import AppKit
import CoreMedia
import Foundation
import ScreenCaptureKit

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func shareable() async -> SCShareableContent {
    do {
        return try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
    } catch {
        fail("Screen recording isn't allowed: \(error.localizedDescription)")
    }
}

func pixelSize(_ display: SCDisplay) -> (Int, Int) {
    if let mode = CGDisplayCopyDisplayMode(display.displayID) {
        return (mode.pixelWidth, mode.pixelHeight)
    }
    return (display.width, display.height)
}

func orderedDisplays(_ content: SCShareableContent) -> [SCDisplay] {
    let main = CGMainDisplayID()
    return content.displays.sorted {
        ($0.displayID == main ? 0 : 1, $0.frame.minX) < ($1.displayID == main ? 0 : 1, $1.frame.minX)
    }
}

/// Windows a person would recognise: normal apps, normal layer, big enough to show something.
func appWindows(_ content: SCShareableContent) -> [SCWindow] {
    content.windows.filter { w in
        guard let app = w.owningApplication, w.isOnScreen, w.windowLayer == 0,
            w.frame.width >= 160, w.frame.height >= 120,
            !app.applicationName.isEmpty,
            !app.bundleIdentifier.hasPrefix("app.whisperlm")
        else { return false }
        return NSRunningApplication(processIdentifier: app.processID)?.activationPolicy == .regular
    }
}

/// Even size that fits 1920x1200, so every player can show it.
func videoSize(_ width: Double, _ height: Double) -> (Int, Int) {
    let k = min(1, 1920 / max(width, 1), 1200 / max(height, 1))
    return (max(64, Int(width * k) / 2 * 2), max(64, Int(height * k) / 2 * 2))
}

func preview(_ filter: SCContentFilter, _ width: Double, _ height: Double) async -> String? {
    guard #available(macOS 14.0, *) else { return nil }
    let k = min(400 / max(width, 1), 260 / max(height, 1))
    let config = SCStreamConfiguration()
    config.width = max(16, Int(width * k))
    config.height = max(16, Int(height * k))
    config.showsCursor = false
    guard let image = try? await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config),
        let jpeg = NSBitmapImageRep(cgImage: image).representation(using: .jpeg, properties: [.compressionFactor: 0.65])
    else { return nil }
    return "data:image/jpeg;base64," + jpeg.base64EncodedString()
}

struct Target: Encodable {
    var id: String
    var kind: String
    var label: String
    var subtitle: String
    var x = 0
    var y = 0
    var width: Int
    var height: Int
    var windowTitle: String?
    var preview: String?
}

func list(previews: Bool) async {
    let content = await shareable()
    var found: [(Target, SCContentFilter)] = []
    for (i, d) in orderedDisplays(content).enumerated() {
        let (w, h) = pixelSize(d)
        let main = d.displayID == CGMainDisplayID()
        found.append(
            (
                Target(
                    id: "screen:\(d.displayID)", kind: "screen",
                    label: "Screen \(i + 1)" + (main ? " (Main)" : ""), subtitle: "\(w)×\(h)", width: w, height: h),
                SCContentFilter(display: d, excludingWindows: [])
            ))
    }
    for w in appWindows(content).prefix(24) {
        let title = (w.title ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let size = "\(Int(w.frame.width))×\(Int(w.frame.height))"
        found.append(
            (
                Target(
                    id: "window:\(w.windowID)", kind: "window", label: w.owningApplication?.applicationName ?? "App",
                    subtitle: title.isEmpty ? size : title,
                    width: Int(w.frame.width), height: Int(w.frame.height), windowTitle: title),
                SCContentFilter(desktopIndependentWindow: w)
            ))
    }
    var out: [Target] = []
    for (target, filter) in found {
        var item = target
        if previews { item.preview = await preview(filter, Double(target.width), Double(target.height)) }
        out.append(item)
    }
    guard let json = try? JSONEncoder().encode(out) else { fail("Couldn't list the screens.") }
    FileHandle.standardOutput.write(json)
}

final class Recorder: NSObject, SCStreamOutput, SCStreamDelegate, @unchecked Sendable {
    private let queue = DispatchQueue(label: "whisperlm.record")
    private let start = CMClockGetTime(CMClockGetHostTimeClock())
    private var streams: [SCStream] = []
    private var video: SCStream?
    private var writer: AVAssetWriter?
    private var input: AVAssetWriterInput?
    private var adaptor: AVAssetWriterInputPixelBufferAdaptor?
    private var lastImage: CVPixelBuffer?
    private var lastTime = CMTime.invalid

    private func now() -> CMTime { CMTimeSubtract(CMClockGetTime(CMClockGetHostTimeClock()), start) }

    func begin(target: String, audio: Bool, path: String?) async {
        let content = await shareable()
        let displays = orderedDisplays(content)
        guard let first = displays.first else { fail("No screen found.") }
        do {
            if let path {
                var filter = SCContentFilter(display: first, excludingWindows: [])
                var size = pixelSize(first)
                let number = UInt32(target.split(separator: ":").last ?? "") ?? 0
                if target.hasPrefix("window:"), let w = content.windows.first(where: { $0.windowID == number }) {
                    filter = SCContentFilter(desktopIndependentWindow: w)
                    size = (Int(w.frame.width * 2), Int(w.frame.height * 2))
                } else if let d = displays.first(where: { $0.displayID == number }) {
                    filter = SCContentFilter(display: d, excludingWindows: [])
                    size = pixelSize(d)
                }
                let (w, h) = videoSize(Double(size.0), Double(size.1))
                try openWriter(path, w, h)
                let config = SCStreamConfiguration()
                config.width = w
                config.height = h
                config.minimumFrameInterval = CMTime(value: 1, timescale: 20)
                config.pixelFormat = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
                config.showsCursor = true
                config.queueDepth = 6
                let stream = SCStream(filter: filter, configuration: config, delegate: self)
                try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: queue)
                video = stream
                streams.append(stream)
                try await stream.startCapture()
            }
            if audio {
                // Always the whole Mac's sound, even when only one window is filmed: the call may be in another app.
                let config = SCStreamConfiguration()
                config.capturesAudio = true
                config.sampleRate = 48000
                config.channelCount = 2
                config.width = 16
                config.height = 16
                config.minimumFrameInterval = CMTime(value: 1, timescale: 1)
                let stream = SCStream(
                    filter: SCContentFilter(display: first, excludingWindows: []), configuration: config, delegate: self)
                try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: queue)
                try stream.addStreamOutput(self, type: .audio, sampleHandlerQueue: queue)
                streams.append(stream)
                try await stream.startCapture()
            }
        } catch {
            fail("Recording couldn't start: \(error.localizedDescription)")
        }
        FileHandle.standardError.write(Data("ready\n".utf8))
    }

    private func openWriter(_ path: String, _ w: Int, _ h: Int) throws {
        let url = URL(fileURLWithPath: path)
        try? FileManager.default.removeItem(at: url)
        let writer = try AVAssetWriter(outputURL: url, fileType: .mp4)
        writer.shouldOptimizeForNetworkUse = true
        let quality: [String: Any] = [
            AVVideoAverageBitRateKey: max(1_200_000, w * h * 2),
            AVVideoExpectedSourceFrameRateKey: 20,
            AVVideoMaxKeyFrameIntervalKey: 60,
        ]
        let input = AVAssetWriterInput(
            mediaType: .video,
            outputSettings: [
                AVVideoCodecKey: AVVideoCodecType.h264,
                AVVideoWidthKey: w,
                AVVideoHeightKey: h,
                AVVideoCompressionPropertiesKey: quality,
            ])
        input.expectsMediaDataInRealTime = true
        writer.add(input)
        adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: nil)
        guard writer.startWriting() else { throw writer.error ?? CocoaError(.fileWriteUnknown) }
        writer.startSession(atSourceTime: .zero)
        self.writer = writer
        self.input = input
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard CMSampleBufferDataIsReady(sample) else { return }
        if type == .audio {
            sound(sample)
        } else if type == .screen, stream === video {
            frame(sample)
        }
    }

    private func frame(_ sample: CMSampleBuffer) {
        guard
            let info = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]],
            let raw = info.first?[.status] as? Int, SCFrameStatus(rawValue: raw) == .complete,
            let image = sample.imageBuffer, input?.isReadyForMoreMediaData == true
        else { return }
        // The first picture also covers the moment before the capture was running, so picture and sound line up.
        var at = lastTime.isValid ? CMTimeSubtract(sample.presentationTimeStamp, start) : CMTime.zero
        if lastTime.isValid, at <= lastTime { at = CMTimeAdd(lastTime, CMTime(value: 1, timescale: 60)) }
        if adaptor?.append(image, withPresentationTime: at) == true {
            lastImage = image
            lastTime = at
        }
    }

    private func sound(_ sample: CMSampleBuffer) {
        guard let basic = sample.formatDescription?.audioStreamBasicDescription else { return }
        let frames = sample.numSamples
        guard frames > 0 else { return }
        var mono = [Float](repeating: 0, count: frames)
        try? sample.withAudioBufferList { list, _ in
            let interleaved = basic.mFormatFlags & kAudioFormatFlagIsNonInterleaved == 0
            var channels: Float = 0
            for buffer in list {
                guard let data = buffer.mData?.assumingMemoryBound(to: Float.self) else { continue }
                let n = interleaved ? Int(buffer.mNumberChannels) : 1
                guard n > 0, Int(buffer.mDataByteSize) / 4 >= frames * n else { continue }
                for i in 0..<frames {
                    for c in 0..<n { mono[i] += data[i * n + c] }
                }
                channels += Float(n)
            }
            if channels > 1 { for i in 0..<frames { mono[i] /= channels } }
        }
        let header = [UInt32(basic.mSampleRate), UInt32(frames)]
        var block = Data()
        header.withUnsafeBytes { block.append(contentsOf: $0) }
        mono.withUnsafeBytes { block.append(contentsOf: $0) }
        FileHandle.standardOutput.write(block)
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        FileHandle.standardError.write(Data("stopped: \(error.localizedDescription)\n".utf8))
    }

    private func closeVideo() -> AVAssetWriter? {
        queue.sync {
            guard let writer, let input, lastTime.isValid else { return nil }
            // A still screen sends no new pictures, so hold the last one until the end.
            let end = now()
            if let image = lastImage, end > lastTime, input.isReadyForMoreMediaData {
                _ = adaptor?.append(image, withPresentationTime: end)
            }
            input.markAsFinished()
            writer.endSession(atSourceTime: end > lastTime ? end : lastTime)
            return writer
        }
    }

    func end() async {
        for s in streams { try? await s.stopCapture() }
        if let writer = closeVideo() { await writer.finishWriting() }
    }
}

func decode(_ from: String, _ to: String) async {
    let asset = AVURLAsset(url: URL(fileURLWithPath: from))
    do {
        let tracks = try await asset.loadTracks(withMediaType: .audio)
        guard !tracks.isEmpty else { fail("This file has no sound.") }
        let reader = try AVAssetReader(asset: asset)
        let settings: [String: Any] = [
            AVFormatIDKey: kAudioFormatLinearPCM,
            AVSampleRateKey: 16000,
            AVNumberOfChannelsKey: 1,
            AVLinearPCMBitDepthKey: 16,
            AVLinearPCMIsFloatKey: false,
            AVLinearPCMIsBigEndianKey: false,
            AVLinearPCMIsNonInterleaved: false,
        ]
        let output = AVAssetReaderAudioMixOutput(audioTracks: tracks, audioSettings: settings)
        reader.add(output)
        guard reader.startReading() else { throw reader.error ?? CocoaError(.fileReadUnknown) }
        var pcm = Data()
        while let sample = output.copyNextSampleBuffer() {
            if let block = sample.dataBuffer { pcm.append(try block.dataBytes()) }
        }
        if reader.status == .failed { throw reader.error ?? CocoaError(.fileReadUnknown) }
        var wav = Data()
        func u32(_ v: Int) { withUnsafeBytes(of: UInt32(v).littleEndian) { wav.append(contentsOf: $0) } }
        func u16(_ v: Int) { withUnsafeBytes(of: UInt16(v).littleEndian) { wav.append(contentsOf: $0) } }
        wav.append(contentsOf: "RIFF".utf8)
        u32(36 + pcm.count)
        wav.append(contentsOf: "WAVEfmt ".utf8)
        u32(16)
        u16(1)
        u16(1)
        u32(16000)
        u32(32000)
        u16(2)
        u16(16)
        wav.append(contentsOf: "data".utf8)
        u32(pcm.count)
        wav.append(pcm)
        try wav.write(to: URL(fileURLWithPath: to))
    } catch {
        fail("Couldn't read the sound: \(error.localizedDescription)")
    }
}

func export(_ asset: AVAsset, _ preset: String, _ type: AVFileType, _ url: URL) async throws {
    try? FileManager.default.removeItem(at: url)
    guard let session = AVAssetExportSession(asset: asset, presetName: preset) else {
        throw CocoaError(.fileWriteUnknown)
    }
    session.outputURL = url
    session.outputFileType = type
    session.shouldOptimizeForNetworkUse = true
    await session.export()
    if session.status != .completed { throw session.error ?? CocoaError(.fileWriteUnknown) }
}

func mux(_ video: String, _ wav: String, _ to: String) async {
    let sound = FileManager.default.temporaryDirectory.appendingPathComponent("whisperlm-\(getpid()).m4a")
    defer { try? FileManager.default.removeItem(at: sound) }
    do {
        try await export(AVURLAsset(url: URL(fileURLWithPath: wav)), AVAssetExportPresetAppleM4A, .m4a, sound)
        let film = AVMutableComposition()
        let parts: [(URL, AVMediaType)] = [(URL(fileURLWithPath: video), .video), (sound, .audio)]
        for (url, kind) in parts {
            let asset = AVURLAsset(url: url)
            guard let track = try await asset.loadTracks(withMediaType: kind).first,
                let slot = film.addMutableTrack(withMediaType: kind, preferredTrackID: kCMPersistentTrackID_Invalid)
            else { throw CocoaError(.fileReadCorruptFile) }
            let range = try await track.load(.timeRange)
            try slot.insertTimeRange(range, of: track, at: .zero)
            if kind == .video { slot.preferredTransform = try await track.load(.preferredTransform) }
        }
        try await export(film, AVAssetExportPresetPassthrough, .mp4, URL(fileURLWithPath: to))
    } catch {
        fail("Couldn't join video and sound: \(error.localizedDescription)")
    }
}

signal(SIGPIPE, SIG_IGN)
// ScreenCaptureKit needs a connection to the window server, which a plain command-line tool doesn't have.
_ = NSApplication.shared.setActivationPolicy(.prohibited)

let args = Array(CommandLine.arguments.dropFirst())
let recorder = Recorder()
switch (args.first ?? "", args.count) {
case ("list", _):
    let previews = args.contains("previews")
    Task.detached {
        await list(previews: previews)
        exit(0)
    }
case ("record", 4):
    let (target, audio, path) = (args[1], args[2] == "audio", args[3] == "-" ? nil : args[3])
    let work = recorder
    Task.detached {
        await work.begin(target: target, audio: audio, path: path)
        // Ends on "q", and also when WhisperLM itself goes away.
        _ = readLine()
        await work.end()
        exit(0)
    }
case ("decode", 3):
    let (from, to) = (args[1], args[2])
    Task.detached {
        await decode(from, to)
        exit(0)
    }
case ("mux", 4):
    let (video, wav, to) = (args[1], args[2], args[3])
    Task.detached {
        await mux(video, wav, to)
        exit(0)
    }
default:
    fail("usage: whisperlm-mac list | record | decode | mux")
}
RunLoop.main.run()
