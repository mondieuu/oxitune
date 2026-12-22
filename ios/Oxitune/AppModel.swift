import Foundation
import Observation
import SwiftUI
import UIKit

enum Session { case loading, loggedOut, loggedIn }

enum Tab: Int, CaseIterable { case playlists, albums, artists, songs, genres }

/// Bütün uygulama durumu (Android'deki MainViewModel karşılığı).
@MainActor
@Observable
final class AppModel {
    @ObservationIgnored let prefs: Prefs
    @ObservationIgnored let api: Api
    let offline: Offline
    let player: Player
    @ObservationIgnored private(set) var upload: Upload!
    @ObservationIgnored private var outbox: Outbox!
    @ObservationIgnored private var moveJob: Task<Void, Never>?

    func openUpload() {
        if offline.isOffline { toast(S.needsConnection) } else { upload.open() }
    }

    // MARK: Oturum
    private(set) var session = Session.loading
    private(set) var username: String
    private(set) var server: String
    private(set) var loginBusy = false
    private(set) var loginError: String?
    private(set) var loginErrorTick = 0 // her hatada artar; sallanma animasyonunu tetikler

    // MARK: Kitaplık
    private(set) var playlists: [Playlist] = []
    private(set) var albums: [Playlist] = []
    private(set) var songs: [Track] = []
    private(set) var genres: [Playlist] = []
    private(set) var artists: [Playlist] = []
    private(set) var favorites: Set<String> = []
    /// Hazır listeler yalnızca sunucu varken görünür.
    /// Çevrimdışıyken yalnızca telefonda parçası olan hazır listeler.
    var smartLists: [Playlist] {
        let all = Smart.allCases.map(\.playlist)
        return offline.isOffline ? all.filter { !offlineTracks($0).isEmpty } : all
    }

    /// Listenin telefondaki parçaları. Favoriler, listesi indirilmemiş olsa da inmiş bütün favorileri gösterir.
    private func offlineTracks(_ list: Playlist) -> [Track] {
        let saved = offline.tracksOf(list)
        guard Smart(list) == .favorites else { return saved }
        let ids = Set(saved.map(\.id))
        return saved.filter { favorites.contains($0.id) } + offline.songs().filter { favorites.contains($0.id) && !ids.contains($0.id) }
    }
    private(set) var theme: Theme
    private(set) var streamQuality: Quality
    private(set) var normalize: Bool
    /// Açık sözler: nil = yükleniyor.
    private(set) var lyrics: [LyricLine]?
    private(set) var lyricsFor: String?
    /// Güncelleme denetiminin sonucu (uyarı penceresinde gösterilir).
    private(set) var coverBusy = false
    var updateNotice: UpdateNotice?
    private(set) var checkingUpdate = false
    var tab = Tab.playlists
    var settingsOpen = false
    var adderOpen = false // açık listeye şarkı ekleme ekranı
    private(set) var adding: Set<String> = [] // sunucuya eklenmekte olan parçalar
    private(set) var sort = Sort.listOrder
    var serverInUse: String { api.base }
    private(set) var homeError: String?
    private(set) var homeLoaded = false
    private(set) var openId: String?
    private(set) var trail: [Playlist] = [] // geri dönülecek sayfalar (sanatçı → albüm)
    private(set) var header: Playlist?
    private(set) var tracks: [Track]? // nil = yükleniyor
    private(set) var query = ""
    private(set) var results: [Track] = []

    // MARK: Çalar
    var nowOpen = false
    var hasTrack: Bool { player.current != nil }
    var currentId: String? { player.current?.id }
    var isPlaying: Bool { player.isPlaying }

    // MARK: Kısa bildirim (Toast karşılığı)
    private(set) var toastText: String?
    @ObservationIgnored private var toastTask: Task<Void, Never>?

    @ObservationIgnored var foreground = true
    @ObservationIgnored private var libraryLoadedAt = 0.0
    @ObservationIgnored private var addChain: Task<Void, Never>?
    @ObservationIgnored private var searchJob: Task<Void, Never>?
    @ObservationIgnored private var reconnecting = false

    private static let other = "Other" // türü bilinmeyen parçalar; ekranda S.genre ile çevrilir

    init() {
        let prefs = Prefs()
        #if DEBUG
        // Arayüz denemeleri için: sahte sunucuda parola yazmadan oturum kurar. Yayın derlemesinde yoktur.
        let env = ProcessInfo.processInfo.environment
        if let token = env["OXITUNE_TEST_TOKEN"] {
            prefs.token = token
            prefs.userId = env["OXITUNE_TEST_USER"] ?? "u1"
            prefs.username = env["OXITUNE_TEST_NAME"] ?? "deneme"
            if let server = env["OXITUNE_TEST_SERVER"] { prefs.server = server }
        }
        #endif
        // Belirteç Anahtar Zinciri'nde uygulama silinse de kalabilir; sunucu adresi yoksa oturum da yoktur.
        if prefs.server.isEmpty { prefs.token = nil }
        S.language = prefs.language
        let api = Api(prefs: prefs)
        let offline = Offline(api: api, prefs: prefs)
        api.offline = offline
        self.prefs = prefs
        self.api = api
        self.offline = offline
        player = Player(api: api, prefs: prefs)
        outbox = Outbox(api: api, prefs: prefs)
        favorites = Set(prefs.favoriteIds)
        theme = prefs.theme
        streamQuality = prefs.streamQuality
        normalize = prefs.normalize
        username = prefs.username
        server = prefs.server
        quality = prefs.quality
        wifiOnly = prefs.wifiOnly
        ImageLoader.shared.authHeader = { [api] url in api.authHeader(for: url) }
        upload = Upload(api: api) { [weak self] in try? await self?.refresh() }
        // Çevrimdışıyken biten dinlemeler bağlantı gelince sunucuya işlenir.
        player.onUnreportedFinish = { [weak self] id in
            guard let self else { return }
            self.outbox.played(id)
            if !self.offline.isOffline { Task { await self.outbox.flush() } }
        }

        // Bağlantı kesilince ya da gelince beklemeden geçiş yap.
        Net.shared.onLost = { [weak self] in
            Task {
                try? await Task.sleep(for: .milliseconds(1500)) // Wi-Fi'dan mobil veriye geçişte kısa boşluk olur
                guard let self, !self.offline.hasNetwork() else { return }
                self.goOffline()
            }
        }
        Net.shared.onAvailable = { [weak self] in
            Task {
                try? await Task.sleep(for: .milliseconds(1000))
                guard let self, self.foreground else { return }
                await self.reconnect()
            }
        }

        Task {
            try? await Task.sleep(for: .milliseconds(600)) // açılış animasyonu görünsün
            if prefs.token == nil || prefs.userId.isBlank {
                session = .loggedOut
            } else {
                session = .loggedIn
                player.restore()
                loadHome()
            }
        }
        // Jellyfin kitaplığı değişince (klasöre müzik atılınca) ekranı yenile.
        Task {
            while true {
                try? await Task.sleep(for: .seconds(8))
                if !foreground || session != .loggedIn || !homeLoaded { continue }
                if self.offline.isOffline {
                    await reconnect()
                    continue
                }
                do {
                    try await refresh()
                    self.offline.startIfNeeded()
                } catch let e as ApiError {
                    if e.code == 0 { goOffline() } else { handle(e) }
                } catch {}
            }
        }
    }

    // MARK: - Çevrimdışı

    /// Sunucuya ulaşılamıyor: kitaplığın yerine inmiş olanları göster.
    private func goOffline() {
        if session != .loggedIn || offline.isOffline { return }
        offline.isOffline = true
        adderOpen = false
        homeError = nil
        playlists = offline.playlists()
        albums = offline.albums()
        showSongs(offline.songs())
        homeLoaded = true
        onQueryChange(query)
        guard let open = header, open.id == openId else { return }
        if let here = (playlists + albums + genres + artists + smartLists).first(where: { $0.id == open.id }) ?? offline.saved(open.id)?.list {
            openPlaylist(here)
        } else {
            openId = nil
        }
    }

    private func reconnect() async {
        if !offline.isOffline || reconnecting || !offline.hasNetwork() { return }
        reconnecting = true
        defer { reconnecting = false }
        if await api.reachable() { loadHome() }
    }

    // MARK: - İndirme

    private(set) var quality: Quality
    private(set) var wifiOnly: Bool

    func chooseQuality(_ value: Quality) {
        quality = value
        prefs.quality = value
    }

    func chooseWifiOnly(_ value: Bool) {
        wifiOnly = value
        prefs.wifiOnly = value
        offline.startIfNeeded()
    }

    func download(_ list: Playlist, _ content: [Track], _ quality: Quality) {
        chooseQuality(quality)
        offline.retry()
        offline.save(list, content, quality)
        offline.startIfNeeded()
    }

    func retryDownloads() {
        offline.retry()
        offline.startIfNeeded()
    }

    func removeDownload(_ list: Playlist) {
        offline.remove(list.id)
        refreshOfflineView()
    }

    func removeAllDownloads() {
        offline.removeAll()
        refreshOfflineView()
    }

    private func refreshOfflineView() {
        if !offline.isOffline { return }
        offline.isOffline = false
        goOffline()
    }

    /// İndirilen listelere sonradan eklenen şarkıları da indirir, çıkarılanları siler.
    private func syncDownloads() async throws {
        for saved in offline.lists {
            let found: Playlist?
            switch saved.list.kind {
            case .playlist: found = playlists.first { $0.id == saved.list.id }
            case .album: found = albums.first { $0.id == saved.list.id }
            case .genre: found = genres.first { $0.id == saved.list.id }
            case .artist: found = artists.first { $0.id == saved.list.id }
            case .smart: found = Smart(saved.list)?.playlist
            }
            guard let list = found else { continue }
            let content = list.isLocal ? localTracks(list) : try await api.tracks(list)
            // Boş yanıt büyük ihtimalle süren bir taramadır; indirilenleri silme.
            // Favoriler ise gerçekten boşaltılmış olabilir.
            let emptied = Smart(list) == .favorites && favorites.isEmpty && !songs.isEmpty
            if (!content.isEmpty || emptied) && offline.saved(list.id) != nil { offline.save(list, content, saved.quality) }
        }
        offline.startIfNeeded()
    }

    /// Favori değişince indirilmiş Favoriler listesi de hemen güncellenir.
    private func syncFavorites() async {
        let list = Smart.favorites.playlist
        guard offline.saved(list.id) != nil, let content = try? await api.tracks(list) else { return }
        // Yanıt beklenirken indirme kaldırılmış olabilir.
        guard let saved = offline.saved(list.id), !content.isEmpty || favorites.isEmpty else { return }
        offline.save(list, content, saved.quality)
        offline.startIfNeeded()
    }

    /// Türün ya da sanatçının parçaları: kitaplıktaki şarkılardan süzülür.
    private func localTracks(_ list: Playlist) -> [Track] {
        list.kind == .artist
            ? songs.filter { $0.artistNames.contains(list.title) }
            : songs.filter { $0.genre.ifBlank(Self.other) == list.title }
    }

    /// Aşağı çekip yenileme: kitaplığı sunucudan baştan okur.
    func refreshNow() async {
        if offline.isOffline {
            await reconnect()
            return
        }
        do {
            playlists = try await api.playlists()
            showSongs(try await api.allTracks())
            albums = try await api.albums()
            libraryLoadedAt = ProcessInfo.processInfo.systemUptime
            homeError = nil
            if let open = header, open.id == openId, open.kind == .smart { loadPlaylist(open) }
            try await syncDownloads()
        } catch let e as ApiError {
            if e.code == 0 { goOffline() } else if let message = handle(e) { toast(message) }
        } catch {}
    }

    /// Çalma listelerini, parça sayısı değiştiyse albümleri ve şarkıları da yeniler.
    private func refresh() async throws {
        await outbox.flush() // geçici hatayla kalanlar
        let latest = try await api.playlists()
        let changed = latest != playlists
        if changed {
            playlists = latest
            homeError = nil
            if let open = header, open.id == openId, open.kind == .playlist {
                if let now = latest.first(where: { $0.id == open.id }) { loadPlaylist(now) } else { openId = nil }
            }
        }
        // Süresi 0 olan parça, Jellyfin'in henüz etiketlerini okumadığı parçadır; tarama bitene kadar ara ara yenile.
        let now = ProcessInfo.processInfo.systemUptime
        let scanning = songs.contains { $0.duration == 0 } && now - libraryLoadedAt > 45
        let count = scanning ? 0 : try await api.trackCount()
        if scanning || count != songs.count {
            showSongs(try await api.allTracks())
            albums = try await api.albums()
            libraryLoadedAt = now
            if !query.isBlank { await runSearch(query) }
            try await syncDownloads()
        } else if changed {
            try await syncDownloads()
        }
    }

    // MARK: - Oturum

    func login(_ user: String, _ password: String, _ serverUrl: String) {
        if loginBusy { return }
        if user.isBlank || password.isEmpty {
            failLogin(S.enterCredentials)
            return
        }
        if serverUrl.isBlank {
            failLogin(S.enterServer)
            return
        }
        loginBusy = true
        loginError = nil
        Task {
            defer { loginBusy = false }
            do {
                prefs.server = normalizeServer(serverUrl)
                server = prefs.server
                api.forgetServer()
                prefs.token = nil
                let (token, userId, name) = try await api.login(user.trimmed, password)
                prefs.token = token
                prefs.userId = userId
                prefs.username = name
                username = name
                session = .loggedIn
                loadHome()
            } catch let e as ApiError {
                failLogin(e.message.isEmpty ? S.signInFailed : e.message)
            } catch {
                failLogin(S.signInFailed)
            }
        }
    }

    private func failLogin(_ message: String) {
        loginError = message
        loginErrorTick += 1
    }

    private func normalizeServer(_ input: String) -> String {
        var s = input.trimmed
        while s.hasSuffix("/") { s.removeLast() }
        if s.isEmpty { return "" }
        if s.hasPrefix("http://") || s.hasPrefix("https://") { return s }
        return "http://\(s)"
    }

    func logout() {
        // Belirteç silinmeden önce istek hazırlansın diye çıkış isteği hemen başlatılır.
        let api = api
        let header = api.authHeader()
        Task { await api.logoutQuietly(header) }
        clearSession()
    }

    private func clearSession() {
        player.clear()
        prefs.token = nil
        nowOpen = false
        openId = nil
        playlists = []
        albums = []
        songs = []
        genres = []
        artists = []
        favorites = []
        prefs.favoriteIds = []
        outbox.clear()
        lyrics = nil
        lyricsFor = nil
        settingsOpen = false
        upload.close()
        adderOpen = false
        tab = .playlists
        homeLoaded = false
        query = ""
        results = []
        offline.isOffline = false
        session = .loggedOut
    }

    /// 401 gelirse oturum düşmüştür; giriş ekranına dön.
    @discardableResult
    private func handle(_ e: ApiError) -> String? {
        if e.code == 401 {
            clearSession()
            return nil
        }
        return e.message
    }

    // MARK: - Kitaplık

    func loadHome() {
        Task {
            if !offline.hasNetwork() {
                goOffline()
                return
            }
            do {
                let latest = try await api.playlists()
                let wasOffline = offline.isOffline
                offline.isOffline = false
                playlists = latest
                homeLoaded = true
                homeError = nil
                // Çevrimdışıyken birikenler önce gönderilir ki gelen kitaplık onları içersin.
                await outbox.flush()
                showSongs(try await api.allTracks())
                albums = try await api.albums()
                libraryLoadedAt = ProcessInfo.processInfo.systemUptime
                if wasOffline {
                    onQueryChange(query)
                    if let open = header, open.id == openId {
                        openPlaylist((playlists + albums + genres).first { $0.id == open.id } ?? open)
                    }
                }
                try await syncDownloads()
                offline.fetchMissingLyrics()
            } catch let e as ApiError {
                if e.code == 0 { goOffline() } else { homeError = handle(e) }
            } catch {}
            homeLoaded = true
        }
    }

    /// Şarkıları gösterir ve türleri onlardan çıkarır: en kalabalık tür başta, belirsizler sonda.
    private func showSongs(_ list: [Track]) {
        songs = list
        var names: [String] = []
        var groups: [String: [Track]] = [:]
        for track in list {
            let name = track.genre.ifBlank(Self.other)
            if groups[name] == nil { names.append(name) }
            groups[name, default: []].append(track)
        }
        genres = names.map { name -> Playlist in
            let tracks = groups[name] ?? []
            var artists = Set<String>()
            var covers: [String] = []
            for t in tracks where covers.count < 4 && artists.insert(t.artist).inserted { covers.append(t.imageId) }
            return Playlist(
                id: "genre:\(name)",
                title: name,
                trackCount: tracks.count,
                duration: tracks.reduce(0) { $0 + $1.duration },
                kind: .genre,
                covers: covers
            )
        }.stableSorted({ ($0.title == Self.other ? 1 : 0, -$0.trackCount) }, by: { $0 < $1 })

        // Sanatçılar: birleşik yazılan adlar ("A, B") ayrı ayrı sayılır.
        var artistNames: [String] = []
        var byArtist: [String: [Track]] = [:]
        for track in list {
            for name in track.artistNames {
                if byArtist[name] == nil { artistNames.append(name) }
                byArtist[name, default: []].append(track)
            }
        }
        artists = artistNames.map { name -> Playlist in
            let tracks = byArtist[name] ?? []
            var albums = Set<String>()
            var covers: [String] = []
            for t in tracks where covers.count < 4 && albums.insert(t.imageId).inserted { covers.append(t.imageId) }
            return Playlist(
                id: "artist:\(name)",
                title: name,
                trackCount: tracks.count,
                duration: tracks.reduce(0) { $0 + $1.duration },
                kind: .artist,
                covers: covers
            )
        }.stableSorted({ fold($0.title) }, by: { $0 < $1 })

        // Çevrimdışıyken sunucudaki favori bilgisi gelmez; son bilinen korunur.
        if !offline.isOffline {
            favorites = Set(list.filter(\.favorite).map(\.id))
            prefs.favoriteIds = Array(favorites)
        }
    }

    // MARK: - Favoriler, sıra, tek şarkı indirme

    func isFavorite(_ track: Track?) -> Bool { track.map { favorites.contains($0.id) } ?? false }

    func toggleFavorite(_ track: Track) {
        let on = !favorites.contains(track.id)
        if offline.isOffline {
            // Telefonda hemen değişir; sunucuya bağlantı gelince gönderilir.
            if on { favorites.insert(track.id) } else { favorites.remove(track.id) }
            prefs.favoriteIds = Array(favorites)
            outbox.favorite(track.id, on)
            if let open = header, open.id == openId, Smart(open) == .favorites { loadPlaylist(open) }
            return toast(on ? S.favoriteAddedLater : S.favoriteRemovedLater)
        }
        // Önce ekranda değişir; sunucu reddederse geri alınır.
        if on { favorites.insert(track.id) } else { favorites.remove(track.id) }
        Task {
            do {
                try await api.setFavorite(track.id, on)
                prefs.favoriteIds = Array(favorites)
                toast(on ? S.favoriteAdded : S.favoriteRemoved)
                if let open = header, open.id == openId, Smart(open) == .favorites { loadPlaylist(open) }
                await syncFavorites()
            } catch let e as ApiError {
                if on { favorites.remove(track.id) } else { favorites.insert(track.id) }
                if let message = handle(e) { toast(message) }
            } catch {}
        }
    }

    func playNext(_ track: Track) {
        player.playNext(track)
        toast(S.willPlayNext)
    }

    func addToQueue(_ track: Track) {
        player.addToQueue(track)
        toast(S.addedToQueue)
    }

    func toggleSongDownload(_ track: Track) {
        let was = offline.isSingle(track.id)
        offline.retry()
        offline.toggleSingle(track, quality)
        offline.startIfNeeded()
        toast(was ? S.songDownloadRemoved : S.songDownloading)
        refreshOfflineView()
    }

    /// Parçanın (ilk) sanatçısının sayfasını açar.
    func openArtist(of track: Track) {
        guard let name = track.artistNames.first, let artist = artists.first(where: { $0.title == name }) else { return }
        nowOpen = false
        settingsOpen = false
        tab = .artists
        trail = []
        openPlaylist(artist)
    }

    // MARK: - Görünüm ve çalma ayarları

    func chooseTheme(_ value: Theme) {
        theme = value
        prefs.theme = value
    }

    func chooseStreamQuality(_ value: Quality) {
        streamQuality = value
        prefs.streamQuality = value
    }

    func chooseNormalize(_ value: Bool) {
        normalize = value
        prefs.normalize = value
        player.refreshVolume()
    }

    // MARK: - Şarkı sözleri

    /// Çalan şarkının sözlerini (daha önce alınmadıysa) sunucudan ister.
    func loadLyrics() {
        guard let track = player.current, lyricsFor != track.id else { return }
        lyricsFor = track.id
        lyrics = nil
        // İndirilmiş şarkının sözleri telefonda durur; çevrimdışıyken yalnızca onlar gösterilir.
        let saved = offline.lyrics(track.id)
        if offline.isOffline {
            lyrics = saved ?? []
            return
        }
        if let saved, !saved.isEmpty { lyrics = saved }
        Task {
            guard let lines = try? await api.lyrics(track.id) else {
                if lyricsFor == track.id, lyrics == nil { lyrics = saved ?? [] }
                return
            }
            offline.saveLyrics(track.id, lines)
            if lyricsFor == track.id { lyrics = lines }
        }
    }

    // MARK: - Güncelleme denetimi

    struct UpdateNotice: Identifiable {
        let id = UUID()
        var title: String
        var text: String
        var url: URL?
    }

    /// GitHub'daki son iOS sürümüne bakar. Uygulama kendini güncelleyemez; yalnızca haber verir.
    func checkForUpdate() {
        if checkingUpdate { return }
        checkingUpdate = true
        Task {
            defer { checkingUpdate = false }
            guard let latest = await Updates.latest() else {
                updateNotice = UpdateNotice(title: S.checkUpdates, text: S.updateFailed)
                return
            }
            if Updates.isNewer(latest.version, than: Build.version) {
                updateNotice = UpdateNotice(title: S.updateAvailable(latest.version), text: S.updateHow, url: latest.page)
            } else {
                updateNotice = UpdateNotice(title: S.upToDate, text: S.upToDateText(Build.version))
            }
        }
    }

    func chooseLanguage(_ language: Language) {
        prefs.language = language
        S.language = language
    }

    func openPlaylist(_ playlist: Playlist) {
        if openId == nil { trail = [] }
        header = playlist
        openId = playlist.id
        sort = prefs.sortOf(playlist.id)
        if playlist.isLocal {
            tracks = localTracks(playlist)
            return
        }
        tracks = nil
        loadPlaylist(playlist)
    }

    private func loadPlaylist(_ playlist: Playlist) {
        let id = playlist.id
        Task {
            do {
                let local = offline.isOffline || playlist.id == Offline.singlesId
                let list = local ? offlineTracks(playlist) : try await api.tracks(playlist)
                if openId == id {
                    var copy = playlist
                    copy.trackCount = list.count
                    copy.duration = list.reduce(0) { $0 + $1.duration }
                    header = copy
                    tracks = list
                }
            } catch let e as ApiError {
                if e.code == 0 {
                    goOffline()
                    return
                }
                handle(e)
                if openId == id {
                    if e.code == 404 { openId = nil } else if tracks == nil { tracks = [] }
                }
            } catch {}
        }
    }

    /// Sanatçı sayfasından albüm açar; geri dönünce yine sanatçı görünür.
    func openAlbum(_ album: Playlist) {
        let from = openId == nil ? nil : header
        openPlaylist(album)
        if let from { trail.append(from) }
    }

    /// Açık sanatçının albümleri; başkalarının albümünde yer aldıkları da sayılır.
    var artistAlbums: [Playlist] {
        guard let header, header.kind == .artist, let tracks else { return [] }
        let ids = Set(tracks.map(\.albumId))
        return albums.filter { ids.contains($0.id) || $0.artist == header.title }
    }

    func closePlaylist() {
        adderOpen = false
        if let previous = trail.popLast() {
            openPlaylist(previous)
            return
        }
        openId = nil
    }

    func chooseSort(_ value: Sort) {
        sort = value
        if let openId { prefs.saveSort(openId, value) }
    }

    /// Ekleme ekranında içine girilen türün ya da listenin parçaları.
    func tracksOf(_ playlist: Playlist) async -> [Track] {
        if playlist.isLocal { return localTracks(playlist) }
        do {
            return try await api.tracks(playlist)
        } catch let e as ApiError {
            if let message = handle(e) { toast(message) }
        } catch {}
        return []
    }

    /// Parçayı açık listeye ekler; zaten listedeyse bir şey yapmaz.
    func addToOpen(_ track: Track) {
        guard let list = header, list.id == openId, list.kind == .playlist, let current = tracks else { return }
        if adding.contains(track.id) || current.contains(where: { $0.id == track.id }) { return }
        adding.insert(track.id)
        // Art arda dokunuşlarda parçalar sırayla eklensin.
        let previous = addChain
        addChain = Task {
            await previous?.value
            do {
                try await api.addToPlaylist(list.id, track.id)
                let latest = try await api.tracks(list)
                if openId == list.id {
                    tracks = latest
                    var copy = header ?? list
                    copy.trackCount = latest.count
                    copy.duration = latest.reduce(0) { $0 + $1.duration }
                    header = copy
                }
            } catch let e as ApiError {
                if let message = handle(e) { toast(message) }
            } catch {}
            adding.remove(track.id)
        }
    }

    // MARK: - Çalma listesi düzenleme

    /// İşi yapar, listeleri yeniler ve sonucu kısa bir bildirimle söyler.
    private func edit(_ done: String, _ action: @escaping () async throws -> Void) {
        Task {
            do {
                try await action()
                toast(done)
                try await refresh()
            } catch let e as ApiError {
                if let message = handle(e) { toast(message) }
            } catch {}
        }
    }

    func toast(_ text: String) {
        guard !text.isEmpty else { return }
        toastText = text
        toastTask?.cancel()
        toastTask = Task {
            try? await Task.sleep(for: .seconds(2))
            if !Task.isCancelled { toastText = nil }
        }
    }

    func createPlaylist(_ name: String, _ track: Track?) {
        let clean = name.trimmed
        if clean.isEmpty { return }
        edit(S.created(clean)) { [api] in try await api.createPlaylist(clean, track?.id) }
    }

    func addToPlaylist(_ playlist: Playlist, _ track: Track) {
        Task {
            do {
                if try await api.tracks(playlist).contains(where: { $0.id == track.id }) {
                    toast(S.alreadyIn(playlist.title))
                } else {
                    edit(S.addedTo(playlist.title)) { [api] in try await api.addToPlaylist(playlist.id, track.id) }
                }
            } catch let e as ApiError {
                if let message = handle(e) { toast(message) }
            } catch {}
        }
    }

    /// Açık çalma listesinde satırları taşır (List.onMove ile aynı anlam). Önce ekranda değişir.
    func moveInPlaylist(_ playlist: Playlist, from source: IndexSet, to destination: Int) {
        guard var list = tracks, let from = source.first, openId == playlist.id, list.indices.contains(from) else { return }
        let moved = list[from]
        list.move(fromOffsets: source, toOffset: destination)
        guard let index = list.firstIndex(where: { $0.entryId == moved.entryId }), index != from, !moved.entryId.isEmpty else { return }
        tracks = list
        let previous = moveJob
        moveJob = Task {
            await previous?.value // art arda taşımalar sunucuya yapıldıkları sırayla gider
            do {
                try await api.movePlaylistItem(playlist.id, moved.entryId, to: index)
                // İndirilmişse telefondaki kopyanın sırası da değişsin.
                if let saved = offline.saved(playlist.id) { offline.save(saved.list, list, saved.quality) }
            } catch let e as ApiError {
                if let message = handle(e) { toast(message) }
                if openId == playlist.id { loadPlaylist(playlist) } // sunucudaki gerçek sıraya dön
            } catch {}
        }
    }

    /// Aramayla eşleşen listeler, albümler ve sanatçılar (telefondaki kitaplıktan süzülür).
    var foundLists: [Playlist] {
        if query.isBlank { return [] }
        let lists = playlists.filter { $0.id != Offline.singlesId && matches(query, $0.title) }
        let foundAlbums = albums.filter { matches(query, "\($0.title) \($0.artist)") }
        let foundArtists = artists.filter { matches(query, $0.title) }
        return Array(foundArtists.prefix(6)) + Array(foundAlbums.prefix(8)) + Array(lists.prefix(6))
    }

    func removeFromPlaylist(_ playlist: Playlist, _ track: Track) {
        edit(S.removed) { [self] in
            try await api.removeFromPlaylist(playlist.id, track.entryId)
            if openId == playlist.id { tracks = tracks?.filter { $0.entryId != track.entryId } }
        }
    }

    func renamePlaylist(_ playlist: Playlist, _ name: String) {
        let clean = name.trimmed
        if clean.isEmpty || clean == playlist.title { return }
        edit(S.renamed(clean)) { [self] in
            try await api.renamePlaylist(playlist.id, clean)
            if openId == playlist.id { header?.title = clean }
        }
    }

    /// Kapağı kare kırpıp küçülterek yükler.
    func setCover(_ playlist: Playlist, _ image: UIImage) {
        guard let jpeg = Self.coverData(image) else { return toast(S.coverFailed) }
        coverBusy = true
        Task {
            defer { coverBusy = false }
            do {
                try await api.setCover(playlist.id, jpeg: jpeg)
                toast(S.coverChanged)
                try await reloadCover(playlist)
            } catch let e as ApiError {
                if let message = handle(e) { toast(e.code == 403 ? S.coverNotAllowed : message) }
            } catch {}
        }
    }

    func removeCover(_ playlist: Playlist) {
        Task {
            do {
                try await api.removeCover(playlist.id)
                toast(S.coverRemoved)
                try await reloadCover(playlist)
            } catch let e as ApiError {
                if let message = handle(e) { toast(e.code == 403 ? S.coverNotAllowed : message) }
            } catch {}
        }
    }

    /// Kapak değişince sunucu yeni bir etiket verir; liste ve açık başlık onunla yenilenir.
    private func reloadCover(_ playlist: Playlist) async throws {
        playlists = try await api.playlists()
        if let now = playlists.first(where: { $0.id == playlist.id }), openId == playlist.id {
            header?.imageTag = now.imageTag
        }
    }

    private static func coverData(_ image: UIImage) -> Data? {
        let side = min(image.size.width, image.size.height)
        guard side > 0 else { return nil }
        let target = min(side * image.scale, 1000)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        let renderer = UIGraphicsImageRenderer(size: CGSize(width: target, height: target), format: format)
        let scale = target / side
        return renderer.jpegData(withCompressionQuality: 0.88) { _ in
            // Ortadan kare kırpılır.
            let width = image.size.width * scale
            let height = image.size.height * scale
            image.draw(in: CGRect(x: (target - width) / 2, y: (target - height) / 2, width: width, height: height))
        }
    }

    func deletePlaylist(_ playlist: Playlist) {
        edit(S.deleted(playlist.title)) { [self] in
            try await api.deletePlaylist(playlist)
            offline.remove(playlist.id)
            if openId == playlist.id { openId = nil }
        }
    }

    func onQueryChange(_ value: String) {
        query = value
        searchJob?.cancel()
        if value.isBlank {
            results = []
            return
        }
        searchJob = Task {
            try? await Task.sleep(for: .milliseconds(220))
            if Task.isCancelled { return }
            await runSearch(value)
        }
    }

    private func runSearch(_ value: String) async {
        if offline.isOffline {
            results = songs.filter { $0.matches(value) }
            return
        }
        do {
            let found = try await api.search(value.trimmed)
            if query == value { results = found }
        } catch let e as ApiError {
            handle(e)
        } catch {}
    }

    // MARK: - Çalar

    func play(_ list: [Track], _ index: Int, shuffleOn: Bool? = nil) {
        player.play(list, index, shuffleOn: shuffleOn)
    }
}

extension Api {
    /// Çıkışta sunucudaki oturumu kapatır; belirteç o sırada silinmiş olacağı için başlık dışarıdan verilir.
    func logoutQuietly(_ header: String) async {
        guard let url = URL(string: "\(base)/Sessions/Logout") else { return }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.httpBody = Data("{}".utf8)
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue(header, forHTTPHeaderField: "Authorization")
        _ = try? await session.data(for: request)
    }
}
