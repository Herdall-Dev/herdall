import HerdallMacCore
import SwiftUI

/// Sessions on cloud machines: a part of the Agents tab.
struct CloudSection: View {
    private enum Sheet: Identifiable {
        case environment, phone

        var id: Self { self }
    }

    @Environment(MacAppModel.self) private var model
    @State private var sheet: Sheet?
    @State private var isTurningOff = false

    var body: some View {
        Section {
            Toggle("Show cloud sessions", isOn: Binding(get: { model.cloud?.isOn == true }, set: { on in
                guard on else { return isTurningOff = true }
                Task { if await model.turnOnCloud() { sheet = .environment } }
            }))
            .disabled(model.cloud == nil)
            if let message = model.cloudMessage {
                Text(message)
                    .fixedSize(horizontal: false, vertical: true)
                    .onChange(of: message, initial: true) { postAccessibilityAnnouncement(message) }
            }
            if let cloud = model.cloud, cloud.isOn {
                Picker("Show them", selection: .remote(cloud.place ?? .computer) {
                    if await model.setCloudPlace($0) { sheet = .phone }
                }) {
                    ForEach(CloudPlace.allCases, id: \.self) {
                        ChoiceLabel(title: $0.title, explanation: $0.explanation).tag($0)
                    }
                }
                .pickerStyle(.radioGroup)
                HStack {
                    Button("Set up a cloud environment") { sheet = .environment }
                    Spacer()
                    if cloud.phoneLink != nil { Button("Show the code for a phone") { sheet = .phone } }
                }
                .controlSize(.large)
            }
        } header: {
            SettingsHeader("Cloud sessions", note: "Agents also run on other machines: Claude Code on the web, Cloud Agents of Cursor and Grok Build, Devin, or a server or codespace of your own. Herdall can list those sessions too, and you watch them here. They come end-to-end encrypted through the relay.")
                .sheet(item: $sheet) { sheet in
                    if let cloud = model.cloud {
                        switch sheet {
                        case .environment: CloudEnvironmentSheet(cloud: cloud)
                        case .phone: CloudPhoneSheet(cloud: cloud)
                        }
                    }
                }
                .alert("Turn off cloud sessions?", isPresented: $isTurningOff) {
                    Button("Turn off", role: .destructive) { Task { await model.turnOffCloud() } }
                    Button("Cancel", role: .cancel) {}
                } message: {
                    Text("This ends the link on all your devices and cloud machines, and deletes the sessions at the relay. To use them again, you set up the cloud environment and your phones again.")
                }
        }
    }
}

/// What to paste into the settings of the cloud environment.
struct CloudEnvironmentSheet: View {
    let cloud: CloudStatus
    @State var host = CloudHost.claude
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 10) {
                Text("Set up a cloud environment").font(.headline)
                Picker("Where the agents run", selection: $host) {
                    ForEach(CloudHost.allCases, id: \.self) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                Text(host.instructions)
                    .foregroundStyle(Theme.quiet)
                    .fixedSize(horizontal: false, vertical: true)
            }
            // Each place starts with fresh Copy buttons.
            VStack(alignment: .leading, spacing: 16) { rows }.id(host)
            HStack {
                if let page = host.page { Link(page.title, destination: page.url) }
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 480)
    }

    private let isSecret = "Keep it to yourself. Whoever has it can add sessions to your list, but cannot read them."

    /// Name and value apart, for a page that asks for them like that.
    @ViewBuilder private func secretRows(_ place: String) -> some View {
        if let secret = cloud.secret {
            PasteRow(title: "Name of the secret", note: place, value: secret.name)
            PasteRow(title: "Value of the secret", note: isSecret, value: secret.value, shown: String(repeating: "\u{2022}", count: 12))
        }
    }

    @ViewBuilder private var rows: some View {
        switch host {
        case .claude:
            if let domain = cloud.allowedDomain {
                PasteRow(title: "Allowed domain", note: "Set network access to Limited and add this domain.", value: domain)
            }
            if let variable = cloud.variable {
                PasteRow(title: "Environment variable", note: isSecret, value: variable, shown: cloud.hiddenVariable)
            }
            if let script = cloud.setupScript {
                PasteRow(title: "Setup script", note: "Installs Herdall on each new machine.", value: script)
            }
        case .cursor:
            secretRows("On the Secrets page of the dashboard, not in the environment, add a user secret of the type Runtime Secret.")
            if let script = cloud.setupScript {
                PasteRow(title: "Install script", note: "Paste it below what is there already. If you can\u{2019}t edit the environment, add it to \u{201C}install\u{201D} in .cursor/environment.json of your repository.", value: script)
            }
            if let domain = cloud.allowedDomain {
                PasteRow(title: "Allowed domain", note: "Only if you limit network access: choose Default + allowlist and add this domain.", value: domain)
            }
        case .devin:
            secretRows("On app.devin.ai/secrets, add a secret: type Key-value, scope Only me. Leave Require approval off.")
            if let plugin = cloud.devinPlugin {
                PasteRow(title: "Plugin", note: "On app.devin.ai/customize, under Myself, Plugins, choose the gear, then Edit manifest. Paste this between the brackets of \u{201C}requiredPlugins\u{201D}. If a plugin is there already, put a comma between the two.", value: plugin)
            }
            if let domain = cloud.allowedDomain {
                let hosts = [domain, "github.com", "raw.githubusercontent.com", "release-assets.githubusercontent.com"]
                PasteRow(title: "Allowed domains", note: "Only if a security profile limits the network. An admin has to allow them there.", value: hosts.joined(separator: "\n"))
            }
        case .own:
            if let variable = cloud.variable {
                PasteRow(title: "Environment variable", note: isSecret, value: variable, shown: cloud.hiddenVariable)
            }
            if let script = cloud.setupScript {
                PasteRow(title: "Setup script", note: "Installs Herdall there.", value: script)
            }
        }
    }
}

private struct PasteRow: View {
    let title: String
    let note: String
    let value: String
    /// What stands on the screen for a secret.
    var shown: String?
    @Environment(MacAppModel.self) private var model
    @State private var isCopied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .firstTextBaseline) {
                Text(title).fontWeight(.semibold)
                Spacer()
                Button(isCopied ? "Copied" : "Copy") {
                    model.copyToPasteboard(value)
                    isCopied = true
                    postAccessibilityAnnouncement("Copied")
                }
                .accessibilityLabel("Copy: \(title)")
            }
            Text(note).font(.callout).foregroundStyle(Theme.quiet).fixedSize(horizontal: false, vertical: true)
            Text(shown ?? value)
                .font(.callout.monospaced())
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(8)
                .background(Theme.codeFill, in: .rect(cornerRadius: 7))
                .overlay { RoundedRectangle(cornerRadius: 7).strokeBorder(.separator, lineWidth: 1) }
        }
    }
}

/// The cloud link for a phone, shown like a pairing code.
struct CloudPhoneSheet: View {
    let cloud: CloudStatus
    @Environment(MacAppModel.self) private var model
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 14) {
            Text("Scan this with Herdall on your phone").font(.headline)
            if let link = cloud.phoneLink {
                QRCodeView(payload: link)
                Text("Whoever has this code can read your cloud sessions.")
                    .foregroundStyle(Theme.quiet)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                Button("Copy link") { model.copyToPasteboard(link) }
            }
            HStack {
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 380)
    }
}
