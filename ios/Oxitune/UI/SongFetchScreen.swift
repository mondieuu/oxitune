import SwiftUI

/// Şarkı indirme (Vinyra): liste yaz → hedef listeyi seç → indirmeyi izle.
struct SongFetchScreen: View {
    @Environment(AppModel.self) private var vm
    @State private var listId = ""
    @FocusState private var focused: Bool

    var body: some View {
        let fetch = vm.fetch!
        @Bindable var fields = fetch
        VStack(spacing: 0) {
            HStack {
                Text(S.fetchSongs).font(.oxi(20, weight: .bold)).foregroundStyle(Palette.textPrimary)
                Spacer()
                Button { fetch.close() } label: {
                    Text(S.close).font(.oxi(17)).foregroundStyle(Palette.accent).padding(.leading, 16).padding(.vertical, 8)
                }
                .buttonStyle(Bounce())
            }
            .frame(height: 44)
            .padding(.horizontal, 20)
            .padding(.top, 6)

            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if fetch.hasJob {
                        progress(fetch)
                    } else {
                        Text(S.fetchHint).font(.oxi(15)).foregroundStyle(Palette.textSecondary)
                            .padding(.top, 10)
                        ZStack(alignment: .topLeading) {
                            TextEditor(text: $fields.text)
                                .font(.oxi(16))
                                .foregroundStyle(Palette.textPrimary)
                                .tint(Palette.accent)
                                .scrollContentBackground(.hidden)
                                .autocorrectionDisabled()
                                .textInputAutocapitalization(.never)
                                .focused($focused)
                                .frame(minHeight: 190)
                                .accessibilityLabel(S.fetchList)
                            if fetch.text.isEmpty {
                                Text(S.fetchExample).font(.oxi(16)).foregroundStyle(Palette.textSecondary.opacity(0.7))
                                    .padding(.top, 8).padding(.leading, 5)
                                    .allowsHitTesting(false)
                                    .accessibilityHidden(true)
                            }
                        }
                        .padding(.horizontal, 9)
                        .padding(.vertical, 6)
                        .background(Palette.fill, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                        .padding(.top, 14)

                        HStack {
                            // Sistemin yapıştır düğmesi: "yapıştırmaya izin ver" sorusu çıkmaz.
                            PasteButton(payloadType: String.self) { strings in
                                let pasted = strings.joined(separator: "\n").trimmed
                                guard !pasted.isEmpty else { return }
                                Task { @MainActor in
                                    fetch.text += (fetch.text.isEmpty || fetch.text.hasSuffix("\n") ? "" : "\n") + pasted + "\n"
                                }
                            }
                            .labelStyle(.titleAndIcon)
                            .buttonBorderShape(.capsule)
                            .tint(Palette.accent)
                            Spacer()
                            if fetch.lineCount > 0 {
                                Text(S.fetchLines(fetch.lineCount)).font(.oxi(13)).foregroundStyle(Palette.textSecondary)
                            }
                        }
                        .padding(.top, 10)

                        Text(S.fetchAddTo).font(.oxi(13)).foregroundStyle(Palette.textSecondary).padding(.top, 20).padding(.leading, 4)
                        Menu {
                            Button(S.noPlaylistJustLibrary) { listId = "" }
                            ForEach(vm.playlists) { list in
                                Button(list.title) { listId = list.id }
                            }
                        } label: {
                            HStack {
                                Text(vm.playlists.first { $0.id == listId }?.title ?? S.noPlaylistJustLibrary)
                                    .font(.oxi(17)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                                Spacer()
                                Image(systemName: "chevron.up.chevron.down").font(.oxi(14)).foregroundStyle(Palette.textSecondary)
                            }
                            .padding(.horizontal, 14)
                            .padding(.vertical, 12)
                            .background(Palette.fill, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                        }
                        .padding(.top, 4)

                        Spacer().frame(height: 22)
                        if fetch.starting {
                            HStack { Spacer(); ProgressView().tint(Palette.accent); Spacer() }.frame(height: 50)
                        } else {
                            TintedButton(text: S.fetchStart, icon: "arrow.down.circle", enabled: fetch.lineCount > 0) {
                                focused = false
                                fetch.start(listId: listId)
                            }
                        }
                        Text(S.fetchWhere).font(.oxi(13)).foregroundStyle(Palette.textSecondary)
                            .frame(maxWidth: .infinity).multilineTextAlignment(.center).padding(.top, 12)
                    }
                    if let error = fetch.error {
                        Text(error).font(.oxi(15)).foregroundStyle(Palette.accent)
                            .frame(maxWidth: .infinity).multilineTextAlignment(.center).padding(.top, 18)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 20)
                .padding(.bottom, 40)
            }
            .scrollDismissesKeyboard(.interactively)
        }
        .background(Palette.bg.ignoresSafeArea())
    }

    @ViewBuilder
    private func progress(_ fetch: SongFetch) -> some View {
        Group {
            if fetch.finished {
                Text(S.fetchSummary(fetch.doneCount, fetch.failedCount))
                    .font(.oxi(17, weight: .semibold)).foregroundStyle(Palette.textPrimary)
            } else if fetch.rows.isEmpty {
                HStack(spacing: 10) {
                    ProgressView().tint(Palette.accent)
                    Text(fetch.opening.isEmpty ? S.fetchPreparing : S.fetchOpening).font(.oxi(15)).foregroundStyle(Palette.textSecondary)
                }
            } else {
                Text(S.fetchProgress(fetch.rows.filter { $0.state.settled }.count, fetch.rows.count))
                    .font(.oxi(17, weight: .semibold)).foregroundStyle(Palette.textPrimary)
            }
        }
        .padding(.top, 14)

        ForEach(fetch.notes, id: \.self) { note in
            Text(note).font(.oxi(13)).foregroundStyle(Palette.textSecondary).padding(.top, 6)
        }

        LazyVStack(alignment: .leading, spacing: 0) {
            ForEach(fetch.rows) { row in
                HStack(spacing: 12) {
                    icon(row.state).frame(width: 24)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(row.title).font(.oxi(16)).foregroundStyle(Palette.textPrimary).lineLimit(1)
                        Text(S.fetchState(row)).font(.oxi(13))
                            .foregroundStyle(row.state == .failed ? Palette.accent : Palette.textSecondary).lineLimit(2)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.vertical, 8)
                .accessibilityElement(children: .combine)
            }
        }
        .padding(.top, 10)

        Spacer().frame(height: 20)
        if fetch.finished {
            TintedButton(text: S.fetchAgain, icon: "plus") { fetch.clear() }
        } else if !fetch.rows.isEmpty {
            TintedButton(text: fetch.stopping ? S.fetchStopping : S.fetchStop, icon: "stop.fill", enabled: !fetch.stopping) { fetch.stop() }
            Text(S.fetchBackground).font(.oxi(13)).foregroundStyle(Palette.textSecondary)
                .frame(maxWidth: .infinity).multilineTextAlignment(.center).padding(.top, 12)
        }
    }

    @ViewBuilder
    private func icon(_ state: FetchState) -> some View {
        switch state {
        case .done, .exists: Image(systemName: "checkmark.circle.fill").font(.oxi(19)).foregroundStyle(Palette.accent)
        case .failed: Image(systemName: "exclamationmark.triangle.fill").font(.oxi(17)).foregroundStyle(Palette.accent)
        case .waiting, .cancelled: Image(systemName: "circle").font(.oxi(19)).foregroundStyle(Palette.textSecondary.opacity(0.6))
        default: ProgressView().controlSize(.small).tint(Palette.accent)
        }
    }
}
