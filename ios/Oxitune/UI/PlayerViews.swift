import SwiftUI

// MARK: - Mini çalar

struct MiniPlayer: View {
    @Environment(AppModel.self) private var vm

    var body: some View {
        let player = vm.player
        let progress = player.duration > 0 ? min(max(player.position / player.duration, 0), 1) : 0
        HStack(spacing: 0) {
            Artwork(url: player.artUrl, seed: player.current?.album ?? "", corner: 8).frame(width: 44, height: 44)
            Spacer().frame(width: 12)
            VStack(alignment: .leading, spacing: 1) {
                Text(player.current?.title ?? "").font(.oxi(15, weight: .medium)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                Text(player.current?.artist ?? "").font(.oxi(13)).foregroundStyle(Palette.textSecondary).lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            IconControl(icon: player.isPlaying ? "pause.fill" : "play.fill", label: S.playPause, box: 44, size: 22) { player.togglePlay() }
            IconControl(icon: "forward.fill", label: S.next, box: 44, size: 20) { player.next() }
        }
        .padding(.horizontal, 8)
        .frame(height: 64)
        .background(Palette.elevated2.opacity(0.97))
        .overlay(alignment: .bottom) {
            // Alt kenarda ince ilerleme çizgisi
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Palette.fill
                    Palette.accent.frame(width: geo.size.width * progress)
                }
            }
            .frame(height: 2)
        }
        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
        .shadow(color: .black.opacity(0.35), radius: 18, y: 6)
        .contentShape(Rectangle())
        .onTapGesture { vm.nowOpen = true }
        .frame(maxWidth: 720)
        .padding(8)
    }
}

private struct IconControl: View {
    let icon: String
    let label: String
    let box: CGFloat
    let size: CGFloat
    var tint = Palette.textPrimary
    let onClick: () -> Void

    var body: some View {
        Button {
            Haptic.tap()
            onClick()
        } label: {
            Image(systemName: icon).font(.oxi(size)).foregroundStyle(tint)
                .frame(width: box, height: box)
                .contentShape(Rectangle())
        }
        .buttonStyle(Bounce(scale: 0.84))
        .accessibilityLabel(label)
    }
}

// MARK: - Şimdi çalıyor

struct NowPlaying: View {
    @Environment(AppModel.self) private var vm
    @State private var drag: CGFloat = 0
    @State private var seeking: Double?
    @State private var showLyrics = false
    @State private var showQueue = false
    @State private var showSleep = false
    @State private var sharing: LyricsShare?
    @State private var menuTrack: Track?
    @State private var createFor: Track?
    @State private var creating = false

    var body: some View {
        let player = vm.player
        let album = player.current?.album ?? ""
        let hue = hueOf(album)
        let duration = max(player.duration, 0.001)
        let position = seeking ?? min(max(player.position, 0), duration)

        GeometryReader { geo in
            VStack(alignment: .leading, spacing: 0) {
                // Tutamaç
                Button { vm.nowOpen = false } label: {
                    Capsule().fill(.white.opacity(0.35)).frame(width: 36, height: 5)
                        .frame(width: 80, height: 30)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(S.close)
                .frame(maxWidth: .infinity)

                if showLyrics {
                    LyricsView(lines: vm.lyrics, position: position) { player.seek(to: $0) }
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .padding(.vertical, 12)
                        .overlay(alignment: .topTrailing) {
                            if vm.lyrics?.isEmpty == false {
                                IconControl(icon: "square.and.arrow.up", label: S.shareLyrics, box: 44, size: 18, tint: Palette.textSecondary) {
                                    if let track = player.current, let lines = vm.lyrics { sharing = LyricsShare(track: track, cover: player.artUrl, lines: lines) }
                                }
                            }
                        }
                        .transition(.opacity)
                } else {
                    // Duraklatılınca kapak küçülür, çalınca yaylanarak büyür.
                    Artwork(url: player.artUrl, seed: album, corner: 14)
                        .frame(maxWidth: 400)
                        .scaleEffect(player.isPlaying ? 1 : 0.82)
                        .shadow(color: .black.opacity(0.45), radius: player.isPlaying ? 24 : 12, y: 12)
                        .animation(.spring(response: 0.55, dampingFraction: 0.72), value: player.isPlaying)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .padding(.vertical, 16)
                        .transition(.opacity)
                }

                HStack(spacing: 8) {
                    VStack(alignment: .leading, spacing: 0) {
                        Text(player.current?.title ?? "").font(.oxi(22, weight: .bold)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                        Button {
                            if let track = player.current { vm.openArtist(of: track) }
                        } label: {
                            Text(player.current?.artist ?? "").font(.oxi(19)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                        }
                        .buttonStyle(.plain)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    let liked = vm.isFavorite(player.current)
                    IconControl(icon: liked ? "heart.fill" : "heart", label: liked ? S.unfavorite : S.favorite, box: 44, size: 22,
                                tint: liked ? Palette.accent : Palette.textSecondary) {
                        if let track = player.current { vm.toggleFavorite(track) }
                    }
                    IconControl(icon: "ellipsis", label: S.options, box: 44, size: 20, tint: Palette.textSecondary) { menuTrack = player.current }
                }
                Spacer().frame(height: 10)

                Slider(
                    value: Binding(get: { position }, set: { seeking = $0 }),
                    in: 0...duration
                ) { editing in
                    if !editing, let target = seeking {
                        player.seek(to: target)
                        seeking = nil
                    }
                }
                .tint(.white.opacity(0.9))
                HStack {
                    Text(formatTime(position))
                    Spacer()
                    Text("-" + formatTime(duration - position))
                }
                .font(.oxi(12))
                .monospacedDigit()
                .foregroundStyle(Palette.textSecondary)

                HStack {
                    IconControl(icon: "backward.fill", label: S.previous, box: 64, size: 30) { player.previous() }
                    Spacer()
                    IconControl(icon: player.isPlaying ? "pause.fill" : "play.fill", label: S.playPause, box: 72, size: 44) { player.togglePlay() }
                    Spacer()
                    IconControl(icon: "forward.fill", label: S.next, box: 64, size: 30) { player.next() }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 10)

                VolumeBar().padding(.bottom, 8)

                HStack {
                    ModeButton(icon: "shuffle", label: S.shuffle, active: player.shuffle) { player.toggleShuffle() }
                    Spacer()
                    ModeButton(icon: "quote.bubble", label: S.lyrics, active: showLyrics) {
                        withAnimation(.easeInOut(duration: 0.2)) { showLyrics.toggle() }
                        if showLyrics { vm.loadLyrics() }
                    }
                    Spacer()
                    ModeButton(icon: "list.bullet", label: S.upNext, active: false) { showQueue = true }
                    Spacer()
                    ModeButton(icon: "moon.zzz", label: S.sleepTimer, active: player.sleepUntil != nil || player.sleepAtEnd) { showSleep = true }
                    Spacer()
                    RoutePicker().frame(width: 44, height: 44).accessibilityLabel(S.output)
                    Spacer()
                    ModeButton(icon: player.repeatMode == .one ? "repeat.1" : "repeat", label: S.repeat, active: player.repeatMode != .off) {
                        player.cycleRepeat()
                    }
                }
            }
            .padding(.horizontal, 28)
            .padding(.bottom, 24)
            .frame(maxWidth: 480)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background {
                ZStack {
                    Palette.elevated
                    LinearGradient(
                        colors: [.hsl(hue, 0.6, 0.30, alpha: 0.75), .hsl((hue + 40).truncatingRemainder(dividingBy: 360), 0.5, 0.16, alpha: 0.55)],
                        startPoint: .top, endPoint: .bottom
                    )
                }
                .ignoresSafeArea()
            }
            .offset(y: drag)
            .onChange(of: vm.currentId) { _, _ in
                if showLyrics { vm.loadLyrics() }
            }
            .sheet(isPresented: $showQueue) { QueueSheet() }
            // Açıldığı andaki şarkıya bağlıdır; pencere açıkken sıradaki şarkıya geçilse de değişmez.
            .sheet(item: $menuTrack) { track in
                TrackMenu(track: track) {
                    menuTrack = nil
                } onCreate: {
                    menuTrack = nil
                    createFor = track
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { creating = true }
                }
            }
            .sheet(item: $sharing) { LyricsShareSheet(track: $0.track, cover: $0.cover, lines: $0.lines) }
            .nameDialog(isPresented: $creating) { vm.createPlaylist($0, createFor) }
            .confirmationDialog(S.sleepTimer, isPresented: $showSleep, titleVisibility: .visible) {
                ForEach([15, 30, 45, 60], id: \.self) { minutes in
                    Button(S.sleepMinutes(minutes)) {
                        player.setSleep(minutes: minutes)
                        vm.toast(S.sleepSet(minutes))
                    }
                }
                Button(S.sleepEnd) {
                    player.setSleepAtEnd()
                    vm.toast(S.sleepEndSet)
                }
                if player.sleepUntil != nil || player.sleepAtEnd {
                    Button(S.sleepOff, role: .destructive) {
                        player.setSleep(minutes: nil)
                        vm.toast(S.sleepCleared)
                    }
                }
                Button(S.cancel, role: .cancel) {}
            }
            // Bu ekran kapak renginde koyu bir zemindedir; açık temada da koyu kalır.
            .environment(\.colorScheme, .dark)
            // Aşağı çekerek kapatma
            .gesture(
                DragGesture(minimumDistance: 10)
                    .onChanged { drag = max(0, $0.translation.height) }
                    .onEnded { value in
                        if value.translation.height > geo.size.height * 0.16 {
                            vm.nowOpen = false
                        } else {
                            withAnimation(.spring(response: 0.4, dampingFraction: 0.85)) { drag = 0 }
                        }
                    }
            )
        }
    }
}

private struct ModeButton: View {
    let icon: String
    let label: String
    let active: Bool
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            Image(systemName: icon)
                .font(.oxi(19, weight: .medium))
                .foregroundStyle(active ? Palette.accent : Palette.textSecondary)
                .frame(width: 44, height: 44)
                .background(active ? Palette.accent.opacity(0.18) : .clear, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .contentShape(Rectangle())
        }
        .buttonStyle(Bounce(scale: 0.9))
        .accessibilityLabel(label)
    }
}

// MARK: - Şarkı sözleri

/// Sözler: zaman bilgisi varsa çalan satır vurgulanır ve ortada tutulur; satıra dokununca oraya sarılır.
private struct LyricsView: View {
    let lines: [LyricLine]?
    let position: Double
    let onSeek: (Double) -> Void

    var body: some View {
        if let lines {
            if lines.isEmpty {
                Text(S.noLyrics).font(.oxi(17)).foregroundStyle(Palette.textSecondary)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                let synced = lines.contains { $0.time != nil }
                let active = synced ? lines.lastIndex { ($0.time ?? .infinity) <= position + 0.2 } : nil
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 14) {
                            ForEach(Array(lines.enumerated()), id: \.offset) { i, line in
                                Button {
                                    if let time = line.time { onSeek(time) }
                                } label: {
                                    Text(line.text.isBlank ? "♪" : line.text)
                                        .font(.oxi(22, weight: .bold))
                                        .foregroundStyle(!synced || i == active ? Palette.textPrimary : Palette.textTertiary)
                                        .multilineTextAlignment(.leading)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                        .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .disabled(line.time == nil)
                                .id(i)
                            }
                        }
                        .padding(.vertical, 24)
                    }
                    .scrollIndicators(.hidden)
                    .onChange(of: active) { _, now in
                        guard let now else { return }
                        withAnimation(.easeInOut(duration: 0.35)) { proxy.scrollTo(now, anchor: .center) }
                    }
                }
            }
        } else {
            ProgressView().tint(Palette.textSecondary).frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

// MARK: - Sıra

/// Çalan şarkı ve ardından gelecekler. Satıra dokununca o şarkıya geçilir; "Düzenle" ile sıra değiştirilir, kaydırarak çıkarılır.
private struct QueueSheet: View {
    @Environment(AppModel.self) private var vm
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let player = vm.player
        let next = player.upNext
        NavigationStack {
            List {
                if let current = player.current {
                    Section {
                        row(current, playing: true)
                    }
                }
                Section(S.upNext) {
                    if next.isEmpty {
                        Text(S.queueEmpty).font(.oxi(15)).foregroundStyle(Palette.textSecondary)
                    }
                    ForEach(Array(next.enumerated()), id: \.offset) { i, track in
                        Button { player.jumpToUpNext(i) } label: { row(track, playing: false) }
                            .buttonStyle(.plain)
                    }
                    .onMove { player.moveUpNext(from: $0, to: $1) }
                    .onDelete { player.removeUpNext(at: $0) }
                }
            }
            .navigationTitle(S.upNext)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { EditButton() }
                ToolbarItem(placement: .topBarTrailing) { Button(S.done) { dismiss() } }
            }
        }
        .tint(Palette.accent)
        .presentationDetents([.medium, .large])
    }

    private func row(_ track: Track, playing: Bool) -> some View {
        HStack(spacing: 12) {
            Artwork(url: vm.api.coverUrl(track.imageId, size: 160), seed: track.title, corner: 6).frame(width: 44, height: 44)
            VStack(alignment: .leading, spacing: 1) {
                Text(track.title).font(.oxi(16)).foregroundStyle(playing ? Palette.accent : Palette.textPrimary).lineLimit(1)
                Text(track.artist).font(.oxi(13)).foregroundStyle(Palette.textSecondary).lineLimit(1)
            }
            Spacer()
            Text(formatTime(track.duration)).font(.oxi(14)).foregroundStyle(Palette.textSecondary).monospacedDigit()
        }
        .contentShape(Rectangle())
    }
}
