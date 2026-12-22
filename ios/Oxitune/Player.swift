import AVFoundation
import Foundation
import MediaPlayer
import Observation
import SwiftUI

enum RepeatMode { case off, all, one }

/// Çalar: sıra, karıştırma ve tekrar burada tutulur (ExoPlayer'ın kendi içinde yaptıkları).
/// Arka planda çalma, kilit ekranı ve kulaklık tuşu denetimleri de buradan yönetilir.
///
/// Kesintisiz geçiş için sıradaki parça önceden AVQueuePlayer'a eklenir; parça bitince sistem beklemeden ona geçer.
@MainActor
@Observable
final class Player {
    private(set) var current: Track?
    private(set) var isPlaying = false
    private(set) var position = 0.0 // saniye
    private(set) var duration = 0.0
    private(set) var shuffle = false
    private(set) var repeatMode = RepeatMode.off
    private(set) var artUrl: URL?
    /// Uyku zamanlayıcısı: bu saatte ya da (sleepAtEnd ise) parça bitince çalma durur.
    private(set) var sleepUntil: Date?
    private(set) var sleepAtEnd = false

    @ObservationIgnored private let api: Api
    @ObservationIgnored private let prefs: Prefs
    @ObservationIgnored private let av = AVQueuePlayer()
    private var queue: [Track] = []
    private var order: [Int] = [] // çalma sırası: konum → sıradaki parçanın dizini
    private var pos = 0
    @ObservationIgnored private var currentItem: AVPlayerItem?
    /// Önceden yüklenen sıradaki parça (kesintisiz geçiş için).
    @ObservationIgnored private var preloaded: (pos: Int, item: AVPlayerItem, url: URL)?
    /// Başladığı sunucuya bildirilememiş bir şarkı sonuna kadar çalınınca çağrılır. Jellyfin dinlemeyi
    /// başlangıçta sayar; başlangıcı bildirilmiş şarkı burada yeniden sayılmamalı.
    @ObservationIgnored var onUnreportedFinish: ((String) -> Void)?
    @ObservationIgnored private var startedOffline = false
    /// Çalan parça ya da çalma durumu değişince çağrılır (widget ve geçmiş için).
    @ObservationIgnored var onState: (() -> Void)?
    @ObservationIgnored private var reported: String? // sunucuya "çalıyor" diye bildirilen parça
    @ObservationIgnored private var lastReport = 0.0
    @ObservationIgnored private var lastSaved = 0.0
    @ObservationIgnored private var wantsPlay = false
    @ObservationIgnored private var ended = false
    @ObservationIgnored private var errors = 0
    @ObservationIgnored private var itemUrl: URL?
    @ObservationIgnored private var statusWatch: NSKeyValueObservation?
    @ObservationIgnored private var itemWatches: [NSObjectProtocol] = []
    @ObservationIgnored private var resumeAfterInterruption = false
    @ObservationIgnored private var artwork: (id: String, art: MPMediaItemArtwork)?
    @ObservationIgnored private var recovering = false

    init(api: Api, prefs: Prefs) {
        self.api = api
        self.prefs = prefs
        av.automaticallyWaitsToMinimizeStalling = true
        av.addPeriodicTimeObserver(forInterval: CMTime(seconds: 0.5, preferredTimescale: 600), queue: .main) { [weak self] time in
            MainActor.assumeIsolated { self?.tick(time) }
        }
        configureSession()
        configureRemoteCommands()
    }

    // MARK: Denetimler

    /// shuffleOn nil ise karıştırma ayarı olduğu gibi kalır.
    func play(_ list: [Track], _ index: Int, shuffleOn: Bool? = nil) {
        guard !list.isEmpty else { return }
        if let shuffleOn { shuffle = shuffleOn }
        queue = list
        makeOrder(startingAt: min(max(index, 0), list.count - 1))
        wantsPlay = true
        errors = 0
        load(at: 0)
        saveQueue()
    }

    // MARK: Sıra düzenleme

    /// Çalanın ardından gelecek parçalar, çalınacakları sırayla.
    var upNext: [Track] {
        guard pos + 1 < order.count else { return [] }
        return order[(pos + 1)...].map { queue[$0] }
    }

    /// Parçayı çalanın hemen ardına koyar.
    func playNext(_ track: Track) {
        guard current != nil else { return play([track], 0) }
        queue.append(track)
        order.insert(queue.count - 1, at: min(pos + 1, order.count))
        queueChanged()
    }

    func addToQueue(_ track: Track) {
        guard current != nil else { return play([track], 0) }
        queue.append(track)
        order.append(queue.count - 1)
        queueChanged()
    }

    func removeUpNext(at offsets: IndexSet) {
        for offset in offsets.sorted(by: >) where order.indices.contains(pos + 1 + offset) {
            order.remove(at: pos + 1 + offset)
        }
        queueChanged()
    }

    func moveUpNext(from source: IndexSet, to destination: Int) {
        guard pos + 1 <= order.count else { return }
        var rest = Array(order[(pos + 1)...])
        rest.move(fromOffsets: source, toOffset: destination)
        order = Array(order[...pos]) + rest
        queueChanged()
    }

    /// Sıradaki parçalardan birine atlar.
    func jumpToUpNext(_ offset: Int) {
        guard order.indices.contains(pos + 1 + offset) else { return }
        pos += 1 + offset
        wantsPlay = true
        load(at: 0)
        saveQueue()
    }

    private func queueChanged() {
        preloadNext()
        saveQueue()
    }

    // MARK: Uyku zamanlayıcısı

    /// minutes nil ise kapatır.
    func setSleep(minutes: Int?) {
        sleepAtEnd = false
        sleepUntil = minutes.map { Date().addingTimeInterval(Double($0) * 60) }
    }

    func setSleepAtEnd() {
        sleepUntil = nil
        sleepAtEnd = true
    }

    private func sleepNow() {
        sleepUntil = nil
        sleepAtEnd = false
        wantsPlay = false
        av.pause()
        sync()
    }

    func togglePlay() {
        guard current != nil else { return }
        if isPlaying {
            wantsPlay = false
            av.pause()
            sync()
            report(.progress)
            savePoint()
        } else {
            wantsPlay = true
            if ended {
                pos = 0
                load(at: 0)
            } else if currentItem == nil || currentItem?.status == .failed {
                load(at: position)
            } else {
                activateSession()
                av.play()
                sync()
                report(.progress)
            }
        }
    }

    /// Son parçada başa döner.
    func next() {
        guard current != nil else { return }
        if let n = nextPos() { pos = n } else { pos = 0 }
        wantsPlay = true
        load(at: 0)
    }

    /// 3 sn'den sonra başa sarar, öncesinde önceki parçaya geçer.
    func previous() {
        guard current != nil else { return }
        if position > 3 || previousPos() == nil {
            seek(to: 0)
        } else if let p = previousPos() {
            pos = p
            load(at: 0)
        }
    }

    func seek(to seconds: Double) {
        position = seconds
        if ended {
            ended = false
            sync()
        }
        guard currentItem != nil else {
            savePoint()
            return
        }
        av.seek(to: CMTime(seconds: seconds, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] _ in
            Task { @MainActor in
                self?.publishNowPlaying()
                self?.report(.progress)
            }
        }
    }

    func toggleShuffle() {
        shuffle.toggle()
        guard !queue.isEmpty else { return }
        if shuffle {
            // Çalan yerinde kalır, ardından gelenler karışır.
            order = Array(order[...pos]) + order[(pos + 1)...].shuffled()
        } else {
            makeOrder(startingAt: order[pos])
        }
        queueChanged()
    }

    func cycleRepeat() {
        switch repeatMode {
        case .off: repeatMode = .all
        case .all: repeatMode = .one
        case .one: repeatMode = .off
        }
        preloadNext()
    }

    /// Çalmayı durdurur ve sırayı boşaltır (oturum kapanınca).
    func clear() {
        reportStopped()
        wantsPlay = false
        av.pause()
        unwatch()
        av.removeAllItems()
        currentItem = nil
        preloaded = nil
        sleepUntil = nil
        sleepAtEnd = false
        prefs.resumeQueue = nil
        prefs.resumePoint = [:]
        queue = []
        order = []
        pos = 0
        current = nil
        artUrl = nil
        position = 0
        duration = 0
        ended = false
        sync()
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
    }

    // MARK: Sıra

    private func makeOrder(startingAt index: Int) {
        if shuffle {
            order = [index] + queue.indices.filter { $0 != index }.shuffled()
            pos = 0
        } else {
            order = Array(queue.indices)
            pos = index
        }
    }

    /// "Tekrar: tek" kipinde elle geçişler tekrar kapalıymış gibi davranır.
    private func nextPos() -> Int? {
        if pos + 1 < order.count { return pos + 1 }
        return repeatMode == .all && !order.isEmpty ? 0 : nil
    }

    private func previousPos() -> Int? {
        if pos > 0 { return pos - 1 }
        return repeatMode == .all && !order.isEmpty ? order.count - 1 : nil
    }

    // MARK: Parça yükleme

    /// İnmiş parça telefondan, diğerleri sunucudan çalınır.
    private func trackUrl(_ id: String) -> URL? { api.offline.fileUrl(id) ?? api.streamUrl(id) }

    private func makeItem(_ url: URL) -> AVPlayerItem {
        let asset: AVURLAsset
        if url.isFileURL {
            asset = AVURLAsset(url: url)
        } else {
            // Akış isteği de Jellyfin kimliğiyle yapılır.
            asset = AVURLAsset(url: url, options: ["AVURLAssetHTTPHeaderFieldsKey": ["Authorization": api.authHeader(), "User-Agent": "Oxitune-iOS"]])
        }
        return AVPlayerItem(asset: asset)
    }

    private func load(at seconds: Double) {
        guard order.indices.contains(pos) else { return }
        let track = queue[order[pos]]
        if reported != track.id { reportStopped() }
        current = track
        artUrl = api.coverUrl(track.imageId)
        ended = false
        position = seconds
        duration = track.duration
        unwatch()
        av.removeAllItems()
        currentItem = nil
        preloaded = nil
        guard let url = trackUrl(track.id) else {
            sync()
            failed()
            return
        }
        itemUrl = url
        let item = makeItem(url)
        currentItem = item
        watch(item)
        av.insert(item, after: nil)
        applyVolume(track)
        if seconds > 0 { av.seek(to: CMTime(seconds: seconds, preferredTimescale: 600)) }
        if wantsPlay {
            activateSession()
            av.play()
        }
        sync()
        loadArtwork(for: track)
        preloadNext()
        if wantsPlay { report(.start) }
        savePoint()
    }

    /// Sıradaki parçayı önceden kuyruğa ekler; sıra değişince yeniden çağrılır.
    private func preloadNext() {
        if let old = preloaded {
            av.remove(old.item)
            preloaded = nil
        }
        guard let now = currentItem, repeatMode != .one, let n = nextPos(), n != pos || order.count == 1 else { return }
        guard let url = trackUrl(queue[order[n]].id) else { return }
        let item = makeItem(url)
        guard av.canInsert(item, after: now) else { return }
        av.insert(item, after: now)
        preloaded = (n, item, url)
    }

    /// Önceden yüklenen parça çalmaya başladı: yeniden yüklemeden onu "çalan" yap.
    private func adopt(_ next: (pos: Int, item: AVPlayerItem, url: URL)) {
        reportStopped(finished: true)
        preloaded = nil
        pos = next.pos
        let track = queue[order[pos]]
        current = track
        artUrl = api.coverUrl(track.imageId)
        position = 0
        duration = track.duration
        itemUrl = next.url
        unwatch()
        currentItem = next.item
        watch(next.item)
        applyVolume(track)
        sync()
        loadArtwork(for: track)
        preloadNext()
        if wantsPlay { report(.start) }
        savePoint()
    }

    /// Ses dengeleme: sunucunun ölçtüğü kazanca göre sesi kısar (yükseltme yapılmaz, bozulmasın diye).
    private func applyVolume(_ track: Track) {
        let gain = prefs.normalize ? min(track.gain, 0) : 0
        av.volume = Float(pow(10, max(gain, -24) / 20))
    }

    func refreshVolume() {
        if let current { applyVolume(current) }
    }

    private func watch(_ item: AVPlayerItem) {
        statusWatch = item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
            guard item.status == .failed else { return }
            Task { @MainActor in
                guard let self, self.currentItem === item else { return }
                self.failed()
            }
        }
        let center = NotificationCenter.default
        itemWatches = [
            center.addObserver(forName: .AVPlayerItemDidPlayToEndTime, object: item, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.finished() }
            },
            center.addObserver(forName: .AVPlayerItemFailedToPlayToEndTime, object: item, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.failed() }
            },
            center.addObserver(forName: .AVPlayerItemPlaybackStalled, object: item, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.stalled() }
            },
        ]
    }

    private func unwatch() {
        statusWatch?.invalidate()
        statusWatch = nil
        itemWatches.forEach(NotificationCenter.default.removeObserver)
        itemWatches = []
    }

    private func tick(_ time: CMTime) {
        guard current != nil, !ended else { return }
        // Geçiş anında sistem hâlâ biten parçanın süresini verebilir; yalnızca "çalan" parçanınki alınır.
        guard av.currentItem === currentItem else { return }
        if av.timeControlStatus == .playing {
            errors = 0
            let seconds = time.seconds
            if seconds.isFinite { position = max(0, seconds) }
        }
        if let length = currentItem?.duration.seconds, length.isFinite, length > 0, abs(length - duration) > 0.5 {
            duration = length
            publishNowPlaying()
        }
        if let until = sleepUntil, Date() >= until { sleepNow() }
        let now = ProcessInfo.processInfo.systemUptime
        if isPlaying, now - lastReport > 10 { report(.progress) }
        if isPlaying, now - lastSaved > 5 { savePoint() }
    }

    /// Parça bitti: tekrar kipine göre sürdür.
    private func finished() {
        if sleepAtEnd {
            sleepNow()
        }
        if repeatMode == .one {
            reportStopped(finished: true)
            load(at: 0)
        } else if let next = preloaded, av.items().contains(where: { $0 === next.item }) {
            adopt(next)
        } else if let n = nextPos() {
            reportStopped(finished: true)
            pos = n
            load(at: 0)
        } else {
            reportStopped(finished: true)
            ended = true
            sync()
            savePoint()
        }
    }

    // MARK: Dinleme bildirimi

    private func report(_ event: Api.PlaybackEvent) {
        guard let track = current else { return }
        // Duraklatıp sürdürmek yeni bir dinleme değildir; ilk başlangıcın durumu geçerli kalır.
        let begins = event == .start && reported != track.id
        if begins { startedOffline = api.offline.isOffline }
        if event == .start { reported = track.id }
        guard reported == track.id else { return }
        lastReport = ProcessInfo.processInfo.systemUptime
        let (api, id, at, paused) = (api, track.id, position, !isPlaying)
        Task {
            let sent = await api.report(event, trackId: id, position: at, paused: paused)
            // Bağlantı yeni kopmuş ve henüz fark edilmemişse başlangıç yine de ulaşmamıştır.
            if begins && !sent && reported == id { startedOffline = true }
        }
    }

    /// finished: parça sonuna kadar çalındı (sunucu "dinlendi" saysın diye konum sona çekilir).
    private func reportStopped(finished: Bool = false) {
        guard let id = reported else { return }
        reported = nil
        if finished && startedOffline { onUnreportedFinish?(id) }
        let (api, at) = (api, finished ? max(duration, position) : position)
        Task { await api.report(.stopped, trackId: id, position: at, paused: true) }
    }

    // MARK: Kaldığı yerden devam

    private static let resumeLimit = 600

    /// Sırayı (çalınacağı düzende) saklar. Çok uzun sıralarda çalanın çevresi tutulur.
    private func saveQueue() {
        guard !order.isEmpty else { return }
        let from = max(0, pos - 50)
        let to = min(order.count, from + Self.resumeLimit)
        let list = order[from..<to].map { queue[$0] }
        let json: Json = [
            "shuffle": shuffle,
            "repeat": repeatMode == .off ? 0 : (repeatMode == .all ? 1 : 2),
            "offset": from,
            "tracks": list.map { t -> Json in
                ["id": t.id, "title": t.title, "artist": t.artist, "album": t.album, "albumId": t.albumId,
                 "imageId": t.imageId, "genre": t.genre, "duration": t.duration, "gain": t.gain]
            },
        ]
        prefs.resumeQueue = try? JSONSerialization.data(withJSONObject: json)
        savePoint()
    }

    private func savePoint() {
        lastSaved = ProcessInfo.processInfo.systemUptime
        guard current != nil else { return }
        prefs.resumePoint = ["pos": Double(pos), "position": ended ? 0 : position]
    }

    /// Uygulama açılınca son sırayı ve konumu geri getirir; çalmaya kendiliğinden başlamaz.
    func restore() {
        guard current == nil, let data = prefs.resumeQueue,
              let json = try? JSONSerialization.jsonObject(with: data) as? Json else { return }
        let list = json.list("tracks").map { o in
            Track(id: o.str("id"), title: o.str("title"), artist: o.str("artist"), album: o.str("album"),
                  imageId: o.str("imageId"), duration: o.num("duration"), genre: realGenre(o.str("genre")), albumId: o.str("albumId"),
                  gain: o.num("gain"))
        }
        let point = prefs.resumePoint
        let index = Int(point["pos"] ?? 0) - json.int("offset")
        guard !list.isEmpty, list.indices.contains(index) else { return }
        queue = list
        order = Array(list.indices)
        pos = index
        shuffle = json.bool("shuffle")
        repeatMode = [RepeatMode.off, .all, .one][min(max(json.int("repeat"), 0), 2)]
        let track = list[index]
        current = track
        artUrl = api.coverUrl(track.imageId)
        duration = track.duration
        position = min(max(point["position"] ?? 0, 0), max(track.duration - 1, 0))
        wantsPlay = false
        ended = false
        sync()
        loadArtwork(for: track)
        saveQueue() // sıra kırpılmış olabilir; konumlar yeni sıraya göre yazılsın
    }

    /// Adres değiştiyse (evden çıkınca, parça inince ya da indirme silinince) yenisiyle aynı yerden sürdürür.
    /// Değişmediyse çalınamayan parçada takılmaz: sıradakine geçer. Hiçbiri çalmıyorsa durur.
    private func failed() {
        guard !recovering else { return }
        recovering = true
        Task {
            defer { recovering = false }
            await api.resolveServer()
            guard let track = current else { return }
            if let fresh = trackUrl(track.id), fresh != itemUrl {
                wantsPlay = true
                load(at: position)
                return
            }
            errors += 1
            if errors > queue.count {
                wantsPlay = false
                sync()
                return
            }
            if let n = nextPos() {
                pos = n
                wantsPlay = true
                load(at: 0)
            } else {
                wantsPlay = false
                sync()
            }
        }
    }

    /// Akış takıldı: sunucu adresi değiştiyse (evden çıkınca) yeni adresle aynı yerden sürdür.
    private func stalled() {
        guard !recovering else { return }
        recovering = true
        Task {
            defer { recovering = false }
            await api.resolveServer()
            guard let track = current, let fresh = trackUrl(track.id), fresh != itemUrl else { return }
            load(at: position)
        }
    }

    private func sync() {
        isPlaying = wantsPlay && current != nil && !ended
        publishNowPlaying()
        onState?()
    }

    // MARK: Ses oturumu

    private func configureSession() {
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback, mode: .default)
        let center = NotificationCenter.default
        // Arama gelince duraklat, bitince kaldığı yerden sürdür.
        center.addObserver(forName: AVAudioSession.interruptionNotification, object: session, queue: .main) { [weak self] note in
            let info = note.userInfo
            let type = (info?[AVAudioSessionInterruptionTypeKey] as? UInt).flatMap(AVAudioSession.InterruptionType.init)
            let options = AVAudioSession.InterruptionOptions(rawValue: info?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0)
            MainActor.assumeIsolated {
                guard let self else { return }
                if type == .began {
                    self.resumeAfterInterruption = self.isPlaying
                    self.wantsPlay = false
                    self.av.pause()
                    self.sync()
                } else if type == .ended, self.resumeAfterInterruption, options.contains(.shouldResume) {
                    self.resumeAfterInterruption = false
                    self.togglePlay()
                }
            }
        }
        // Kulaklık çıkınca duraklat.
        center.addObserver(forName: AVAudioSession.routeChangeNotification, object: session, queue: .main) { [weak self] note in
            let raw = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
            guard raw.flatMap(AVAudioSession.RouteChangeReason.init) == .oldDeviceUnavailable else { return }
            MainActor.assumeIsolated {
                guard let self, self.isPlaying else { return }
                self.wantsPlay = false
                self.av.pause()
                self.sync()
            }
        }
    }

    private func activateSession() {
        try? AVAudioSession.sharedInstance().setActive(true)
    }

    // MARK: Kilit ekranı

    private func configureRemoteCommands() {
        let center = MPRemoteCommandCenter.shared()
        center.playCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.current != nil else { return .noActionableNowPlayingItem }
                if !self.isPlaying { self.togglePlay() }
                return .success
            }
        }
        center.pauseCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.current != nil else { return .noActionableNowPlayingItem }
                if self.isPlaying { self.togglePlay() }
                return .success
            }
        }
        center.togglePlayPauseCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.current != nil else { return .noActionableNowPlayingItem }
                self.togglePlay()
                return .success
            }
        }
        center.nextTrackCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.current != nil else { return .noActionableNowPlayingItem }
                self.next()
                return .success
            }
        }
        center.previousTrackCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.current != nil else { return .noActionableNowPlayingItem }
                self.previous()
                return .success
            }
        }
        center.changePlaybackPositionCommand.addTarget { [weak self] event in
            let seconds = (event as? MPChangePlaybackPositionCommandEvent)?.positionTime
            return MainActor.assumeIsolated {
                guard let self, self.current != nil, let seconds else { return .commandFailed }
                self.seek(to: seconds)
                return .success
            }
        }
    }

    private func publishNowPlaying() {
        guard let track = current else { return }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: track.title,
            MPMediaItemPropertyArtist: track.artist,
            MPMediaItemPropertyAlbumTitle: track.album,
            MPMediaItemPropertyPlaybackDuration: duration,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: position,
            MPNowPlayingInfoPropertyPlaybackRate: isPlaying ? 1.0 : 0.0,
        ]
        if let artwork, artwork.id == track.imageId { info[MPMediaItemPropertyArtwork] = artwork.art }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }

    /// Sistem bu kapanışı ana iş parçacığı dışında çağırır; bu yüzden ana aktöre bağlı olmamalı.
    private nonisolated static func makeArtwork(_ image: UIImage) -> MPMediaItemArtwork {
        MPMediaItemArtwork(boundsSize: image.size) { _ in image }
    }

    private func loadArtwork(for track: Track) {
        guard artwork?.id != track.imageId, let url = artUrl else { return }
        Task {
            guard let image = await ImageLoader.shared.image(url), current?.imageId == track.imageId else { return }
            artwork = (track.imageId, Self.makeArtwork(image))
            publishNowPlaying()
        }
    }
}
