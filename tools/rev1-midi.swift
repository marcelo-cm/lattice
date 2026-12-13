import CoreMIDI
import Foundation

// Read only MIDI 1.0 channel voice messages. No output port or virtual endpoint.
func check(_ status: OSStatus, _ operation: String) {
    guard status == noErr else {
        FileHandle.standardError.write(Data("\(operation) failed (\(status))\n".utf8))
        exit(1)
    }
}

func describe(_ word: UInt32, at ticks: UInt64) {
    let channel = (word >> 16 & 15) + 1
    let control = word >> 8 & 127
    let value = word & 127
    let name: String
    switch (word >> 20 & 15, channel, control) {
    case (8...9, 1...4, 11): name = "play_pause"
    case (8...9, 1...4, 88): name = "sync"
    case (8...9, 1...2, 18): name = "loop_half"
    case (8...9, 1...2, 19): name = "loop_double"
    case (8...9, 1...2, 20): name = "auto_loop"
    case (8...9, 8, 16...23), (8...9, 10, 16...23): name = "loop_pad"
    case (8...9, 8, 48...51), (8...9, 10, 48...51): name = "sampler_pad"
    case (8...9, 8, 0...7), (8...9, 10, 0...7): name = "hot_cue_pad"
    case (11, 1...4, 0): name = "tempo_msb"
    case (11, 1...4, 32): name = "tempo_lsb"
    case (11, 1...4, 19): name = "channel_fader_msb"
    case (11, 1...4, 51): name = "channel_fader_lsb"
    case (11, 7, 31): name = "crossfader_msb"
    case (11, 7, 63): name = "crossfader_lsb"
    default: return
    }
    let nanos = Double(ticks) * Double(timebase.numer) / Double(timebase.denom)
    print(#"{"host_ticks":\#(ticks),"host_us":\#(UInt64(nanos / 1000)),"channel":\#(channel),"control":"\#(name)","value":\#(value),"word":\#(word)}"#)
}

func listen(continuous: Bool) {
    var client = MIDIClientRef()
    check(MIDIClientCreateWithBlock("Lattice" as CFString, &client, nil), "client")
    defer { MIDIClientDispose(client) }
    let sources = (0..<MIDIGetNumberOfSources()).map(MIDIGetSource).filter { source in
        var name: Unmanaged<CFString>?
        guard MIDIObjectGetStringProperty(source, kMIDIPropertyDisplayName, &name) == noErr else {
            return false
        }
        return name?.takeRetainedValue() as String? == "DDJ-REV1"
    }
    guard sources.count == 1, let source = sources.first else {
        FileHandle.standardError.write(Data("Expected one DDJ-REV1 MIDI source\n".utf8))
        exit(1)
    }
    let events = DispatchQueue(label: "lattice.midi")
    var port = MIDIPortRef()
    check(MIDIInputPortCreateWithProtocol(client, "Observe" as CFString, ._1_0, &port) { list, _ in
        for packet in list.unsafeSequence() {
            let time = packet.pointee.timeStamp
            var words = packet.sequence().makeIterator()
            while let word = words.next() {
                switch word >> 28 {
                case 2: events.async { describe(word, at: time) }
                case 3, 4: _ = words.next()
                case 5, 13, 15: for _ in 0..<3 { _ = words.next() }
                default: continue
                }
            }
        }
    }, "input port")
    defer { MIDIPortDispose(port) }
    check(MIDIPortConnectSource(port, source, nil), "subscribe")
    if continuous {
        let parent = getppid()
        print(#"{"connected":true}"#)
        while parent > 1 && getppid() == parent {
            Thread.sleep(forTimeInterval: 0.5)
            guard (0..<MIDIGetNumberOfSources()).contains(where: { MIDIGetSource($0) == source })
            else { break }
        }
    } else {
        FileHandle.standardError.write(Data("Listening to DDJ-REV1 for 30 seconds\n".utf8))
        Thread.sleep(forTimeInterval: 30)
    }
    check(MIDIPortDisconnectSource(port, source), "disconnect")
    events.sync {}
}

let timebase: mach_timebase_info_data_t = {
    var info = mach_timebase_info_data_t()
    mach_timebase_info(&info)
    return info
}()
setbuf(stdout, nil)
if CommandLine.arguments.dropFirst() == ["--demo"] {
    for word: UInt32 in [0x20900B7F, 0x20900B00, 0x20B11340, 0x20B61F7F, 0x20B00020,
                         0x2097337F, 0x2099127F] {
        describe(word, at: 0)
    }
} else if ProcessInfo.processInfo.environment["LATTICE_MIDI_STREAM"] == "1" {
    listen(continuous: true)
} else if CommandLine.arguments.dropFirst() == ["--listen"] {
    listen(continuous: false)
} else {
    FileHandle.standardError.write(Data("Use --demo or --listen\n".utf8))
    exit(1)
}
