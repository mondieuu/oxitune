import Foundation

/// Açılabilen bir liste: Jellyfin çalma listesi, albüm ya da tür.
struct Playlist: Hashable, Identifiable {
    /// artist ve genre sunucuda ayrı birer öğe değildir: şarkılardan türetilir. smart: sunucunun sıraladığı hazır listeler.
    enum Kind: String { case playlist = "Playlist", album = "Album", genre = "Genre", artist = "Artist", smart = "Smart", rule = "Rule", folder = "Folder" }

    /// Parçaları kitaplıktaki şarkılardan süzülen, kapağı da onlardan derlenen liste.
    var isLocal: Bool { kind == .genre || kind == .artist || kind == .rule }

    var id: String
    var title: String
    var trackCount: Int
    var duration: Double
    var kind: Kind
    var artist = "" // yalnızca albümde
    var imageTag = "" // kapak değişince sunucu yenisini verir; adrese eklenince eski kapak önbellekte kalmaz
    var covers: [String] = [] // yalnızca türde: kapağı oluşturan parçaların kapakları
    var year = 0 // yalnızca albümde; 0 ise bilinmiyor
    var favorite = false // yalnızca albümde, sunucudan geldiği an
}

struct Track: Hashable, Identifiable {
    var id: String
    var title: String
    var artist: String
    var album: String
    var imageId: String // kapağı gösterilecek öğe (albüm ya da parçanın kendisi)
    var duration: Double
    var genre = ""
    var albumId = ""
    var entryId = "" // çalma listesindeki satırın kimliği; çıkarmak için gerekir
    var favorite = false
    var gain = 0.0 // ses dengeleme (dB); 0 ise bilinmiyor
    // Akıllı listeler ve ana sayfa için
    var year = 0
    var played = 0 // çalma sayısı
    var added = "" // kitaplığa eklendiği an (ISO)
    var lastPlayed = ""

    /// "A, B" biçiminde birleşik yazılan sanatçıların tek tek adları.
    var artistNames: [String] { artist.components(separatedBy: ", ").map(\.trimmed).filter { !$0.isEmpty } }
}

/// Hazır listeler: sunucu sıralar, uygulama yalnızca gösterir.
enum Smart: String, CaseIterable {
    case favorites, mostPlayed, recentlyPlayed, recentlyAdded

    var playlist: Playlist { Playlist(id: "smart:\(rawValue)", title: rawValue, trackCount: 0, duration: 0, kind: .smart) }

    init?(_ playlist: Playlist) {
        guard playlist.kind == .smart, playlist.id.hasPrefix("smart:") else { return nil }
        self.init(rawValue: String(playlist.id.dropFirst(6)))
    }
}

struct LyricLine: Hashable {
    var time: Double? // saniye; eşzamanlı değilse nil
    var text: String
}

/// code: HTTP durum kodu; ağ hatasında 0.
struct ApiError: Error {
    let message: String
    let code: Int
    init(_ message: String, _ code: Int) {
        self.message = message
        self.code = code
    }
}

typealias Json = [String: Any]

extension Dictionary where Key == String, Value == Any {
    func str(_ key: String) -> String { self[key] as? String ?? "" }
    func int(_ key: String) -> Int { (self[key] as? NSNumber)?.intValue ?? 0 }
    func num(_ key: String) -> Double { (self[key] as? NSNumber)?.doubleValue ?? 0 }
    func bool(_ key: String) -> Bool { self[key] as? Bool ?? false }
    func obj(_ key: String) -> Json? { self[key] as? Json }
    func list(_ key: String) -> [Json] { self[key] as? [Json] ?? [] }
}

extension String {
    var isBlank: Bool { trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
    func ifBlank(_ other: @autoclosure () -> String) -> String { isBlank ? other() : self }
}

/// Jellyfin sunucusuyla konuşan katman.
@MainActor
final class Api {
    private let prefs: Prefs
    let session: URLSession
    private let probeSession: URLSession
    var offline: Offline!

    init(prefs: Prefs) {
        self.prefs = prefs
        let config = URLSessionConfiguration.default
        config.timeoutIntervalForRequest = 30
        config.waitsForConnectivity = false
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        session = URLSession(configuration: config)
        let probe = URLSessionConfiguration.ephemeral
        probe.timeoutIntervalForResource = 4
        probe.waitsForConnectivity = false
        probeSession = URLSession(configuration: probe)
    }

    // Yoklamada yanıt veren adres (kullanıcının giriş ekranında yazdığı sunucu).
    private var active: String?
    private var probeTask: Task<Bool, Never>?

    private var candidates: [String] {
        var out: [String] = []
        for raw in [prefs.server] {
            var s = raw.trimmed
            while s.hasSuffix("/") { s.removeLast() }
            if !s.isEmpty && !out.contains(s) { out.append(s) }
        }
        return out
    }

    /// Şu an kullanılan sunucu adresi.
    var base: String { active ?? candidates.first ?? "" }

    /// Ulaşılabilen ilk adresi seçer. Ağ değişince (evden çıkınca) yeniden çağrılır.
    /// - Returns: seçilen adres değiştiyse true.
    @discardableResult
    func resolveServer() async -> Bool {
        // Aynı anda tek yoklama: sonrakiler öncekinin bitmesini bekler.
        let previous = probeTask
        let task = Task { [weak self] () -> Bool in
            _ = await previous?.value
            guard let self else { return false }
            return await self.probe()
        }
        probeTask = task
        return await task.value
    }

    private func probe() async -> Bool {
        let before = active
        var found: String?
        let all = candidates
        for (i, candidate) in all.enumerated() {
            guard let url = URL(string: "\(candidate)/System/Info/Public") else { continue }
            var request = URLRequest(url: url)
            // Ev adresi yanıt vermiyorsa beklemeden sıradakine geç; son aday için süre daha uzun.
            request.timeoutInterval = i < all.count - 1 ? 1.5 : 4
            request.setValue(authHeader(), forHTTPHeaderField: "Authorization")
            if let (_, response) = try? await probeSession.data(for: request),
               let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) {
                found = candidate
                break
            }
        }
        active = found
        return found != nil && found != before
    }

    /// Sunucuya şu an ulaşılabiliyor mu?
    func reachable() async -> Bool {
        await resolveServer()
        return active != nil
    }

    /// Sunucu adresi elle değişince seçimi sıfırlar.
    func forgetServer() {
        active = nil
    }

    /// Jellyfin'in beklediği istemci kimliği; oturum açıksa belirteci de taşır.
    func authHeader() -> String {
        let token = prefs.token.map { ", Token=\"\($0)\"" } ?? ""
        return "MediaBrowser Client=\"Oxitune\", Device=\"iOS\", DeviceId=\"\(prefs.deviceId)\", Version=\"\(Build.version)\"\(token)"
    }

    /// İstek bizim sunucuya gidiyorsa kimlik başlığı; başka adreslere (internetteki kapaklar) belirteç gönderilmez.
    func authHeader(for url: URL) -> String? {
        guard let host = url.host else { return nil }
        return candidates.contains { URL(string: $0)?.host == host } ? authHeader() : nil
    }

    /// Çevrimdışıyken indirilen kapak; albümde kendi kapağı yoksa parçasınınki.
    func coverUrl(_ playlist: Playlist, size: Int = 600) -> URL? {
        if offline.isOffline {
            for id in [playlist.id] + playlist.covers {
                if let local = offline.cover(id) { return local }
            }
        }
        let tag = playlist.imageTag.isBlank ? "" : "&tag=\(playlist.imageTag)"
        return URL(string: remoteCoverString(playlist.id, size: size) + tag)
    }

    /// Parça kapağı: inmişse telefondaki, değilse sunucudaki.
    func coverUrl(_ itemId: String, size: Int = 600) -> URL? { offline.cover(itemId) ?? remoteCover(itemId, size: size) }

    /// İndirme adresi. playSessionId her seferinde farklı olmalı: yoksa sunucu önceki kalitedeki çeviriyi yeniden verir.
    func downloadUrl(_ trackId: String, _ quality: Quality) -> URL? {
        if quality.kbps == 0 {
            // Dosya olduğu gibi iner; iPhone'un çalamadığı biçimleri (ogg, opus…) sunucu yüksek kalitede mp3'e çevirir.
            return universalUrl(trackId, kbps: 0, token: false)
        }
        return try? url("/Audio/\(trackId)/stream.mp3", [
            ("static", "false"),
            ("audioCodec", "mp3"),
            ("audioBitRate", String(quality.kbps * 1000)),
            ("deviceId", prefs.deviceId),
            ("playSessionId", UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()),
        ])
    }

    private func remoteCoverString(_ itemId: String, size: Int) -> String {
        let id = itemId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? itemId
        return "\(base)/Items/\(id)/Images/Primary?maxHeight=\(size)&quality=90"
    }

    func remoteCover(_ itemId: String, size: Int = 600) -> URL? { URL(string: remoteCoverString(itemId, size: size)) }

    /// iPhone'un çalabildiği biçimler olduğu gibi gelir; gerisini (ogg, opus, webm…) sunucu mp3'e çevirir.
    /// AVPlayer'a başlık vermek resmî olarak desteklenmediği için belirteç adreste de taşınır.
    /// Mobil veride ayarlardaki akış kalitesi uygulanır; Wi-Fi'da dosya olduğu gibi gelir.
    func streamUrl(_ trackId: String) -> URL? {
        universalUrl(trackId, kbps: Net.shared.unmetered ? 0 : prefs.streamQuality.kbps, token: true)
    }

    private func universalUrl(_ trackId: String, kbps: Int, token: Bool) -> URL? {
        var query = [
            ("userId", prefs.userId),
            ("deviceId", prefs.deviceId),
            ("container", "mp3,aac,m4a,m4b,flac,alac,wav"),
            ("transcodingContainer", "mp3"),
            ("transcodingProtocol", "http"),
            ("audioCodec", "mp3"),
            ("maxStreamingBitrate", kbps > 0 ? String(kbps * 1000) : "140000000"),
            ("audioBitRate", String((kbps > 0 ? kbps : 320) * 1000)),
            ("enableRedirection", "false"),
        ]
        if token, let value = prefs.token { query.append(("api_key", value)) }
        return try? url("/Audio/\(trackId)/universal", query)
    }

    private func url(_ path: String, _ query: [(String, String)] = []) throws -> URL {
        guard var parts = URLComponents(string: base + path), parts.host?.isEmpty == false else {
            throw ApiError(S.badAddress, 0)
        }
        if !query.isEmpty {
            parts.queryItems = query.map { URLQueryItem(name: $0.0, value: $0.1) }
            // URLComponents "+" işaretini kodlamaz; sunucu onu boşluk sayar.
            parts.percentEncodedQuery = parts.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        }
        guard let url = parts.url else { throw ApiError(S.badAddress, 0) }
        return url
    }

    /// Ağ hatasında adresi yeniden seçip bir kez daha dener.
    @discardableResult
    private func call(_ path: String, post: Json? = nil, delete: Bool = false, query: [(String, String)] = [],
                      raw: (body: Data, type: String)? = nil) async throws -> Data {
        if active == nil {
            guard await reachable() else { throw ApiError(S.unreachable, 0) }
        }
        do {
            return try await send(url(path, query), post, delete, raw)
        } catch let e as ApiError {
            guard e.code == 0, await resolveServer() else { throw e }
            return try await send(url(path, query), post, delete, raw)
        }
    }

    private func send(_ url: URL, _ post: Json?, _ delete: Bool, _ raw: (body: Data, type: String)? = nil) async throws -> Data {
        var request = URLRequest(url: url)
        if let raw {
            request.httpMethod = "POST"
            request.httpBody = raw.body
            request.setValue(raw.type, forHTTPHeaderField: "Content-Type")
            request.timeoutInterval = 60
        }
        if let post {
            request.httpMethod = "POST"
            request.httpBody = try? JSONSerialization.data(withJSONObject: post)
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        if delete { request.httpMethod = "DELETE" }
        request.setValue(authHeader(), forHTTPHeaderField: "Authorization")
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await session.data(for: request)
        } catch {
            if Task.isCancelled { throw CancellationError() }
            throw ApiError(S.unreachable, 0)
        }
        let code = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(code) else {
            let message: String
            switch code {
            case 401: message = S.sessionExpired
            case 403: message = S.notAllowed
            case 404: message = S.notFound
            default: message = S.serverError(code)
            }
            throw ApiError(message, code)
        }
        return data
    }

    private func get(_ path: String, _ query: [(String, String)] = []) async throws -> Json {
        let data = try await call(path, query: query)
        guard let json = try? JSONSerialization.jsonObject(with: data) as? Json else { throw ApiError(S.badResponse, 0) }
        return json
    }

    private func object(_ data: Data) throws -> Json {
        guard let json = try? JSONSerialization.jsonObject(with: data) as? Json else { throw ApiError(S.badResponse, 0) }
        return json
    }

    /// - Returns: (belirteç, kullanıcı kimliği, kullanıcı adı)
    func login(_ username: String, _ password: String) async throws -> (String, String, String) {
        let data: Data
        do {
            data = try await call("/Users/AuthenticateByName", post: ["Username": username, "Pw": password])
        } catch let e as ApiError {
            throw e.code == 401 ? ApiError(S.wrongPassword, 401) : e
        }
        let json = try object(data)
        let user = json.obj("User") ?? [:]
        let token = json.str("AccessToken")
        guard !token.isEmpty, !user.str("Id").isEmpty else { throw ApiError(S.badResponse, 0) }
        return (token, user.str("Id"), user.str("Name"))
    }

    func logout() async throws {
        try await call("/Sessions/Logout", post: [:])
    }

    func playlists() async throws -> [Playlist] {
        try await get("/Items", [
            ("userId", prefs.userId),
            ("includeItemTypes", "Playlist"),
            ("mediaTypes", "Audio"),
            ("recursive", "true"),
            ("fields", "ChildCount"),
        ]).list("Items").map { o in
            Playlist(
                id: o.str("Id"),
                title: o.str("Name"),
                trackCount: o.int("ChildCount"),
                duration: ticks(o.num("RunTimeTicks")),
                kind: .playlist,
                imageTag: o.obj("ImageTags")?.str("Primary") ?? ""
            )
        }.sorted { $0.title.lowercased() < $1.title.lowercased() }
    }

    func albums() async throws -> [Playlist] {
        try await get("/Items", [
            ("userId", prefs.userId),
            ("includeItemTypes", "MusicAlbum"),
            ("recursive", "true"),
            ("sortBy", "SortName"),
            ("fields", "ChildCount"),
        ]).list("Items").map { o in
            Playlist(
                id: o.str("Id"),
                title: o.str("Name"),
                trackCount: o.int("ChildCount"),
                duration: ticks(o.num("RunTimeTicks")),
                kind: .album,
                artist: o.str("AlbumArtist"),
                year: o.int("ProductionYear"),
                favorite: o.obj("UserData")?.bool("IsFavorite") ?? false
            )
        }
    }

    struct ArtistInfo {
        var id: String
        var name: String
        var favorite: Bool
    }

    /// Sunucudaki sanatçı kayıtları; favorilemek için kimlikleri gerekir.
    func artistInfo() async throws -> [ArtistInfo] {
        try await get("/Artists", [("userId", prefs.userId)]).list("Items").map { o in
            ArtistInfo(id: o.str("Id"), name: o.str("Name"), favorite: o.obj("UserData")?.bool("IsFavorite") ?? false)
        }
    }

    /// Kitaplıktaki bütün parçalar, ada göre sıralı.
    func allTracks() async throws -> [Track] {
        try await get("/Items", [
            ("userId", prefs.userId),
            ("includeItemTypes", "Audio"),
            ("recursive", "true"),
            ("sortBy", "SortName"),
            ("fields", "Genres,DateCreated"),
        ]).list("Items").map(parseTrack)
    }

    /// Parça sayısı; kitaplığın değişip değişmediğini ucuza anlamak için.
    func trackCount() async throws -> Int {
        try await get("/Items", [
            ("userId", prefs.userId),
            ("includeItemTypes", "Audio"),
            ("recursive", "true"),
            ("limit", "0"),
        ]).int("TotalRecordCount")
    }

    /// Çalma listesinin ya da albümün parçaları. Türün parçaları sunucudan değil, bütün şarkılardan süzülür.
    func tracks(_ playlist: Playlist) async throws -> [Track] {
        let json: Json
        switch playlist.kind {
        case .genre:
            return try await allTracks().filter { $0.genre == playlist.title }
        case .artist:
            return try await allTracks().filter { $0.artistNames.contains(playlist.title) }
        case .rule, .folder:
            return [] // telefonda durur; sunucudan istenmez
        case .smart:
            guard let smart = Smart(playlist) else { return [] }
            return try await smartTracks(smart)
        case .playlist:
            json = try await get("/Playlists/\(playlist.id)/Items", [("userId", prefs.userId), ("fields", "Genres")])
        case .album:
            json = try await get("/Items", [
                ("userId", prefs.userId),
                ("parentId", playlist.id),
                ("fields", "Genres"),
                ("recursive", "true"),
                ("includeItemTypes", "Audio"),
                ("sortBy", "ParentIndexNumber,IndexNumber,SortName"),
            ])
        }
        return json.list("Items").filter { $0.str("Type") == "Audio" }.map(parseTrack)
    }

    func smartTracks(_ smart: Smart) async throws -> [Track] {
        var query = [
            ("userId", prefs.userId),
            ("includeItemTypes", "Audio"),
            ("recursive", "true"),
            ("fields", "Genres"),
        ]
        switch smart {
        case .favorites:
            query += [("filters", "IsFavorite"), ("sortBy", "SortName")]
        case .mostPlayed:
            query += [("filters", "IsPlayed"), ("sortBy", "PlayCount"), ("sortOrder", "Descending"), ("limit", "100")]
        case .recentlyPlayed:
            query += [("filters", "IsPlayed"), ("sortBy", "DatePlayed"), ("sortOrder", "Descending"), ("limit", "100")]
        case .recentlyAdded:
            query += [("sortBy", "DateCreated"), ("sortOrder", "Descending"), ("limit", "100")]
        }
        return try await get("/Items", query).list("Items").map(parseTrack)
    }

    // MARK: Favoriler, sözler, dinleme bildirimi

    func setFavorite(_ trackId: String, _ on: Bool) async throws {
        do {
            try await call("/UserFavoriteItems/\(trackId)", post: on ? [:] : nil, delete: !on, query: [("userId", prefs.userId)])
        } catch let e as ApiError where e.code == 404 || e.code == 405 {
            // Eski sunucu sürümlerindeki adres
            try await call("/Users/\(prefs.userId)/FavoriteItems/\(trackId)", post: on ? [:] : nil, delete: !on)
        }
    }

    /// Çevrimdışı dinlenen şarkıyı sonradan "çalındı" diye işler: çalma sayısı artar, son çalınma tarihi yazılır.
    func markPlayed(_ trackId: String, at date: Date) async throws {
        let stamp = ISO8601DateFormatter().string(from: date)
        do {
            try await call("/UserPlayedItems/\(trackId)", post: [:], query: [("userId", prefs.userId), ("datePlayed", stamp)])
        } catch let e as ApiError where e.code == 404 || e.code == 405 {
            try await call("/Users/\(prefs.userId)/PlayedItems/\(trackId)", post: [:], query: [("datePlayed", stamp)])
        }
    }

    /// Şarkının sunucudaki sözleri; yoksa boş.
    func lyrics(_ trackId: String) async throws -> [LyricLine] {
        do {
            return try await get("/Audio/\(trackId)/Lyrics").list("Lyrics").compactMap { o in
                let text = o.str("Text")
                let start = (o["Start"] as? NSNumber).map { ticks($0.doubleValue) }
                return text.isBlank && start == nil ? nil : LyricLine(time: start, text: text)
            }
        } catch let e as ApiError where e.code == 404 {
            return []
        }
    }

    enum PlaybackEvent: String { case start = "", progress = "/Progress", stopped = "/Stopped" }

    /// Çalınan şarkıyı sunucuya bildirir: çalma sayıları ve "son çalınanlar" buradan beslenir.
    /// - Returns: sunucuya ulaştıysa true
    @discardableResult
    func report(_ event: PlaybackEvent, trackId: String, position: Double, paused: Bool) async -> Bool {
        guard !offline.isOffline, prefs.token != nil else { return false }
        let body: Json = [
            "ItemId": trackId,
            "PositionTicks": Int64(max(0, position) * 10_000_000),
            "IsPaused": paused,
            "CanSeek": true,
            "PlayMethod": "DirectStream",
        ]
        return (try? await call("/Sessions/Playing\(event.rawValue)", post: body)) != nil
    }

    // MARK: Çalma listesi düzenleme

    /// - Returns: yeni listenin kimliği
    @discardableResult
    func createPlaylist(_ name: String, _ trackId: String?) async throws -> String {
        // Jellyfin listeyi adıyla bir klasörde tutar ve noktayla başlayan klasörleri ilk taramada siler;
        // böyle adlarda liste önce güvenli bir adla açılır, sonra yeniden adlandırılır.
        let hidden = name.hasPrefix(".")
        let body: Json = [
            "Name": hidden ? "Liste \(name)" : name,
            "UserId": prefs.userId,
            "MediaType": "Audio",
            "Ids": trackId.map { [$0] } ?? [String](),
        ]
        let id = try object(await call("/Playlists", post: body)).str("Id")
        guard !id.isEmpty else { throw ApiError(S.badResponse, 0) }
        if hidden { try await call("/Playlists/\(id)", post: ["Name": name]) }
        return id
    }

    func renamePlaylist(_ playlistId: String, _ name: String) async throws {
        try await call("/Playlists/\(playlistId)", post: ["Name": name])
    }

    /// Listedeki bir satırı yeni sırasına taşır (0 = en üst).
    func movePlaylistItem(_ playlistId: String, _ entryId: String, to index: Int) async throws {
        try await call("/Playlists/\(playlistId)/Items/\(entryId)/Move/\(index)", post: [:])
    }

    func addToPlaylist(_ playlistId: String, _ trackId: String) async throws {
        try await call("/Playlists/\(playlistId)/Items", post: [:], query: [("ids", trackId), ("userId", prefs.userId)])
    }

    func removeFromPlaylist(_ playlistId: String, _ entryId: String) async throws {
        try await call("/Playlists/\(playlistId)/Items", delete: true, query: [("entryIds", entryId)])
    }

    /// Listenin kapağını değiştirir. Jellyfin görseli base64 metni olarak bekler.
    func setCover(_ playlistId: String, jpeg: Data) async throws {
        try await call("/Items/\(playlistId)/Images/Primary", raw: (jpeg.base64EncodedData(), "image/jpeg"))
    }

    /// Seçilen kapağı kaldırır; liste yeniden şarkılarından derlenen kapağa döner.
    func removeCover(_ playlistId: String) async throws {
        try await call("/Items/\(playlistId)/Images/Primary", delete: true)
    }

    /// Yalnızca çalma listesini siler; şarkılar kitaplıkta kalır.
    func deletePlaylist(_ playlist: Playlist) async throws {
        precondition(playlist.kind == .playlist)
        try await call("/Items/\(playlist.id)", delete: true)
    }

    func search(_ query: String) async throws -> [Track] {
        try await get("/Items", [
            ("userId", prefs.userId),
            ("searchTerm", query),
            ("includeItemTypes", "Audio"),
            ("recursive", "true"),
            ("limit", "200"),
        ]).list("Items").map(parseTrack)
    }

    private func parseTrack(_ o: Json) -> Track {
        let artists = (o["Artists"] as? [Any] ?? []).compactMap { $0 as? String }
        let artist = artists.filter { !$0.isBlank }.joined(separator: ", ")
            .ifBlank(o.str("AlbumArtist"))
            .ifBlank(S.unknownArtist)
        let id = o.str("Id")
        let albumId = o.str("AlbumId")
        let ownImage = !(o.obj("ImageTags")?.str("Primary") ?? "").isBlank
        let albumImage = !albumId.isBlank && !o.str("AlbumPrimaryImageTag").isBlank
        return Track(
            id: id,
            title: o.str("Name"),
            artist: artist,
            album: o.str("Album"),
            imageId: !ownImage && albumImage ? albumId : id,
            duration: ticks(o.num("RunTimeTicks")),
            genre: realGenre((o["Genres"] as? [Any])?.first as? String ?? ""),
            albumId: albumId,
            entryId: o.str("PlaylistItemId"),
            favorite: o.obj("UserData")?.bool("IsFavorite") ?? false,
            gain: (o["NormalizationGain"] as? NSNumber)?.doubleValue ?? 0,
            year: o.int("ProductionYear"),
            played: o.obj("UserData")?.int("PlayCount") ?? 0,
            added: o.str("DateCreated"),
            lastPlayed: o.obj("UserData")?.str("LastPlayedDate") ?? ""
        )
    }

    private func ticks(_ value: Double) -> Double { value / 10_000_000.0 }
}

/// "Music", YouTube'dan inen dosyalardaki video kategorisidir; tür sayılmaz.
func realGenre(_ name: String) -> String { name == "Music" ? "" : name }
