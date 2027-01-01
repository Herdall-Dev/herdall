import HerdallShared
import SwiftUI
import UserNotifications

/// Only things this app can really change; for the rest it says where to change them.
struct SettingsView: View {
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model
    @Environment(\.openURL) private var openURL
    @Environment(\.scenePhase) private var scenePhase
    @State private var alertsAllowed: Bool?

    var body: some View {
        @Bindable var model = model
        @Bindable var crashReports = CrashReports.shared
        Form {
            Section {
                Button(action: openNotificationSettings) {
                    SettingsLinkRow(title: L10n.settingsNotifications, value: alertsText, symbol: "arrow.up.forward")
                }
            } header: {
                ListTitle(L10n.settingsAlerts)
            } footer: {
                Text(whatAlerts).foregroundStyle(Color.quietText)
            }
            computers
            Section {
                Text(L10n.settingsLockScreenText)
            } header: {
                ListTitle(L10n.settingsLockScreen)
            } footer: {
                Text(L10n.settingsLockScreenFooter).foregroundStyle(Color.quietText)
            }
            Section {
                Toggle(L10n.settingsSuggestAgent, isOn: $model.showHandoffPrompts)
            } footer: {
                Text(L10n.settingsSuggestAgentFooter).foregroundStyle(Color.quietText)
            }
            Section {
                Button { open(UIApplication.openSettingsURLString) } label: {
                    SettingsLinkRow(
                        title: L10n.settingsLanguage, value: L10n.settingsLanguageValue, symbol: "arrow.up.forward"
                    )
                }
            }
            if crashReports.isAvailable {
                Section {
                    Toggle(L10n.settingsCrashSend, isOn: $crashReports.isEnabled)
                } header: {
                    ListTitle(L10n.settingsCrashTitle)
                } footer: {
                    Text(L10n.settingsCrashFooter).foregroundStyle(Color.quietText)
                }
            }
            Section {
                FactRow(title: L10n.settingsVersion, value: Self.version)
                Button { open("https://herdall.dev") } label: {
                    SettingsLinkRow(title: L10n.settingsWebsite, value: "herdall.dev", symbol: "arrow.up.forward")
                }
                Button { open("https://herdall.dev/privacy") } label: {
                    SettingsLinkRow(title: L10n.settingsPrivacy, symbol: "arrow.up.forward")
                }
            } header: {
                ListTitle(L10n.settingsAbout)
            }
            if model.isDemoMode {
                Section {
                    Button(L10n.settingsLeaveDemo) {
                        path = []
                        model.exitDemoMode()
                    }
                }
            }
        }
        .foregroundStyle(.primary)
        .navigationTitle(L10n.settingsTitle)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: scenePhase) {
            let settings = await UNUserNotificationCenter.current().notificationSettings()
            alertsAllowed = [.authorized, .provisional, .ephemeral].contains(settings.authorizationStatus)
        }
    }

    private var computers: some View {
        Section {
            if model.isDemoMode {
                VStack(alignment: .leading, spacing: 2) {
                    Text(model.hostName)
                    Text(L10n.agentsDemoLine).font(.subheadline).foregroundStyle(Color.quietText)
                }
            } else {
                ForEach(model.pairedHosts, id: \.hostId) { host in
                    Button { path.append(.computer(host.hostId)) } label: {
                        SettingsLinkRow(
                            title: host.hostName, subtitle: model.connectionText(for: host.hostId), symbol: "chevron.right"
                        )
                    }
                }
            }
            Button(model.pairedHosts.isEmpty ? L10n.settingsPair : L10n.settingsPairAnother) {
                if model.isDemoMode {
                    path = []
                    model.exitDemoMode()
                }
                model.showPairSheet = true
            }
            .foregroundStyle(Color.accentColor)
        } header: {
            let hasCloud = !model.isDemoMode && model.pairedHosts.contains { $0.isCloud }
            ListTitle(hasCloud ? L10n.cloudComputers : L10n.agentsComputers)
        } footer: {
            if !model.isDemoMode, model.isLive { Text(whatThisPhoneMayDo).foregroundStyle(Color.quietText) }
        }
    }

    /// The connected computer decides from which length on finished work is announced.
    private var whatAlerts: String {
        let seconds = model.hostCapabilities.announcesTurnsAfterSecs
        if seconds == 0 { return L10n.settingsAlertsFooterNoDone }
        if seconds == 60 { return L10n.settingsAlertsFooter }
        let length = Duration.seconds(seconds)
            .formatted(.units(allowed: [.hours, .minutes, .seconds], width: .wide))
        return L10n.settingsAlertsFooterAfter(length)
    }

    private var whatThisPhoneMayDo: String {
        if model.isCloud { return L10n.cloudWatchOnly }
        let caps = model.hostCapabilities
        let sends = (caps.steeringEnabled && caps.canSteer)
            || caps.remoteOpenReplyEnabled || caps.remoteIdleReplyEnabled
        switch (caps.canApprove, sends) {
        case (true, true): return L10n.settingsCanDoBoth(model.hostName)
        case (true, false): return L10n.settingsCanAnswer(model.hostName)
        case (false, true): return L10n.settingsCanMessage(model.hostName)
        case (false, false): return L10n.settingsCanWatch(model.hostName)
        }
    }

    private var alertsText: String {
        switch alertsAllowed {
        case true?: L10n.settingsOn
        case false?: L10n.settingsOff
        case nil: ""
        }
    }

    private func openNotificationSettings() {
        open(UIApplication.openNotificationSettingsURLString)
    }

    private func open(_ address: String) {
        if let url = URL(string: address) { openURL(url) }
    }

    private static var version: String {
        let info = Bundle.main.infoDictionary
        return info?["CFBundleShortVersionString"] as? String ?? ""
    }
}

struct SettingsLinkRow: View {
    let title: String
    var subtitle: String?
    var value = ""
    let symbol: String

    var body: some View {
        HStack(spacing: 12) {
            if let subtitle {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                    Text(subtitle).font(.subheadline).foregroundStyle(Color.quietText)
                }
                Spacer(minLength: 0)
            } else {
                FactRow(title: title, value: value).frame(maxWidth: .infinity, alignment: .leading)
            }
            Image(systemName: symbol)
                .font(.footnote.weight(.semibold))
                .foregroundStyle(.tertiary)
                .accessibilityHidden(true)
        }
        .contentShape(.rect)
    }
}

/// One paired computer: how it is connected, what this phone may do there, and unpairing. The cloud
/// entry is no computer, so it has only its status and a way to remove it.
struct ComputerView: View {
    let hostId: String
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model
    @State private var confirmsUnpair = false

    var body: some View {
        if let host = model.pairedHosts.first(where: { $0.hostId == hostId }) {
            form(host)
        } else {
            // When the cloud link was turned off on another device, the error says so.
            ContentUnavailableView(model.actionError ?? L10n.computerRemoved, systemImage: "desktopcomputer")
        }
    }

    private func form(_ host: PairedHostConfig) -> some View {
        let isActive = model.activeHostId == hostId
        return Form {
            if !isActive {
                Section {
                    Button(host.isCloud ? L10n.cloudShow : L10n.computerShow) {
                        model.switchHost(hostId)
                        path = []
                    }
                }
            }
            Section {
                FactRow(title: L10n.computerStatus, value: model.connectionText(for: hostId))
                if !host.isCloud {
                    FactRow(
                        title: L10n.computerAddress,
                        value: host.isRelayOnly ? L10n.computerRelayOnly : host.endpointDisplay
                    )
                    if isActive, model.isLive, let power = model.missionState.host.power {
                        FactRow(title: L10n.computerPower, value: powerText(power))
                        if power.awakeGuardActive { Text(L10n.computerKeptAwake) }
                    }
                    FactRow(title: L10n.computerFingerprint, value: host.shortFingerprint)
                    FactRow(title: L10n.computerDeviceId, value: host.deviceId)
                }
            } header: {
                ListTitle(L10n.computerConnection)
            } footer: {
                if host.isCloud { Text(L10n.cloudWatchOnly).foregroundStyle(Color.quietText) }
            }
            if isActive, model.isLive, !host.isCloud { permissions }
            Section {
                Button(host.isCloud ? L10n.cloudRemove : L10n.computerUnpair, role: .destructive) { confirmsUnpair = true }
                    .foregroundStyle(Color.stateFailed)
            }
        }
        .textSelection(.enabled)
        .navigationTitle(host.hostName)
        .navigationBarTitleDisplayMode(.inline)
        .alert(
            host.isCloud ? L10n.cloudRemoveTitle : L10n.computerUnpairTitle(host.hostName),
            isPresented: $confirmsUnpair
        ) {
            Button(host.isCloud ? L10n.cloudRemoveConfirm : L10n.computerUnpairConfirm, role: .destructive) {
                path = model.pairedHosts.count > 1 ? [.settings] : []
                model.unpairHost(hostId)
            }
            Button(L10n.commonCancel, role: .cancel) {}
        } message: {
            Text(host.isCloud ? L10n.cloudRemoveText : L10n.computerUnpairText)
        }
    }

    private var permissions: some View {
        let caps = model.hostCapabilities
        let all: [(String, Bool)] = [
            (L10n.computerCanAnswer, caps.canApprove),
            (L10n.computerCanNotes, caps.steeringEnabled && caps.canSteer),
            (L10n.computerCanReplyOpen, caps.remoteOpenReplyEnabled),
            (L10n.computerCanReply, caps.remoteIdleReplyEnabled),
            (L10n.computerCanPlan, caps.remoteHandoffEnabled),
            (L10n.computerCanScreenshot, caps.inboxEnabled),
            (L10n.computerCanPreview, caps.filePreviewMode != "off"),
        ]
        return Section {
            ForEach(all, id: \.0) { title, isOn in
                HStack {
                    Text(title)
                    Spacer(minLength: 12)
                    Text(isOn ? L10n.settingsOn : L10n.settingsOff).foregroundStyle(Color.quietText)
                }
                .accessibilityElement(children: .combine)
            }
        } header: {
            ListTitle(L10n.computerThisPhoneCan)
        } footer: {
            Text(L10n.computerCanFooter).foregroundStyle(Color.quietText)
        }
    }

    private func powerText(_ power: HostPowerState) -> String {
        if power.onAc { return L10n.computerPowerPlugged }
        guard let percent = power.batteryPct?.intValue else { return L10n.computerPowerBattery }
        return L10n.computerPowerBatteryPercent(percent)
    }
}
