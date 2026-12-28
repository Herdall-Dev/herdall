import HerdallMacCore
import SwiftUI

struct PhonesSettings: View {
    @Environment(MacAppModel.self) private var model
    @State private var pickedId: String?
    @State private var removing: PairedDeviceInfo?
    @State private var showsFolders = false

    var body: some View {
        @Bindable var model = model
        let phone = model.pairedDevices.first { $0.deviceId == pickedId } ?? model.pairedDevices.first
        SettingsForm {
            if let phone {
                if model.pairedDevices.count > 1 {
                    Section {
                        Picker("Phone", selection: Binding(get: { phone.deviceId }, set: { pickedId = $0 })) {
                            ForEach(model.pairedDevices) { Text($0.deviceName).tag($0.deviceId) }
                        }
                    }
                }
                level(of: phone)
                folders
            } else {
                Section {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("No phone yet").font(.headline)
                        Text("See your agents on your phone, and answer them if you allow it.")
                            .foregroundStyle(Theme.quiet)
                        Button("Pair a phone") { model.isPairing = true }.controlSize(.large)
                    }
                }
            }
            Section {
                Toggle(isOn: .remote(model.relayStatus?.enabled ?? false, set: model.setRelayEnabled)) {
                    Text("Work away from this network")
                    Text("Through an end-to-end encrypted relay. iPhone alerts are the exception: Apple and the relay can read their text.")
                        .foregroundStyle(Theme.quiet)
                }
            }
            if let phone {
                Section {
                    HStack {
                        Button("Pair another phone") { model.isPairing = true }
                        Spacer()
                        Button(role: .destructive) { removing = phone } label: {
                            Text("Remove this phone").foregroundStyle(Theme.failedText)
                        }
                    }
                    .controlSize(.large)
                }
            }
        }
        .sheet(isPresented: $model.isPairing, onDismiss: model.finishPairing) { PairingSheet() }
        .sheet(isPresented: $showsFolders) { FoldersSheet() }
        .alert(
            "Remove \(removing?.deviceName ?? "this phone")?",
            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
            presenting: removing
        ) { phone in
            Button("Remove", role: .destructive) { Task { await model.revokeDevice(phone.deviceId) } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("It loses access right away. Pair it again to bring it back.")
        }
    }

    private func level(of phone: PairedDeviceInfo) -> some View {
        let current = model.access.level(of: phone.deviceId)
        return Section {
            Picker("This phone can", selection: .remote(current) { await model.setLevel($0, for: phone.deviceId) }) {
                if current == .custom {
                    choice("Custom", "\(model.access.rightsLine(of: phone.deviceId)) Pick a level to replace it.").tag(PhoneLevel.custom)
                }
                ForEach(PhoneLevel.choices, id: \.self) {
                    choice($0.title, model.access.explanation(of: $0, for: phone.deviceId)).tag($0)
                }
            }
            .pickerStyle(.radioGroup)
            if let reach = model.access.reachLine(of: phone.deviceId) {
                Text(reach).font(.callout).foregroundStyle(Theme.quiet)
            }
        } header: {
            Text("\(phone.deviceName)  \(Text(seen(phone)).fontWeight(.regular).foregroundStyle(Theme.quiet))")
        }
    }

    private func choice(_ title: String, _ explanation: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
            Text(explanation).font(.callout).foregroundStyle(Theme.quiet).fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, 3)
    }

    private var folders: some View {
        let roots = model.access.handoff.allowedRepoRoots
        let needsOne = roots.isEmpty && model.pairedDevices.contains {
            !model.access.rights(of: $0.deviceId).isDisjoint(with: [.reply, .handoff])
        }
        return Section {
            LabeledContent {
                Button("Change") { showsFolders = true }
            } label: {
                Text("Folders where phones can start work")
                Text(roots.isEmpty
                    ? (needsOne ? "None yet. Add one, or a phone cannot continue finished work." : "None yet")
                    : roots.map(tildePath).joined(separator: ", "))
                    .foregroundStyle(needsOne ? Theme.warningText : Theme.quiet)
            }
        }
    }

    private func seen(_ phone: PairedDeviceInfo) -> String {
        let ago = MacAppModel.nowMs - phone.lastSeenMs
        guard phone.lastSeenMs > 0 else { return "not seen yet" }
        return ago < 60_000 ? "seen just now" : "seen \(InboxFormat.duration(ms: ago)) ago"
    }
}

/// Folders that phones may work in. Everything below a folder counts too.
private struct FoldersSheet: View {
    @Environment(MacAppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var isPicking = false

    var body: some View {
        let roots = model.access.handoff.allowedRepoRoots
        VStack(alignment: .leading, spacing: 12) {
            Text("Folders where phones can start work").font(.headline)
            Text("A folder covers everything inside it.").foregroundStyle(Theme.quiet)
            List {
                ForEach(roots, id: \.self) { root in
                    HStack {
                        Text(tildePath(root)).lineLimit(1).truncationMode(.middle).help(root)
                        Spacer()
                        Button("Remove") { Task { await model.removeWorkFolder(root) } }
                            .accessibilityLabel("Remove \(tildePath(root))")
                    }
                }
            }
            .listStyle(.bordered)
            .frame(height: 180)
            .overlay { if roots.isEmpty { Text("No folders yet").foregroundStyle(Theme.quiet) } }
            if let message = model.setupMessage { Text(message).foregroundStyle(Theme.failedText) }
            HStack {
                Button("Add a folder\u{2026}") { isPicking = true }
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 460)
        .disabled(model.setupBusy)
        .fileImporter(isPresented: $isPicking, allowedContentTypes: [.folder]) { result in
            if case .success(let url) = result { Task { await model.addWorkFolder(url.path) } }
        }
    }
}
