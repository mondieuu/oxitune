import AVFoundation
import Foundation
import MediaPlayer
import Observation

enum RepeatMode { case off, all, one }

/// Çalar: sıra, karıştırma ve tekrar burada tutulur (ExoPlayer'ın kendi içinde yaptıkları).
/// Arka planda çalma, kilit ekranı ve kulaklık tuşu denetimleri de buradan yönetilir.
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

    @ObservationIgnored private let api: Api
    @ObservationIgnored private let av = AVPlayer()
    @ObservationIgnored private var queue: [Track] = []
    @ObservationIgnored private var order: [Int] = [] // çalma sırası: konum → sıradaki parçanın dizini
    @ObservationIgnored private var pos = 0
    @ObservationIgnored private var wantsPlay = false
    @ObservationIgnored private var ended = false
    @ObservationIgnored private var errors = 0
    @ObservationIgnored private var itemUrl: URL?
    @ObservationIgnored private var statusWatch: NSKeyValueObservation?
    @ObservationIgnored private var itemWatches: [NSObjectProtocol] = []
    @ObservationIgnored private var resumeAfterInterruption = false
    @ObservationIgnored private var artwork: (id: String, art: MPMediaItemArtwork)?
    @ObservationIgnored private var recovering = false

    init(api: Api) {
        self.api = api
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
    }

    func togglePlay() {
        guard current != nil else { return }
        if isPlaying {
            wantsPlay = false
            av.pause()
            sync()
        } else {
            wantsPlay = true
            if ended {
                move(toQueueIndex: 0)
                load(at: 0)
            } else if av.currentItem == nil || av.currentItem?.status == .failed {
                load(at: position)
            } else {
                activateSession()
                av.play()
                sync()
            }
        }
    }

    /// Son parçada başa döner.
    func next() {
        guard current != nil else { return }
        if let n = nextPos() { pos = n } else { move(toQueueIndex: 0) }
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
        av.seek(to: CMTime(seconds: seconds, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] _ in
            Task { @MainActor in self?.publishNowPlaying() }
        }
    }

    func toggleShuffle() {
        shuffle.toggle()
        guard !queue.isEmpty else { return }
        makeOrder(startingAt: order[pos])
    }

    func cycleRepeat() {
        switch repeatMode {
        case .off: repeatMode = .all
        case .all: repeatMode = .one
        case .one: repeatMode = .off
        }
    }

    /// Çalmayı durdurur ve sırayı boşaltır (oturum kapanınca).
    func clear() {
        wantsPlay = false
        av.pause()
        unwatch()
        av.replaceCurrentItem(with: nil)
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

    private func move(toQueueIndex index: Int) {
        pos = order.firstIndex(of: index) ?? 0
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

    private func load(at seconds: Double) {
        guard order.indices.contains(pos) else { return }
        let track = queue[order[pos]]
        current = track
        artUrl = api.coverUrl(track.imageId)
        ended = false
        position = seconds
        duration = track.duration
        unwatch()
        guard let url = trackUrl(track.id) else {
            sync()
            failed()
            return
        }
        itemUrl = url
        let asset: AVURLAsset
        if url.isFileURL {
            asset = AVURLAsset(url: url)
        } else {
            // Akış isteği de Jellyfin kimliğiyle yapılır.
            asset = AVURLAsset(url: url, options: ["AVURLAssetHTTPHeaderFieldsKey": ["Authorization": api.authHeader(), "User-Agent": "Oxitune-iOS"]])
        }
        let item = AVPlayerItem(asset: asset)
        watch(item)
        av.replaceCurrentItem(with: item)
        if seconds > 0 { av.seek(to: CMTime(seconds: seconds, preferredTimescale: 600)) }
        if wantsPlay {
            activateSession()
            av.play()
        }
        sync()
        loadArtwork(for: track)
    }

    private func watch(_ item: AVPlayerItem) {
        statusWatch = item.observe(\.status) { [weak self] item, _ in
            guard item.status == .failed else { return }
            Task { @MainActor in
                guard let self, self.av.currentItem === item else { return }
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
        if av.timeControlStatus == .playing {
            errors = 0
            let seconds = time.seconds
            if seconds.isFinite { position = max(0, seconds) }
        }
        if let length = av.currentItem?.duration.seconds, length.isFinite, length > 0, abs(length - duration) > 0.5 {
            duration = length
            publishNowPlaying()
        }
    }

    /// Parça bitti: tekrar kipine göre sürdür.
    private func finished() {
        if repeatMode == .one {
            av.seek(to: .zero)
            position = 0
            if wantsPlay { av.play() }
            publishNowPlaying()
        } else if let n = nextPos() {
            pos = n
            load(at: 0)
        } else {
            ended = true
            sync()
        }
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
