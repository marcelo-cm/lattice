import AVFoundation
import ScreenCaptureKit

// Only Serato's audio reaches the writer. Never attach a screen or microphone output.
// After initialization, all writer mutations run on the serial audio queue.
final class Sink: NSObject, SCStreamOutput, SCStreamDelegate, @unchecked Sendable {
    let queue = DispatchQueue(label: "lattice.audio")
    let writer: AVAssetWriter
    let input = AVAssetWriterInput(mediaType: .audio, outputSettings: [
        AVFormatIDKey: kAudioFormatMPEG4AAC, AVNumberOfChannelsKey: 2,
        AVSampleRateKey: 48000, AVEncoderBitRateKey: 192000
    ])
    var started = false

    init(url: URL) throws {
        writer = try AVAssetWriter(outputURL: url, fileType: .m4a)
        super.init()
        input.expectsMediaDataInRealTime = true
        guard writer.canAdd(input) else { throw CocoaError(.fileWriteUnknown) }
        writer.add(input)
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        print("interrupted")
        queue.async { self.finish() }
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
                of type: SCStreamOutputType) {
        guard !closing, type == .audio, sample.isValid, sample.dataReadiness == .ready else { return }
        if !started {
            guard writer.startWriting() else { exit(1) }
            writer.startSession(atSourceTime: sample.presentationTimeStamp)
            started = true
            print("recording")
        }
        guard input.isReadyForMoreMediaData, input.append(sample) else {
            print("interrupted")
            finish()
            return
        }
    }

    var closing = false
    func finish() {
        if closing { return }
        closing = true
        guard started else { exit(1) }
        input.markAsFinished()
        writer.finishWriting { exit(self.writer.status == .completed ? 0 : 1) }
    }
}

func run(_ path: String) async throws {
    let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false)
    let apps = content.applications.filter { $0.bundleIdentifier == "com.serato.seratodj" }
    guard apps.count == 1, let display = content.displays.first else {
        print("no_serato")
        exit(1)
    }
    let filter = SCContentFilter(display: display, including: apps, exceptingWindows: [])
    let config = SCStreamConfiguration()
    config.capturesAudio = true
    config.channelCount = 2
    config.sampleRate = 48000
    let sink = try Sink(url: URL(fileURLWithPath: path))
    let stream = SCStream(filter: filter, configuration: config, delegate: sink)
    try stream.addStreamOutput(sink, type: .audio, sampleHandlerQueue: sink.queue)
    try await stream.startCapture()
    await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
        DispatchQueue.global().async {
            _ = readLine()
            done.resume()
        }
    }
    try? await stream.stopCapture()
    sink.queue.async { sink.finish() }
}

if let path = ProcessInfo.processInfo.environment["LATTICE_AUDIO_PATH"] {
    umask(0o077)
    setbuf(stdout, nil)
    Task {
        do { try await run(path) }
        catch { print("unavailable"); exit(1) }
    }
    dispatchMain()
}
