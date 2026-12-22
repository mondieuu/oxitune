import SwiftUI

struct OxituneRoot: View {
    @Environment(AppModel.self) private var vm

    var body: some View {
        ZStack {
            Palette.bg.ignoresSafeArea()
            switch vm.session {
            case .loading: SplashScreen().transition(.sessionSwap)
            case .loggedOut: LoginScreen().transition(.sessionSwap)
            case .loggedIn: MainScreen().transition(.sessionSwap)
            }
        }
        .animation(.timingCurve(0.32, 0.72, 0, 1, duration: 0.45), value: vm.session)
        .overlay(alignment: .bottom) { ToastView(text: vm.toastText) }
    }
}

private extension AnyTransition {
    static var sessionSwap: AnyTransition {
        .asymmetric(
            insertion: .opacity.combined(with: .scale(scale: 0.97)),
            removal: .opacity.combined(with: .scale(scale: 1.04))
        )
    }
}

/// Kısa süreli bildirim (Android'deki Toast karşılığı).
private struct ToastView: View {
    let text: String?
    @Environment(AppModel.self) private var vm

    var body: some View {
        ZStack {
            if let text {
                Text(text)
                    .font(.oxi(15, weight: .medium))
                    .foregroundStyle(Palette.textPrimary)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 18)
                    .padding(.vertical, 11)
                    .background(Palette.elevated2, in: Capsule())
                    .shadow(color: .black.opacity(0.4), radius: 12, y: 4)
                    .padding(.horizontal, 24)
                    .padding(.bottom, vm.hasTrack && !vm.nowOpen ? 92 : 24)
                    .padding(.top, 8)
                    // Çalar ekranı açıkken altta düğmeler var; bildirim üstte görünür.
                    .frame(maxHeight: .infinity, alignment: vm.nowOpen ? .top : .bottom)
                    .transition(.opacity)
                    .id(text)
            }
        }
        .animation(.easeOut(duration: 0.25), value: text)
        .allowsHitTesting(false)
    }
}

// MARK: - Açılış

private struct SplashScreen: View {
    @State private var shown = false

    var body: some View {
        Image("Logo")
            .resizable()
            .frame(width: 104, height: 104)
            .clipShape(RoundedRectangle(cornerRadius: 23, style: .continuous))
            .scaleEffect(shown ? 1 : 0.82)
            .animation(.timingCurve(0.32, 0.72, 0, 1, duration: 0.6), value: shown)
            .opacity(shown ? 1 : 0)
            .animation(.linear(duration: 0.4), value: shown)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .onAppear { shown = true }
    }
}

// MARK: - Giriş

private struct LoginScreen: View {
    @Environment(AppModel.self) private var vm
    @State private var user = ""
    @State private var password = ""
    @State private var server = ""
    @State private var showServer = false
    @State private var shake: CGFloat = 0
    @FocusState private var focus: Field?

    private enum Field { case user, password, server }

    private func submit() {
        focus = nil
        if server.isBlank { showServer = true }
        vm.login(user, password, server)
    }

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                Image("Logo")
                    .resizable()
                    .frame(width: 92, height: 92)
                    .clipShape(RoundedRectangle(cornerRadius: 21, style: .continuous))
                Spacer().frame(height: 20)
                Text("Oxitune").largeTitle()
                Spacer().frame(height: 4)
                Text(S.slogan).font(.oxi(17)).foregroundStyle(Palette.textSecondary)
                Spacer().frame(height: 32)

                VStack(spacing: 0) {
                    field(S.username, text: $user, field: .user)
                        .textContentType(.username)
                        .submitLabel(.next)
                        .onSubmit { focus = .password }
                    Hairline().padding(.leading, 16)
                    SecureField("", text: $password, prompt: Text(S.password).foregroundStyle(Palette.textTertiary))
                        .loginFieldStyle()
                        .textContentType(.password)
                        .submitLabel(.go)
                        .focused($focus, equals: .password)
                        .onSubmit(submit)
                    if showServer {
                        Hairline().padding(.leading, 16)
                        field(S.serverAddress, text: $server, field: .server)
                            .keyboardType(.URL)
                            .submitLabel(.done)
                            .onSubmit { focus = nil }
                    }
                }
                .background(Palette.elevated, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                .offset(x: shake)

                Text(vm.loginError ?? " ")
                    .font(.oxi(14))
                    .foregroundStyle(Palette.accent)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: .infinity, minHeight: 20)
                    .padding(.top, 10)
                    .padding(.bottom, 8)

                Button(action: submit) {
                    ZStack {
                        if vm.loginBusy {
                            ProgressView().tint(.white)
                        } else {
                            Text(S.signIn).font(.oxi(17, weight: .semibold)).foregroundStyle(.white)
                        }
                    }
                    .frame(maxWidth: .infinity)
                    .frame(height: 50)
                    .background(Palette.accent.opacity(vm.loginBusy ? 0.6 : 1), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                }
                .buttonStyle(Bounce(scale: 0.97))
                .disabled(vm.loginBusy)

                Spacer().frame(height: 18)
                Button {
                    withAnimation(.easeInOut(duration: 0.25)) { showServer.toggle() }
                } label: {
                    Text(showServer ? S.hideServer : S.serverAddress)
                        .font(.oxi(13))
                        .foregroundStyle(Palette.textTertiary)
                        .padding(8)
                }
                .buttonStyle(.plain)
                .opacity(showServer && server.isBlank ? 0 : 1)
                .disabled(showServer && server.isBlank)
            }
            .padding(24)
            .frame(maxWidth: 380)
            .frame(maxWidth: .infinity)
            .containerRelativeFrame(.vertical, alignment: .center) { height, _ in height }
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .onAppear {
            server = vm.server
            if server.isBlank { showServer = true }
        }
        .task(id: vm.loginErrorTick) {
            guard vm.loginErrorTick > 0 else { return }
            for x: CGFloat in [-14, 14, -10, 10, -5, 0] {
                withAnimation(.linear(duration: 0.055)) { shake = x }
                try? await Task.sleep(for: .milliseconds(55))
            }
        }
    }

    private func field(_ placeholder: String, text: Binding<String>, field: Field) -> some View {
        TextField("", text: text, prompt: Text(placeholder).foregroundStyle(Palette.textTertiary))
            .loginFieldStyle()
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .focused($focus, equals: field)
    }
}

private extension View {
    func loginFieldStyle() -> some View {
        font(.oxi(17))
            .foregroundStyle(Palette.textPrimary)
            .tint(Palette.accent)
            .padding(.horizontal, 16)
            .frame(height: 50)
    }
}

// MARK: - Ana iskelet

struct MainScreen: View {
    @Environment(AppModel.self) private var vm
    @State private var menuFor: Track?
    @State private var createFor: Track?
    @State private var creatingFromMenu = false

    var body: some View {
        @Bindable var vm = vm
        let detailOpen = vm.openId != nil
        let bottomPad: CGFloat = vm.hasTrack ? 96 : 24
        let covered = vm.nowOpen || vm.upload.isOpen || (vm.adderOpen && detailOpen)

        GeometryReader { geo in
            ZStack(alignment: .bottom) {
                // iOS tarzı itme geçişi: detay sağdan gelir, ana ekran hafifçe sola kayıp kararır.
                HomeScreen(bottomPad: bottomPad) { menuFor = $0 }
                    .offset(x: detailOpen ? -geo.size.width / 4 : 0)
                    .opacity(detailOpen ? 0.4 : 1)
                    .allowsHitTesting(!detailOpen)
                    .accessibilityHidden(detailOpen || vm.settingsOpen || covered)

                if detailOpen {
                    Group {
                        if vm.header?.kind == .folder {
                            FolderScreen(bottomPad: bottomPad)
                        } else {
                            DetailScreen(bottomPad: bottomPad) { menuFor = $0 }
                        }
                    }
                        .edgeSwipeBack { vm.closePlaylist() }
                        .id(vm.openId) // sanatçıdan albüme geçince kaydırma ve arama baştan başlasın
                        .accessibilityHidden(vm.settingsOpen || covered)
                        .transition(.move(edge: .trailing))
                        .zIndex(1)
                }

                if vm.settingsOpen {
                    SettingsScreen(bottomPad: bottomPad)
                        .edgeSwipeBack { vm.settingsOpen = false }
                        .accessibilityHidden(covered)
                        .transition(.move(edge: .trailing))
                        .zIndex(2)
                }

                if vm.hasTrack && !vm.nowOpen {
                    MiniPlayer()
                        .accessibilityHidden(covered)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                        .zIndex(3)
                }

                if vm.adderOpen && detailOpen {
                    AddSongsScreen().accessibilityHidden(vm.nowOpen || vm.upload.isOpen).transition(.move(edge: .bottom)).zIndex(4)
                }

                if vm.upload.isOpen {
                    UploadScreen().accessibilityHidden(vm.nowOpen).transition(.move(edge: .bottom)).zIndex(5)
                }

                if vm.nowOpen {
                    NowPlaying().transition(.move(edge: .bottom)).zIndex(6)
                }
            }
            .animation(.ios, value: detailOpen)
            .animation(.ios, value: vm.settingsOpen)
            .animation(.ios, value: vm.hasTrack && !vm.nowOpen)
            .animation(.ios, value: vm.adderOpen)
            .animation(.ios, value: vm.upload.isOpen)
            .animation(.ios, value: vm.nowOpen)
        }
        .sheet(item: $menuFor) { track in
            TrackMenu(track: track) {
                menuFor = nil
            } onCreate: {
                menuFor = nil
                createFor = track
                // Sayfa kapanırken pencere açılamaz; kapanması beklenir.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { creatingFromMenu = true }
            }
        }
        .nameDialog(isPresented: $creatingFromMenu) { name in
            vm.createPlaylist(name, createFor)
        }
    }
}

/// Parçanın yanındaki ⋯ ile açılır: listeye ekle, açık listeden çıkar.
struct TrackMenu: View {
    @Environment(AppModel.self) private var vm
    let track: Track
    let onDismiss: () -> Void
    let onCreate: () -> Void

    var body: some View {
        let open: Playlist? = {
            guard let header = vm.header, header.id == vm.openId, header.kind == .playlist, !track.entryId.isBlank else { return nil }
            return header
        }()
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(track.title).font(.oxi(17, weight: .semibold)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                    Text(track.artist).font(.oxi(14)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 12)
                MenuRow(text: S.playNext, color: Palette.textPrimary, icon: "text.insert") {
                    vm.playNext(track)
                    onDismiss()
                }
                MenuRow(text: S.addToQueue, color: Palette.textPrimary, icon: "text.append") {
                    vm.addToQueue(track)
                    onDismiss()
                }
                MenuRow(text: vm.isFavorite(track) ? S.unfavorite : S.favorite, color: Palette.textPrimary,
                        icon: vm.isFavorite(track) ? "heart.slash" : "heart") {
                    vm.toggleFavorite(track)
                    onDismiss()
                }
                // Bir listeyle birlikte inmiş şarkı o listeyle birlikte kaldırılır; burada yalnızca tek indirilenler yönetilir.
                if vm.offline.isSingle(track.id) || !vm.offline.done.contains(track.id) {
                    MenuRow(text: vm.offline.isSingle(track.id) ? S.removeSongDownload : S.downloadSong, color: Palette.textPrimary,
                            icon: vm.offline.isSingle(track.id) ? "trash" : "arrow.down.circle") {
                        vm.toggleSongDownload(track)
                        onDismiss()
                    }
                }
                if vm.header?.kind != .artist || vm.openId == nil || vm.nowOpen {
                    MenuRow(text: S.goToArtist, color: Palette.textPrimary, icon: "person") {
                        onDismiss()
                        vm.openArtist(of: track)
                    }
                }
                if let album = vm.album(of: track), vm.openId != album.id || vm.nowOpen {
                    MenuRow(text: S.goToAlbum, color: Palette.textPrimary, icon: "square.stack") {
                        onDismiss()
                        vm.openAlbum(of: track)
                    }
                }
                MenuRow(text: S.shareSong, color: Palette.textPrimary, icon: "square.and.arrow.up") {
                    onDismiss()
                    // Menü kapanmadan paylaşım penceresi açılamaz.
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { Share.song(track, cover: vm.api.coverUrl(track.imageId)) }
                }
                if let open {
                    MenuRow(text: S.removeFromThis, color: Palette.accent, icon: "minus.circle") {
                        vm.removeFromPlaylist(open, track)
                        onDismiss()
                    }
                }
                Text(S.addToPlaylist)
                    .font(.oxi(13))
                    .foregroundStyle(Palette.textSecondary)
                    .padding(.leading, 20)
                    .padding(.top, 12)
                    .padding(.bottom, 4)
                MenuRow(text: S.newListMenu, color: Palette.accent, action: onCreate)
                ForEach(vm.playlists.filter { $0.id != open?.id }) { playlist in
                    MenuRow(text: playlist.title, color: Palette.textPrimary) {
                        vm.addToPlaylist(playlist, track)
                        onDismiss()
                    }
                }
            }
            .padding(.top, 28)
            .padding(.bottom, 24)
        }
        .oxituneSheet()
    }
}

struct MenuRow: View {
    let text: String
    let color: Color
    var icon: String?
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 14) {
                if let icon {
                    Image(systemName: icon).font(.oxi(17)).foregroundStyle(color).frame(width: 24)
                }
                Text(text)
                    .font(.oxi(17))
                    .foregroundStyle(color)
                    .lineLimit(1)
            }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 20)
                .padding(.vertical, 14)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
