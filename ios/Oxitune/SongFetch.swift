import Foundation
import Observation

/// İndirilen bir şarkının durumu; adlar yükleme hizmetinin gönderdikleriyle aynıdır.
enum FetchState: String {
    case waiting, searching, downloading, converting, saving, adding, done, exists, failed, cancelled

    var settled: Bool { self == .done || self == .exists || self == .failed || self == .cancelled }
}

struct FetchRow: Identifiable {
    let id: Int
    var title: String
    var state: FetchState
    var percent: Int
    var error: String
    var unlisted: Bool
}

/// Şarkı indirme (Vinyra): yazılan şarkı adlarını ya da YouTube / Spotify bağlantılarını evdeki yükleme
/// hizmetine gönderir. İndirmeyi hizmet yapar (yt-dlp), şarkıyı kitaplığa koyar ve seçilen listeye ekler;
/// telefon yalnızca listeyi yollar ve durumu izler. Uygulama kapansa da iş bilgisayarda sürer.
@MainActor
@Observable
final class SongFetch {
    @ObservationIgnored private let upload: Upload
    @ObservationIgnored private let onAdded: () async -> Void

    private(set) var isOpen = false
    var text = ""
    private(set) var jobId = ""
    private(set) var starting = false
    private(set) var finished = false
    private(set) var stopping = false
    private(set) var opening = ""
    private(set) var notes: [String] = []
    private(set) var rows: [FetchRow] = []
    private(set) var error: String?
    @ObservationIgnored private var watcher: Task<Void, Never>?

    init(upload: Upload, onAdded: @escaping () async -> Void) {
        self.upload = upload
        self.onAdded = onAdded
    }

    /// İş var mı (sürüyor ya da sonucu gösteriliyor)?
    var hasJob: Bool { !jobId.isEmpty }
    var lineCount: Int {
        text.split(whereSeparator: \.isNewline).filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty && !$0.trimmingCharacters(in: .whitespaces).hasPrefix("#") }.count
    }
    var doneCount: Int { rows.filter { $0.state == .done || $0.state == .exists }.count }
    var failedCount: Int { rows.filter { $0.state == .failed }.count }

    func open() {
        isOpen = true
        error = nil
        // Bilgisayarda süren (ya da az önce biten) bir iş varsa onu göster.
        if !finished { watch(resume: jobId.isEmpty) }
    }

    func close() {
        isOpen = false
        watcher?.cancel()
        if finished { clear() }
    }

    /// Oturum kapanınca: iş bilgisayarda sürer, telefon unutmuş olur.
    func forget() {
        isOpen = false
        watcher?.cancel()
        clear()
        text = ""
    }

    /// Biten işin sonucunu kapatıp yeni liste yazmaya döner.
    func clear() {
        jobId = ""
        rows = []
        notes = []
        opening = ""
        finished = false
        stopping = false
        error = nil
    }

    func start(listId: String) {
        guard !starting, lineCount > 0 else { return }
        starting = true
        error = nil
        Task {
            defer { starting = false }
            do {
                var request = URLRequest(url: try upload.url("download"))
                request.httpMethod = "POST"
                request.httpBody = try? JSONSerialization.data(withJSONObject: ["text": text, "playlistId": listId])
                request.setValue("application/json", forHTTPHeaderField: "Content-Type")
                jobId = try await upload.result(request).str("job")
                text = ""
                watch(resume: false)
            } catch let e as ApiError {
                switch e.code {
                case 409: watch(resume: true) // bilgisayarda zaten bir indirme sürüyor
                case 503: error = S.fetchNoTools
                case 404: error = S.fetchOldService
                case 413: error = S.fetchTooLong
                default: error = e.message
                }
            } catch {}
        }
    }

    func stop() {
        guard hasJob, !finished, !stopping else { return }
        stopping = true
        Task {
            var request = URLRequest(url: (try? upload.url("download/stop")) ?? URL(fileURLWithPath: "/"))
            request.httpMethod = "POST"
            request.httpBody = try? JSONSerialization.data(withJSONObject: ["id": jobId])
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            _ = try? await upload.result(request)
        }
    }

    private func watch(resume: Bool) {
        watcher?.cancel()
        watcher = Task { [self] in
            var first = true
            while !Task.isCancelled {
                if !first { try? await Task.sleep(for: .milliseconds(1500)) }
                if Task.isCancelled { return }
                do {
                    let query = resume && jobId.isEmpty ? [] : [("id", jobId)]
                    let json = try await upload.result(URLRequest(url: try upload.url("download", query)))
                    let id = json.str("job")
                    if id.isEmpty { return } // bilgisayarda iş yok
                    // Açılışta bulunan bitmiş iş eski bir sonuçtur; gösterilmez.
                    if first && resume && json.str("state") == "done" { return }
                    jobId = id
                    apply(json)
                    if json.str("state") == "done" {
                        finished = true
                        await onAdded()
                        return
                    }
                } catch let e as ApiError {
                    if e.code == 404 {
                        // Hizmet yeniden başlamış ya da eski sürüm: izlenecek iş yok.
                        if hasJob { error = S.fetchLost; finished = true }
                        return
                    }
                    if e.code != 0 { error = e.message; return }
                    // code 0: bağlantı anlık koptu; iş bilgisayarda sürüyor
                } catch {
                    return
                }
                first = false
            }
        }
    }

    private func apply(_ json: Json) {
        opening = json.str("opening")
        notes = (json["notes"] as? [String]) ?? []
        stopping = json.bool("stopping")
        rows = json.list("rows").enumerated().map { i, row in
            FetchRow(id: i, title: row.str("title"), state: FetchState(rawValue: row.str("state")) ?? .waiting,
                     percent: Int(row.num("percent")), error: row.str("error"), unlisted: row.bool("unlisted"))
        }
    }
}
