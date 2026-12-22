import AVFoundation
import Foundation
import Observation

/// İndirme kalitesi; kbps 0 ise dosya sunucudaki haliyle iner.
enum Quality: String, CaseIterable {
    case low = "Low", normal = "Normal", high = "High", original = "Original"

    var kbps: Int {
        switch self {
        case .low: return 96
        case .normal: return 128
        case .high: return 192
        case .original: return 0
        }
    }
}

/// İndirilmiş (ya da indirilmekte olan) bir liste, albüm ya da tür.
struct SavedList: Equatable {
    var list: Playlist
    var trackIds: [String]
    var quality: Quality
}

/// İndirilen şarkılar. Dosyalar uygulamanın özel alanında durur (Dosyalar uygulaması göremez, yedeğe girmez);
/// uygulama kaldırılınca silinir. Durum yalnızca ana iş parçacığında değişir.
///
/// İndirmeler arka plan URLSession'ı ile yapılır: uygulama askıya alınsa da sistem indirmeyi sürdürür ve
/// bitince uygulamayı uyandırır. Android'deki "3 işçi + 3 deneme" düzeni burada görev sayacıyla kurulur.
@MainActor
@Observable
final class Offline {
    @ObservationIgnored private let api: Api
    @ObservationIgnored private let prefs: Prefs
    @ObservationIgnored private let dir: URL
    @ObservationIgnored private var lyricsJob: Task<Void, Never>?
    @ObservationIgnored private let audioDir: URL
    @ObservationIgnored private let coverDir: URL
    /// İndirilen şarkıların sözleri; her şarkı için küçük bir JSON dosyası.
    @ObservationIgnored private var lyricsDir: URL { dir.appendingPathComponent("lyrics", isDirectory: true) }
    @ObservationIgnored private let index: URL

    /// Sunucuya ulaşılamıyor; ekranda yalnızca indirilenler var.
    var isOffline = false
    private(set) var lists: [SavedList] = []
    private(set) var done: Set<String> = [] // dosyası telefonda olan parçalar
    private(set) var failed: Set<String> = []
    private(set) var running = false
    private(set) var noSpace = false
    private(set) var bytes: Int64 = 0
    private var covers: Set<String> = []
    @ObservationIgnored private var tracks: [String: Track] = [:]
    @ObservationIgnored private var files: [String: String] = [:] // parça kimliği → dosya adı (uzantısıyla)
    @ObservationIgnored private var active: Set<String> = []
    @ObservationIgnored private var stop = false
    @ObservationIgnored private let downloader: Downloader

    private static let workers = 3
    private static let attempts = 3
    private static let minSpace: Int64 = 200 * 1024 * 1024

    init(api: Api, prefs: Prefs) {
        self.api = api
        self.prefs = prefs
        let fm = FileManager.default
        let support = (try? fm.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true))
            ?? fm.temporaryDirectory
        var root = support.appendingPathComponent("offline", isDirectory: true)
        dir = root
        audioDir = root.appendingPathComponent("audio", isDirectory: true)
        coverDir = root.appendingPathComponent("covers", isDirectory: true)
        index = root.appendingPathComponent("index.json")
        try? fm.createDirectory(at: audioDir, withIntermediateDirectories: true)
        try? fm.createDirectory(at: coverDir, withIntermediateDirectories: true)
        try? fm.createDirectory(at: root.appendingPathComponent("lyrics", isDirectory: true), withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? root.setResourceValues(values)
        downloader = Downloader.shared
        downloader.audioDir = audioDir
        load()
        downloader.onFinished = { [weak self] id, attempt, part in
            Task { @MainActor in await self?.finished(id, attempt, part) }
        }
        // Önceki çalıştırmadan kalan görevler sahipsizdir; kaldığı yerden yeniden sıraya girerler.
        downloader.cancelLeftovers()
    }

    // MARK: Bağlantı

    func hasNetwork() -> Bool { Net.shared.hasNetwork }

    /// Ayara göre şu anki bağlantıyla indirilebilir mi?
    func canDownload() -> Bool { Net.shared.hasNetwork && (!prefs.wifiOnly || Net.shared.unmetered) }

    // MARK: Okuma

    func saved(_ id: String?) -> SavedList? { lists.first { $0.list.id == id } }

    /// Tek tek indirilen şarkıların tutulduğu yerel liste.
    nonisolated static let singlesId = "local:songs"

    func isSingle(_ trackId: String) -> Bool { saved(Self.singlesId)?.trackIds.contains(trackId) == true }

    /// Şarkıyı tek başına indirir ya da (zaten öyle indirilmişse) kaldırır.
    func toggleSingle(_ track: Track, _ quality: Quality) {
        let old = saved(Self.singlesId)
        var content = (old?.trackIds ?? []).compactMap { tracks[$0] }
        if let i = content.firstIndex(where: { $0.id == track.id }) { content.remove(at: i) } else { content.append(track) }
        if content.isEmpty {
            remove(Self.singlesId)
        } else {
            let list = Playlist(id: Self.singlesId, title: "Songs", trackCount: content.count, duration: 0, kind: .playlist)
            save(list, content, old?.quality ?? quality)
        }
    }

    func fileUrl(_ trackId: String) -> URL? {
        guard done.contains(trackId), let name = files[trackId] else { return nil }
        return audioDir.appendingPathComponent(name)
    }

    /// Saklanan sözler; hiç alınmadıysa nil, şarkının sözü yoksa boş.
    func lyrics(_ trackId: String) -> [LyricLine]? {
        guard let data = try? Data(contentsOf: lyricsDir.appendingPathComponent(trackId + ".json")),
              let rows = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else { return nil }
        return rows.map { LyricLine(time: ($0["t"] as? NSNumber)?.doubleValue, text: $0["x"] as? String ?? "") }
    }

    /// Yalnızca indirilmiş şarkıların sözleri saklanır.
    func saveLyrics(_ trackId: String, _ lines: [LyricLine]) {
        guard done.contains(trackId) else { return }
        let rows: [[String: Any]] = lines.map { line in
            var row: [String: Any] = ["x": line.text]
            if let time = line.time { row["t"] = time }
            return row
        }
        if let data = try? JSONSerialization.data(withJSONObject: rows) {
            try? data.write(to: lyricsDir.appendingPathComponent(trackId + ".json"), options: .atomic)
        }
    }

    /// Sözleri henüz alınmamış indirilmiş şarkıların sözlerini sunucudan alır (eski indirmeler için de).
    func fetchMissingLyrics() {
        if lyricsJob != nil || isOffline { return }
        let missing = done.filter { !FileManager.default.fileExists(atPath: lyricsDir.appendingPathComponent($0 + ".json").path) }
        if missing.isEmpty { return }
        lyricsJob = Task {
            defer { lyricsJob = nil }
            for id in missing {
                if Task.isCancelled || isOffline { return }
                // Bağlantı hatasında dur; sözü olmayan şarkı boş olarak kaydedilir ve yeniden sorulmaz.
                do {
                    saveLyrics(id, try await api.lyrics(id))
                } catch let e as ApiError where e.code != 0 && e.code != 401 {
                    continue
                } catch {
                    return
                }
            }
        }
    }

    func cover(_ id: String) -> URL? { covers.contains(id) ? coverDir.appendingPathComponent(id) : nil }

    /// İnmiş bütün parçalar, ada göre.
    func songs() -> [Track] { tracks.values.filter { done.contains($0.id) }.sorted { $0.id < $1.id }.sortedFor(.title) }

    func playlists() -> [Playlist] {
        lists.filter { $0.list.kind == .playlist }
            .map { s -> Playlist in
                var list = s.list
                list.trackCount = s.trackIds.filter(done.contains).count
                return list
            }
            .filter { $0.trackCount > 0 }
            .sorted { $0.title.lowercased() < $1.title.lowercased() }
    }

    func albums() -> [Playlist] {
        var groups: [String: [Track]] = [:]
        var orderOfIds: [String] = []
        for track in songs() where !track.albumId.isBlank {
            if groups[track.albumId] == nil { orderOfIds.append(track.albumId) }
            groups[track.albumId, default: []].append(track)
        }
        return orderOfIds.map { id -> Playlist in
            let list = groups[id] ?? []
            var artists: [String] = []
            for t in list where !artists.contains(t.artist) { artists.append(t.artist) }
            return Playlist(
                id: id,
                title: list[0].album,
                trackCount: list.count,
                duration: list.reduce(0) { $0 + $1.duration },
                kind: .album,
                artist: artists.count == 1 ? artists[0] : "",
                covers: [list[0].imageId],
                year: list[0].year
            )
        }.sorted { $0.title.lowercased() < $1.title.lowercased() }
    }

    func tracksOf(_ playlist: Playlist) -> [Track] {
        if let saved = saved(playlist.id) {
            return saved.trackIds.filter(done.contains).compactMap { tracks[$0] }
        }
        return songs().filter { $0.albumId == playlist.id }
    }

    // MARK: Düzenleme

    /// Listeyi indirilecekler arasına alır ya da içeriği değiştiyse günceller.
    func save(_ list: Playlist, _ content: [Track], _ quality: Quality) {
        var ids: [String] = []
        var seen = Set<String>()
        for t in content where seen.insert(t.id).inserted { ids.append(t.id) }
        var copy = list
        copy.year = 0 // indekse yazılmaz; aynı içeriği değişmiş sanmayalım
        copy.favorite = false
        copy.trackCount = ids.count
        copy.duration = content.reduce(0) { $0 + $1.duration }
        let entry = SavedList(list: copy, trackIds: ids, quality: quality)
        if saved(list.id) == entry { return }
        for t in content {
            var plain = t
            plain.entryId = ""
            plain.favorite = false
            tracks[t.id] = plain
        }
        lists = lists.filter { $0.list.id != list.id } + [entry]
        clean()
    }

    func remove(_ listId: String) {
        lists = lists.filter { $0.list.id != listId }
        clean()
    }

    func removeAll() {
        lists = []
        clean()
    }

    /// İndirilemeyenleri yeniden sıraya koyar.
    func retry() {
        failed = []
        noSpace = false
    }

    /// Artık hiçbir listede olmayan parçaların dosyalarını siler ve dizini yazar.
    private func clean() {
        let fm = FileManager.default
        let wanted = Set(lists.flatMap(\.trackIds))
        for id in done.subtracting(wanted) {
            if let name = files[id] {
                let file = audioDir.appendingPathComponent(name)
                bytes -= size(file)
                try? fm.removeItem(at: file)
            }
            files[id] = nil
            try? fm.removeItem(at: lyricsDir.appendingPathComponent(id + ".json"))
        }
        done.formIntersection(wanted)
        failed.formIntersection(wanted)
        tracks = tracks.filter { wanted.contains($0.key) }
        let images = Set(tracks.values.map(\.imageId)).union(lists.map(\.list.id))
        for id in covers.subtracting(images) {
            let file = coverDir.appendingPathComponent(id)
            bytes -= size(file)
            try? fm.removeItem(at: file)
        }
        covers.formIntersection(images)
        store()
    }

    // MARK: İndirme

    private func next() -> Track? {
        if stop || !canDownload() { return nil }
        for s in lists {
            for id in s.trackIds where !done.contains(id) && !active.contains(id) && !failed.contains(id) {
                if let track = tracks[id] { return track }
            }
        }
        return nil
    }

    func hasPending() -> Bool {
        !noSpace && lists.contains { s in s.trackIds.contains { !done.contains($0) && !failed.contains($0) } }
    }

    /// Bekleyen indirme varsa ve bağlantı uygunsa başlatır (Android'deki DownloadService.startIfNeeded).
    func startIfNeeded() {
        if running || !hasPending() || !canDownload() { return }
        running = true
        stop = false
        fetchListCovers()
        pump()
    }

    /// Boş işçi varsa sıradaki parçaları başlatır; iş kalmadıysa indirmeyi bitirir.
    private func pump() {
        while active.count < Self.workers, let track = next() {
            begin(track, attempt: 1)
        }
        if active.isEmpty && running {
            running = false
            // İndirme sürerken eklenen listelerin kapakları
            fetchListCovers()
        }
    }

    private func fetchListCovers() {
        let ids = lists.filter { !$0.list.isLocal && $0.list.kind != .smart && $0.list.id != Self.singlesId }.map(\.list.id)
        Task { for id in ids { await fetchCover(id) } }
    }

    private func begin(_ track: Track, attempt: Int) {
        if usableSpace() < Self.minSpace {
            noSpace = true
            stop = true
            return
        }
        guard let quality = lists.first(where: { $0.trackIds.contains(track.id) })?.quality,
              let url = api.downloadUrl(track.id, quality) else {
            failed.insert(track.id)
            return
        }
        var request = URLRequest(url: url)
        request.setValue(api.authHeader(), forHTTPHeaderField: "Authorization")
        request.timeoutInterval = 90
        request.allowsExpensiveNetworkAccess = !prefs.wifiOnly
        active.insert(track.id)
        downloader.start(request, id: track.id, attempt: attempt)
    }

    /// Bir indirme görevi bitti (başarılı ya da değil).
    private func finished(_ id: String, _ attempt: Int, _ part: URL?) async {
        let fm = FileManager.default
        guard active.contains(id), let track = tracks[id] else {
            if let part { try? fm.removeItem(at: part) }
            return
        }
        var ok = false
        if let part, size(part) > 0 { ok = await complete(part, track) }
        if ok, let part, lists.contains(where: { $0.trackIds.contains(id) }) {
            let name = id + "." + part.pathExtension
            let file = audioDir.appendingPathComponent(name)
            try? fm.removeItem(at: file)
            if (try? fm.moveItem(at: part, to: file)) != nil {
                files[id] = name
                bytes += size(file)
                done.insert(id)
                Task { await fetchCover(track.imageId) }
                Task { if let lines = try? await api.lyrics(id) { saveLyrics(id, lines) } }
            }
        } else if !ok {
            if let part { try? fm.removeItem(at: part) }
            if attempt < Self.attempts {
                try? await Task.sleep(for: .seconds(1))
                if await api.reachable() {
                    if !stop && active.contains(id) && lists.contains(where: { $0.trackIds.contains(id) }) {
                        active.remove(id)
                        begin(track, attempt: attempt + 1)
                        pump()
                        return
                    }
                } else {
                    stop = true // bağlantı koptu: başarısız sayma, sonra sürer
                }
            } else if !stop {
                failed.insert(id)
            }
        }
        if let part { try? fm.removeItem(at: part) }
        active.remove(id)
        pump()
    }

    private func fetchCover(_ id: String) async {
        if covers.contains(id) { return }
        guard let url = api.remoteCover(id) else { return }
        var request = URLRequest(url: url)
        request.setValue(api.authHeader(), forHTTPHeaderField: "Authorization")
        guard let (data, response) = try? await api.session.data(for: request),
              let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode), !data.isEmpty else { return }
        let file = coverDir.appendingPathComponent(id)
        guard !covers.contains(id), (try? data.write(to: file, options: .atomic)) != nil else { return }
        bytes += Int64(data.count)
        covers.insert(id)
    }

    /// Yarım kalan çeviri de başarılı yanıt gibi bitebilir; süresi tutmuyorsa geçersizdir.
    private func complete(_ file: URL, _ track: Track) async -> Bool {
        let asset = AVURLAsset(url: file, options: [AVURLAssetPreferPreciseDurationAndTimingKey: true])
        guard let length = try? await asset.load(.duration).seconds, length.isFinite else { return false }
        return length > track.duration * 0.97 - 2
    }

    private func usableSpace() -> Int64 {
        let values = try? dir.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        return values?.volumeAvailableCapacityForImportantUsage ?? .max
    }

    private func size(_ file: URL) -> Int64 {
        Int64((try? file.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0)
    }

    // MARK: Dizin

    private func store() {
        let json: Json = [
            "tracks": tracks.values.map { t -> Json in
                ["id": t.id, "title": t.title, "artist": t.artist, "album": t.album,
                 "albumId": t.albumId, "imageId": t.imageId, "genre": t.genre, "duration": t.duration, "gain": t.gain,
                 "year": t.year, "played": t.played, "added": t.added, "lastPlayed": t.lastPlayed]
            },
            "lists": lists.map { s -> Json in
                ["id": s.list.id, "title": s.list.title, "kind": s.list.kind.rawValue,
                 "artist": s.list.artist, "duration": s.list.duration, "covers": s.list.covers,
                 "quality": s.quality.rawValue, "tracks": s.trackIds]
            },
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: json) else { return }
        try? data.write(to: index, options: .atomic)
    }

    private func load() {
        let fm = FileManager.default
        let audio = (try? fm.contentsOfDirectory(at: audioDir, includingPropertiesForKeys: [.fileSizeKey])) ?? []
        let images = (try? fm.contentsOfDirectory(at: coverDir, includingPropertiesForKeys: [.fileSizeKey])) ?? []
        // Yarım kalan indirmeler
        var whole: [URL] = []
        for file in audio {
            if file.lastPathComponent.hasPrefix(Downloader.partPrefix) { try? fm.removeItem(at: file) } else { whole.append(file) }
        }
        guard let data = try? Data(contentsOf: index),
              let json = try? JSONSerialization.jsonObject(with: data) as? Json else { return }
        for o in json.list("tracks") {
            let track = Track(
                id: o.str("id"), title: o.str("title"), artist: o.str("artist"), album: o.str("album"),
                imageId: o.str("imageId"), duration: o.num("duration"), genre: realGenre(o.str("genre")), albumId: o.str("albumId"),
                gain: o.num("gain"), year: o.int("year"), played: o.int("played"), added: o.str("added"), lastPlayed: o.str("lastPlayed")
            )
            tracks[track.id] = track
        }
        lists = json.list("lists").compactMap { o -> SavedList? in
            let ids = o["tracks"] as? [String] ?? []
            guard let kind = Playlist.Kind(rawValue: o.str("kind")), let quality = Quality(rawValue: o.str("quality")) else { return nil }
            return SavedList(
                list: Playlist(
                    id: o.str("id"), title: o.str("title"), trackCount: ids.count, duration: o.num("duration"),
                    kind: kind, artist: o.str("artist"), covers: o["covers"] as? [String] ?? []
                ),
                trackIds: ids,
                quality: quality
            )
        }
        for file in whole {
            let id = file.deletingPathExtension().lastPathComponent
            if tracks[id] != nil {
                files[id] = file.lastPathComponent
                done.insert(id)
            }
        }
        covers = Set(images.map(\.lastPathComponent))
        bytes = (whole + images).reduce(0) { $0 + size($1) }
    }
}

/// Arka plan indirme oturumu. Görev bitince dosyayı kalıcı klasöre taşır ve haber verir.
final class Downloader: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    static let shared = Downloader()
    static let partPrefix = "part-"

    var audioDir = FileManager.default.temporaryDirectory
    /// (parça kimliği, kaçıncı deneme, inen dosya ya da başarısızsa nil)
    var onFinished: (@Sendable (String, Int, URL?) -> Void)?
    /// Sistem uygulamayı indirme olayları için uyandırdığında verdiği tamamlayıcı.
    var backgroundCompletion: (() -> Void)?

    private let lock = NSLock()
    private var landed: [Int: URL] = [:]

    private lazy var session: URLSession = {
        let config = URLSessionConfiguration.background(withIdentifier: "com.oxitune.app.downloads")
        config.isDiscretionary = false
        config.sessionSendsLaunchEvents = true
        config.httpMaximumConnectionsPerHost = 3
        config.timeoutIntervalForRequest = 90
        return URLSession(configuration: config, delegate: self, delegateQueue: nil)
    }()

    func start(_ request: URLRequest, id: String, attempt: Int) {
        let task = session.downloadTask(with: request)
        task.taskDescription = "\(attempt)|\(id)"
        task.resume()
    }

    func cancelLeftovers() {
        session.getAllTasks { tasks in tasks.forEach { $0.cancel() } }
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        guard let http = downloadTask.response as? HTTPURLResponse, (200..<300).contains(http.statusCode),
              let (id, _) = Self.parse(downloadTask.taskDescription) else { return }
        // Geçici dosya bu çağrı dönünce silinir; hemen taşınmalı. Uzantı AVPlayer'ın biçimi tanıması için gerekir.
        let ext = Self.fileExtension(for: http, url: downloadTask.originalRequest?.url)
        let part = audioDir.appendingPathComponent("\(Self.partPrefix)\(UUID().uuidString)-\(id).\(ext)")
        guard (try? FileManager.default.moveItem(at: location, to: part)) != nil else { return }
        lock.lock()
        landed[downloadTask.taskIdentifier] = part
        lock.unlock()
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        lock.lock()
        let part = landed.removeValue(forKey: task.taskIdentifier)
        lock.unlock()
        guard let (id, attempt) = Self.parse(task.taskDescription) else { return }
        if error != nil, let part { try? FileManager.default.removeItem(at: part) }
        onFinished?(id, attempt, error == nil ? part : nil)
    }

    func urlSessionDidFinishEvents(forBackgroundURLSession session: URLSession) {
        DispatchQueue.main.async {
            self.backgroundCompletion?()
            self.backgroundCompletion = nil
        }
    }

    private static func parse(_ description: String?) -> (String, Int)? {
        guard let parts = description?.split(separator: "|", maxSplits: 1), parts.count == 2, let attempt = Int(parts[0]) else { return nil }
        return (String(parts[1]), attempt)
    }

    private static func fileExtension(for response: HTTPURLResponse, url: URL?) -> String {
        if let ext = url?.pathExtension, !ext.isEmpty { return ext.lowercased() }
        switch (response.mimeType ?? "").lowercased() {
        case "audio/mpeg", "audio/mp3": return "mp3"
        case "audio/flac", "audio/x-flac": return "flac"
        case "audio/mp4", "audio/x-m4a", "audio/m4a": return "m4a"
        case "audio/aac": return "aac"
        case "audio/wav", "audio/x-wav", "audio/wave": return "wav"
        case "audio/ogg", "application/ogg": return "ogg"
        case "audio/opus": return "opus"
        case "audio/webm": return "webm"
        default:
            let ext = ((response.suggestedFilename ?? "") as NSString).pathExtension.lowercased()
            return ext.isEmpty || ext == "bin" ? "mp3" : ext
        }
    }
}
