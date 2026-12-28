// Optional helper for the text-based CLI adapters. Only use speech models
// already installed on this Mac. The original recording stays available too.
import AVFoundation
import Foundation
import Speech

@available(macOS 26.0, *)
private func transcribe(_ url: URL) async throws -> String {
    guard SpeechTranscriber.isAvailable else { return "" }
    let installed = await SpeechTranscriber.installedLocales
    let language = Locale.current.language.languageCode
    guard let locale = installed.first(where: { $0.language.languageCode == "ko" })
        ?? installed.first(where: { $0.language.languageCode == language }) else { return "" }
    let transcriber = SpeechTranscriber(locale: locale, preset: .transcription)
    let analyzer = SpeechAnalyzer(modules: [transcriber])
    let file = try AVAudioFile(forReading: url)
    let text = Task {
        var text = ""
        for try await result in transcriber.results where result.isFinal {
            text += String(result.text.characters)
        }
        return text
    }
    try await analyzer.start(inputAudioFile: file, finishAfterFile: true)
    return try await text.value
}

@main
struct Transcribe {
    static func main() async {
        guard #available(macOS 26.0, *), CommandLine.arguments.count == 2 else { return }
        let recording = URL(fileURLWithPath: CommandLine.arguments[1])
        if let result = try? await transcribe(recording) { print(result) }
    }
}
