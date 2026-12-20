import Foundation
import Observation

enum UploadStage { case pick, sending, edit, saving, done }

/// İnternette bulunan bir eşleşme.
struct SongMatch: Hashable {
    var title: String
    var artist: String
    var album: String
    var genre: String
    var cover: String
}

/// Telefondaki şarkıyı evdeki yükleme hizmetine (yukleme/sunucu.mjs) gönderir. Bilgileri ve kapağı hizmet
/// internetten bulur, dosyayı etiketleyip kitaplığa koyar ve seçilen listeye ekler.
@MainActor
@Observable
final class Upload {
    @ObservationIgnored private let api: Api
    @ObservationIgnored private let onAdded: () async -> Void

    private(set) var isOpen = false
    private(set) var stage = UploadStage.pick
    private(set) var progress = 0.0
    private(set) var error: String?
    var title = ""
    var artist = ""
    var album = ""
    private(set) var cover = ""
    private(set) var sure = false
    private(set) var matches: [SongMatch] = []
    private(set) var chosen: SongMatch?
    private(set) var searching = false
    private(set) var doneText = ""
    @ObservationIgnored private var id = ""
    @ObservationIgnored private var job: Task<Void, Never>?
    @ObservationIgnored private var jobActive = false

    @ObservationIgnored private let session: URLSession = {
        let config = URLSessionConfiguration.default
        config.timeoutIntervalForRequest = 120
        config.waitsForConnectivity = false
        return URLSession(configuration: config)
    }()

    private static let port = 4041

    init(api: Api, onAdded: @escaping () async -> Void) {
        self.api = api
        self.onAdded = onAdded
    }

    func open() {
        // Süren kayıt varsa ekran onun durumuyla açılsın.
        if !jobActive { reset() }
        isOpen = true
    }

    /// Kaydetme başladıysa arkada sürer; yalnızca gönderme iptal edilir.
    func close() {
        isOpen = false
        if stage != .saving { reset() }
    }

    func reset() {
        job?.cancel()
        jobActive = false
        stage = .pick
        error = nil
        matches = []
        chosen = nil
        searching = false
        progress = 0
        id = ""
    }

    private func launch(_ work: @escaping () async -> Void) {
        job = Task {
            jobActive = true
            await work()
            if !Task.isCancelled { jobActive = false }
        }
    }

    /// Dosya seçiciden gelen dosyayı gönderir.
    func send(_ file: URL) {
        reset()
        stage = .sending
        launch { [self] in
            let scoped = file.startAccessingSecurityScopedResource()
            defer { if scoped { file.stopAccessingSecurityScopedResource() } }
            do {
                let name = file.lastPathComponent.isEmpty ? "sarki.mp3" : file.lastPathComponent
                var request = URLRequest(url: try url("upload", [("name", name)]))
                request.httpMethod = "POST"
                request.setValue("application/octet-stream", forHTTPHeaderField: "Content-Type")
                let watcher = ProgressWatcher { [weak self] fraction in
                    Task { @MainActor in
                        guard let self, self.stage == .sending else { return }
                        self.progress = max(self.progress, fraction)
                    }
                }
                let json = try await result(request) { try await self.session.upload(for: $0, fromFile: file, delegate: watcher) }
                progress = 1
                id = json.str("id")
                let guess = json.obj("guess") ?? [:]
                title = guess.str("title")
                artist = guess.str("artist")
                album = guess.str("album")
                cover = ""
                matches = Self.parse(json.list("matches"))
                sure = json.bool("sure")
                if sure, let first = matches.first { use(first) }
                stage = .edit
            } catch let e as ApiError {
                stage = .pick
                error = e.message
            } catch {}
        }
    }

    func use(_ match: SongMatch) {
        chosen = match
        title = match.title
        artist = match.artist
        album = match.album
        cover = match.cover
    }

    /// Elle düzeltilen ad ve sanatçıyla yeniden arar.
    func searchAgain() {
        if searching { return }
        searching = true
        error = nil
        launch { [self] in
            do {
                let request = URLRequest(url: try url("search", [("id", id), ("q", "\(artist) \(title)".trimmed)]))
                matches = Self.parse(try await result(request).list("matches"))
            } catch let e as ApiError {
                error = e.message
            } catch {
                return
            }
            searching = false
        }
    }

    func save(_ list: Playlist?, newList: String? = nil) {
        guard stage == .edit else { return }
        job?.cancel()
        searching = false
        stage = .saving
        error = nil
        let songTitle = title.trimmed
        launch { [self] in
            var listId = list?.id ?? ""
            let listName = list?.title ?? newList?.trimmed ?? ""
            do {
                if let newList {
                    listId = try await api.createPlaylist(newList.trimmed, nil)
                    await onAdded()
                }
                let body: Json = [
                    "id": id, "title": songTitle, "artist": artist.trimmed, "album": album.trimmed,
                    "genre": chosen?.genre ?? "", "cover": cover, "playlistId": listId,
                ]
                var request = URLRequest(url: try url("save"))
                request.httpMethod = "POST"
                request.httpBody = try? JSONSerialization.data(withJSONObject: body)
                request.setValue("application/json", forHTTPHeaderField: "Content-Type")
                let saved = try await result(request)
                let status = URLRequest(url: try url("job", [("id", saved.str("job"))]))
                while true {
                    try await Task.sleep(for: .milliseconds(2500))
                    let state: String
                    do {
                        state = try await result(status).str("state")
                    } catch let e as ApiError {
                        if e.code == 0 { continue } // bağlantı anlık koptu; evde iş sürüyor
                        throw e
                    }
                    if state == "failed" { throw ApiError(S.uploadNotListed, 500) }
                    if state == "done" { break }
                }
                doneText = S.uploadDone(songTitle, listName, saved.bool("existed"))
                stage = .done
                await onAdded()
            } catch let e as ApiError {
                stage = .edit
                error = e.message
            } catch {}
        }
    }

    /// Evde hizmetin kendi kapısı, dışarıda aynı alan adının /oxitune yolu.
    private func url(_ path: String, _ query: [(String, String)] = []) throws -> URL {
        guard var parts = URLComponents(string: api.base), parts.host?.isEmpty == false else {
            throw ApiError(S.badAddress, 0)
        }
        parts.path = "/oxitune/\(path)"
        parts.query = nil
        if parts.scheme?.lowercased() != "https" { parts.port = Self.port }
        if !query.isEmpty {
            parts.queryItems = query.map { URLQueryItem(name: $0.0, value: $0.1) }
            parts.percentEncodedQuery = parts.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        }
        guard let url = parts.url else { throw ApiError(S.badAddress, 0) }
        return url
    }

    private func result(_ request: URLRequest, _ perform: ((URLRequest) async throws -> (Data, URLResponse))? = nil) async throws -> Json {
        var request = request
        request.setValue(api.authHeader(), forHTTPHeaderField: "Authorization")
        var code = 0
        var data = Data()
        do {
            let (body, response) = try await (perform ?? { try await self.session.data(for: $0) })(request)
            code = (response as? HTTPURLResponse)?.statusCode ?? 0
            data = body
        } catch {
            if Task.isCancelled { throw CancellationError() }
        }
        let json = try? JSONSerialization.jsonObject(with: data) as? Json
        if code == 200, let json { return json }
        let ours = json?["error"] != nil
        let https = request.url?.scheme?.lowercased() == "https"
        let message: String
        if code == 401 {
            message = S.sessionExpired
        } else if code == 413 {
            message = S.fileTooBig
        } else if code == 415 {
            message = S.notAudio
        } else if code == 404 && ours {
            message = S.uploadExpired
        } else if code == 0 || !ours {
            message = https ? S.uploadHomeOnly : S.uploadUnreachable
        } else {
            message = S.serverError(code)
        }
        throw ApiError(message, code)
    }

    private static func parse(_ list: [Json]) -> [SongMatch] {
        list.map { SongMatch(title: $0.str("title"), artist: $0.str("artist"), album: $0.str("album"), genre: $0.str("genre"), cover: $0.str("cover")) }
    }
}

/// Gönderilen bayt sayısını izler.
private final class ProgressWatcher: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    private let report: @Sendable (Double) -> Void

    init(_ report: @escaping @Sendable (Double) -> Void) {
        self.report = report
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didSendBodyData bytesSent: Int64, totalBytesSent: Int64, totalBytesExpectedToSend: Int64) {
        guard totalBytesExpectedToSend > 0 else { return }
        report(min(1, Double(totalBytesSent) / Double(totalBytesExpectedToSend)))
    }
}
