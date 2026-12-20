import SwiftUI
import UniformTypeIdentifiers

/// Telefondaki bir şarkıyı kitaplığa yükleme: dosya seç → bulunan bilgileri gör/düzelt → liste seç.
struct UploadScreen: View {
    @Environment(AppModel.self) private var vm
    @State private var choosingList = false
    @State private var picking = false
    @State private var namingList = false
    @FocusState private var focused: Bool

    var body: some View {
        let upload = vm.upload!
        @Bindable var fields = upload
        VStack(spacing: 0) {
            HStack {
                Text(S.uploadSong).font(.system(size: 20, weight: .bold)).foregroundStyle(Palette.textPrimary)
                Spacer()
                Button { upload.close() } label: {
                    Text(S.close).font(.system(size: 17)).foregroundStyle(Palette.accent).padding(.leading, 16).padding(.vertical, 8)
                }
                .buttonStyle(Bounce())
            }
            .frame(height: 44)
            .padding(.horizontal, 20)
            .padding(.top, 6)

            ScrollView {
                VStack(spacing: 0) {
                    switch upload.stage {
                    case .pick:
                        Spacer().frame(height: 40)
                        Text(S.uploadHint).font(.system(size: 15)).foregroundStyle(Palette.textSecondary).multilineTextAlignment(.center)
                        Spacer().frame(height: 24)
                        TintedButton(text: S.chooseFile, icon: "plus") { picking = true }
                    case .sending:
                        Waiting(text: upload.progress < 1 ? S.uploading(Int(upload.progress * 100)) : S.findingInfo)
                    case .saving:
                        Waiting(text: S.addingToLibrary)
                    case .done:
                        Spacer().frame(height: 60)
                        Image(systemName: "checkmark.circle.fill").font(.system(size: 52)).foregroundStyle(Palette.accent)
                        Spacer().frame(height: 16)
                        Text(upload.doneText).font(.system(size: 17)).foregroundStyle(Palette.textPrimary).multilineTextAlignment(.center)
                        Spacer().frame(height: 28)
                        TintedButton(text: S.uploadAnother, icon: "plus") {
                            upload.reset()
                            picking = true
                        }
                    case .edit:
                        Spacer().frame(height: 12)
                        Artwork(url: URL(string: upload.cover), seed: upload.title, corner: 12).frame(width: 190, height: 190)
                        Spacer().frame(height: 12)
                        if !upload.sure {
                            Text(S.checkInfo).font(.system(size: 13)).foregroundStyle(Palette.textSecondary).multilineTextAlignment(.center)
                        }
                        field(S.songTitle, $fields.title)
                        field(S.artistName, $fields.artist)
                        field(S.albumName, $fields.album)
                        Spacer().frame(height: 18)
                        TintedButton(text: S.choosePlaylist, icon: "plus", enabled: !upload.title.isBlank && !upload.artist.isBlank) {
                            focused = false
                            choosingList = true
                        }
                        HStack {
                            Text(S.foundOnline).font(.system(size: 13)).foregroundStyle(Palette.textSecondary)
                            Spacer()
                            if upload.searching {
                                ProgressView().controlSize(.small).tint(Palette.textSecondary)
                            } else {
                                Button {
                                    focused = false
                                    upload.searchAgain()
                                } label: {
                                    Text(S.searchAgain).font(.system(size: 15)).foregroundStyle(Palette.accent).padding(.vertical, 8)
                                }
                                .buttonStyle(Bounce())
                            }
                        }
                        .padding(.top, 26)
                        .padding(.bottom, 6)
                        if upload.matches.isEmpty && !upload.searching { EmptyText(S.noResults) }
                        ForEach(Array(upload.matches.enumerated()), id: \.offset) { _, match in
                            Button { upload.use(match) } label: {
                                HStack(spacing: 12) {
                                    Artwork(url: URL(string: match.cover), seed: match.title, corner: 6).frame(width: 48, height: 48)
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(match.title).font(.system(size: 16)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                                        Text("\(match.artist) · \(match.album)").font(.system(size: 13)).foregroundStyle(Palette.textSecondary).lineLimit(1)
                                    }
                                    Spacer()
                                    if match == upload.chosen {
                                        Image(systemName: "checkmark").font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.accent)
                                    }
                                }
                                .padding(.vertical, 7)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(Bounce(scale: 0.98))
                        }
                    }
                    if let error = upload.error {
                        Spacer().frame(height: 18)
                        Text(error).font(.system(size: 15)).foregroundStyle(Palette.accent).multilineTextAlignment(.center)
                    }
                }
                .frame(maxWidth: .infinity)
                .padding(.horizontal, 20)
                .padding(.bottom, 40)
            }
            .scrollDismissesKeyboard(.interactively)
        }
        .background(Palette.bg.ignoresSafeArea())
        .fileImporter(isPresented: $picking, allowedContentTypes: [.audio]) { result in
            if case .success(let url) = result { upload.send(url) }
        }
        .sheet(isPresented: $choosingList) {
            ListSheet {
                choosingList = false
            } onCreate: {
                choosingList = false
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { namingList = true }
            }
        }
        .nameDialog(isPresented: $namingList) { name in
            upload.save(nil, newList: name)
        }
    }

    private func field(_ label: String, _ value: Binding<String>) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.system(size: 13)).foregroundStyle(Palette.textSecondary).padding(.leading, 4)
            TextField("", text: value)
                .font(.system(size: 17))
                .foregroundStyle(Palette.textPrimary)
                .tint(Palette.accent)
                .textInputAutocapitalization(.words)
                .submitLabel(.next)
                .focused($focused)
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
                .background(Palette.fill, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
        }
        .padding(.top, 12)
    }
}

private struct Waiting: View {
    let text: String

    var body: some View {
        Spacer().frame(height: 90)
        ProgressView().controlSize(.large).tint(Palette.accent)
        Spacer().frame(height: 18)
        Text(text).font(.system(size: 15)).foregroundStyle(Palette.textSecondary).multilineTextAlignment(.center)
    }
}

private struct ListSheet: View {
    @Environment(AppModel.self) private var vm
    let onDismiss: () -> Void
    let onCreate: () -> Void

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                Text(S.whichPlaylist).font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.textPrimary)
                    .padding(.horizontal, 20)
                    .padding(.vertical, 8)
                MenuRow(text: S.newPlaylistTitle, color: Palette.accent, action: onCreate)
                MenuRow(text: S.noPlaylistJustLibrary, color: Palette.accent) {
                    vm.upload.save(nil)
                    onDismiss()
                }
                ForEach(vm.playlists) { list in
                    Button {
                        vm.upload.save(list)
                        onDismiss()
                    } label: {
                        HStack(spacing: 12) {
                            Artwork(url: vm.api.coverUrl(list, size: 160), seed: list.title, corner: 6).frame(width: 44, height: 44)
                            Text(list.title).font(.system(size: 17)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                            Spacer()
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 8)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.top, 24)
            .padding(.bottom, 24)
        }
        .oxituneSheet()
    }
}
