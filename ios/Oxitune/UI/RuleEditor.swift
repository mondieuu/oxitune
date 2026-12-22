import SwiftUI

/// Akıllı liste oluşturma ve düzenleme.
struct RuleEditor: View {
    @Environment(AppModel.self) private var vm
    @Environment(\.dismiss) private var dismiss
    @State var rule: RuleList
    let isNew: Bool

    private static let limits = [0, 25, 50, 100, 250]

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField(S.ruleName, text: $rule.name).textInputAutocapitalization(.sentences)
                }
                Section {
                    if rule.rules.count > 1 {
                        Picker("", selection: $rule.matchAll) {
                            Text(S.matchAll).tag(true)
                            Text(S.matchAny).tag(false)
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                    }
                    ForEach($rule.rules) { $item in row($item) }
                        .onDelete { rule.rules.remove(atOffsets: $0) }
                    Button { withAnimation { rule.rules.append(.init()) } } label: { Label(S.addRule, systemImage: "plus.circle.fill") }
                } header: {
                    Text(S.rulesTitle)
                }
                Section {
                    Picker(S.orderTitle, selection: $rule.order) {
                        ForEach(RuleList.Order.allCases, id: \.self) { Text(S.order($0)).tag($0) }
                    }
                    Picker(S.limitTitle, selection: $rule.limit) {
                        ForEach(Self.limits, id: \.self) { Text($0 == 0 ? S.noLimit : S.songs($0)).tag($0) }
                    }
                } footer: {
                    Text(S.ruleFooter)
                }
                Section {
                    Text(S.matching(rule.tracks(from: vm.songs, favorites: vm.favorites).count)).foregroundStyle(Palette.textSecondary)
                }
            }
            .navigationTitle(isNew ? S.newSmartList : S.editRules)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(S.cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(S.save) {
                        vm.saveRule(rule)
                        dismiss()
                    }
                    .disabled(rule.name.isBlank)
                }
            }
        }
        .tint(Palette.accent)
        .interactiveDismissDisabled()
    }

    private func row(_ item: Binding<RuleList.Rule>) -> some View {
        let field = item.wrappedValue.field
        return VStack(alignment: .leading, spacing: 8) {
            Picker(selection: Binding(get: { field }, set: { new in
                item.wrappedValue.field = new
                item.wrappedValue.number = new.defaultNumber
                if new.input != field.input { item.wrappedValue.text = "" }
            })) {
                ForEach(RuleList.Field.allCases, id: \.self) { Text(S.field($0)).tag($0) }
            } label: { EmptyView() }
                .labelsHidden()
                .padding(.leading, -12)
            switch field.input {
            case .text:
                TextField(S.textHint, text: item.text).autocorrectionDisabled()
            case .genre:
                Picker(selection: item.text) {
                    Text(S.chooseGenre).tag("")
                    ForEach(vm.genres.filter { $0.title != "Other" }) { Text($0.title).tag($0.title) }
                } label: { EmptyView() }
                    .labelsHidden()
                    .padding(.leading, -12)
            case .number:
                if field == .yearFrom || field == .yearTo {
                    Stepper(String(item.wrappedValue.number), value: item.number, in: 1900...2100)
                } else {
                    Stepper(S.unit(field, item.wrappedValue.number), value: item.number, in: 1...365)
                }
            case .none:
                EmptyView()
            }
        }
    }
}
