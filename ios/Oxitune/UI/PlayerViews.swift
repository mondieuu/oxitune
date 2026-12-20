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
                Text(player.current?.title ?? "").font(.system(size: 15, weight: .medium)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                Text(player.current?.artist ?? "").font(.system(size: 13)).foregroundStyle(Palette.textSecondary).lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            IconControl(icon: player.isPlaying ? "pause.fill" : "play.fill", label: S.playPause, box: 44, size: 22) { player.togglePlay() }
            IconControl(icon: "forward.fill", label: S.next, box: 44, size: 20) { player.next() }
        }
        .padding(.horizontal, 8)
        .frame(height: 64)
        .background(Color(hex: 0x2C2C2E, alpha: 0.95))
        .overlay(alignment: .bottom) {
            // Alt kenarda ince ilerleme çizgisi
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Color.white.opacity(0.08)
                    Palette.accent.frame(width: geo.size.width * progress)
                }
            }
            .frame(height: 2)
        }
        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
        .shadow(color: .black.opacity(0.5), radius: 18, y: 6)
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
        Button(action: onClick) {
            Image(systemName: icon).font(.system(size: size)).foregroundStyle(tint)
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

                // Duraklatılınca kapak küçülür, çalınca yaylanarak büyür.
                Artwork(url: player.artUrl, seed: album, corner: 14)
                    .frame(maxWidth: 400)
                    .scaleEffect(player.isPlaying ? 1 : 0.82)
                    .shadow(color: .black.opacity(0.45), radius: player.isPlaying ? 24 : 12, y: 12)
                    .animation(.spring(response: 0.55, dampingFraction: 0.72), value: player.isPlaying)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .padding(.vertical, 16)

                Text(player.current?.title ?? "").font(.system(size: 22, weight: .bold)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                Text(player.current?.artist ?? "").font(.system(size: 19)).foregroundStyle(Palette.textSecondary).lineLimit(1)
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
                .font(.system(size: 12))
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

                HStack {
                    ModeButton(icon: "shuffle", label: S.shuffle, active: player.shuffle) { player.toggleShuffle() }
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
                .font(.system(size: 19, weight: .medium))
                .foregroundStyle(active ? Palette.accent : Palette.textSecondary)
                .frame(width: 44, height: 44)
                .background(active ? Palette.accent.opacity(0.18) : .clear, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .contentShape(Rectangle())
        }
        .buttonStyle(Bounce(scale: 0.9))
        .accessibilityLabel(label)
    }
}
