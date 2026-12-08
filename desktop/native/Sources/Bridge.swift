import AppKit
import Foundation

typealias JSON = [String: Any]
extension Dictionary where Key == String, Value == Any {
    func string(_ key: String, _ fallback: String = "") -> String { self[key] as? String ?? fallback }
    func bool(_ key: String) -> Bool { (self[key] as? Bool) ?? ((self[key] as? Int ?? 0) != 0) }
    func object(_ key: String) -> JSON { self[key] as? JSON ?? [:] }
    func rows(_ key: String) -> [JSON] { self[key] as? [JSON] ?? [] }
}
struct RelayError: LocalizedError { let message: String; var errorDescription: String? { message } }
func encoded(_ value: String) -> String {
    value.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? ""
}

/// A private, bundled Rust subprocess owns credentials, network traffic and file IO.
@MainActor final class Bridge {
    private var process: Process?
    private var input: FileHandle?
    private var output: FileHandle?
    private var buffer = Data()
    private var nextID = 0
    private var pending: [Int: CheckedContinuation<Any, Error>] = [:]
    var event: ((String, JSON) -> Void)?

    func start() throws {
        guard process == nil else { return }
        let executable = Bundle.main.executableURL!.deletingLastPathComponent().appendingPathComponent("relay-core")
        guard FileManager.default.isExecutableFile(atPath: executable.path) else {
            throw RelayError(message: "缺少 Relay 核心组件，请重新安装客户端。")
        }
        let child = Process(), stdin = Pipe(), stdout = Pipe()
        child.executableURL = executable
        child.standardInput = stdin; child.standardOutput = stdout
        child.standardError = FileHandle.nullDevice
        stdout.fileHandleForReading.readabilityHandler = { [weak self] handle in
            let bytes = handle.availableData
            Task { @MainActor in self?.receive(bytes) }
        }
        child.terminationHandler = { [weak self] _ in
            Task { @MainActor in self?.failed("Relay 核心已退出，请重新打开客户端。") }
        }
        try child.run()
        process = child; input = stdin.fileHandleForWriting; output = stdout.fileHandleForReading
    }
    func call(_ method: String, _ args: JSON = [:]) async throws -> Any {
        guard process?.isRunning == true, let input else { throw RelayError(message: "Relay 核心未运行。") }
        nextID += 1; let id = nextID
        var data = try JSONSerialization.data(withJSONObject: ["id":id,"method":method,"args":args])
        data.append(10)
        return try await withCheckedThrowingContinuation { continuation in
            pending[id] = continuation
            do { try input.write(contentsOf: data) }
            catch { pending.removeValue(forKey: id)?.resume(throwing: error) }
        }
    }
    func json(_ method: String, _ args: JSON = [:]) async throws -> JSON {
        try await call(method, args) as? JSON ?? [:]
    }
    private func receive(_ bytes: Data) {
        guard !bytes.isEmpty else { failed("Relay 核心连接已关闭。"); return }
        buffer.append(bytes)
        while let end = buffer.firstIndex(of: 10) {
            let line = buffer[..<end]; buffer.removeSubrange(...end)
            guard let value = try? JSONSerialization.jsonObject(with: line) as? JSON else { continue }
            if let name = value["event"] as? String { event?(name, value.object("data")); continue }
            guard let id = value["id"] as? Int, let continuation = pending.removeValue(forKey:id) else { continue }
            if let error = value["error"] as? String { continuation.resume(throwing: RelayError(message:error)) }
            else { continuation.resume(returning: value["result"] ?? NSNull()) }
        }
    }
    private func failed(_ message: String) {
        let requests = pending; pending.removeAll()
        requests.values.forEach { $0.resume(throwing: RelayError(message:message)) }
    }
    func stop() {
        output?.readabilityHandler = nil
        try? input?.close(); input = nil
        process?.terminationHandler = nil
        if process?.isRunning == true { process?.terminate() }
        process = nil; failed("客户端已关闭")
    }
}
