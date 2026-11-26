import Foundation
import AVFoundation
import Speech

// Private helper inside Relay.app. Audio is never sent to the Relay server.
final class SpeechSession {
    let engine = AVAudioEngine()
    let request = SFSpeechAudioBufferRecognitionRequest()
    var task: SFSpeechRecognitionTask?
    var stopped = false
    var finished = false
    var transcript = ""
    func finish(_ error: String? = nil) {
        guard !finished else { return }
        finished = true
        engine.stop()
        request.endAudio()
        task?.cancel()
        let value: [String: String] = error.map { ["error": $0] } ?? ["text": transcript]
        if let data = try? JSONSerialization.data(withJSONObject: value) {
            FileHandle.standardOutput.write(data)
        }
        exit(error == nil ? 0 : 1)
    }
    func stop() {
        stopped = true
        if engine.isRunning {
            engine.stop()
            request.endAudio()
            DispatchQueue.main.asyncAfter(deadline: .now() + 2) { self.finish() }
        }
    }
    func begin() {
        AVCaptureDevice.requestAccess(for: .audio) { allowed in
            DispatchQueue.main.async {
                guard allowed else { self.finish("请在系统设置中允许 Relay 使用麦克风"); return }
                SFSpeechRecognizer.requestAuthorization { status in
                    DispatchQueue.main.async {
                        guard status == .authorized else { self.finish("请在系统设置中允许 Relay 使用语音识别"); return }
                        if self.stopped { self.finish(); return }
                        self.record()
                    }
                }
            }
        }
    }
    func record() {
        guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: "zh-CN")), recognizer.isAvailable else {
            finish("系统语音识别暂不可用"); return
        }
        request.shouldReportPartialResults = true
        if recognizer.supportsOnDeviceRecognition { request.requiresOnDeviceRecognition = true }
        let input = engine.inputNode
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else { finish("找不到可用麦克风"); return }
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in self.request.append(buffer) }
        task = recognizer.recognitionTask(with: request) { result, error in
            if let result = result { self.transcript = result.bestTranscription.formattedString }
            if result?.isFinal == true { self.finish() }
            else if let error = error { self.finish(self.transcript.isEmpty ? "语音识别失败：\(error.localizedDescription)" : nil) }
        }
        do { engine.prepare(); try engine.start() }
        catch { finish("麦克风启动失败：\(error.localizedDescription)") }
    }
}
let session = SpeechSession()
DispatchQueue.global().async {
    _ = FileHandle.standardInput.readDataToEndOfFile()
    DispatchQueue.main.async { session.stop() }
}
DispatchQueue.main.asyncAfter(deadline: .now() + 60) { session.stop() }
DispatchQueue.main.asyncAfter(deadline: .now() + 75) { session.finish("语音识别超时，请重试") }
session.begin()
RunLoop.main.run()
