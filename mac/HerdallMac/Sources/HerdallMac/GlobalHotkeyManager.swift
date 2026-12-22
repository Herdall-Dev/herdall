import Carbon.HIToolbox
import Foundation

/// Zero-TCC global hotkey manager using Carbon `RegisterEventHotKey` (works without Accessibility
/// permissions). Default shortcut: `⌘⇧H` ("Jump to Next Waiting/Active Agent").
@MainActor
final class GlobalHotkeyManager {
    private static let signature: OSType = 0x4852444C // 'HRDL'
    private static let hotKeyID: UInt32 = 1

    private var hotKeyRef: EventHotKeyRef?
    private var eventHandlerRef: EventHandlerRef?
    private var onTrigger: (() -> Void)?

    private static weak var activeInstance: GlobalHotkeyManager?

    func setEnabled(_ enabled: Bool, onTrigger: @escaping () -> Void) {
        self.onTrigger = onTrigger
        if enabled {
            registerIfNeeded()
        } else {
            unregister()
        }
    }

    func unregister() {
        if let hk = hotKeyRef {
            UnregisterEventHotKey(hk)
            hotKeyRef = nil
        }
        if let handler = eventHandlerRef {
            RemoveEventHandler(handler)
            eventHandlerRef = nil
        }
        if Self.activeInstance === self {
            Self.activeInstance = nil
        }
    }

    private func registerIfNeeded() {
        guard hotKeyRef == nil else { return }
        Self.activeInstance = self

        var eventSpec = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        let callback: EventHandlerUPP = { _, event, _ in
            guard let event else { return noErr }
            var hkID = EventHotKeyID()
            let status = GetEventParameter(
                event,
                EventParamName(kEventParamDirectObject),
                EventParamType(typeEventHotKeyID),
                nil,
                MemoryLayout<EventHotKeyID>.size,
                nil,
                &hkID
            )
            if status == noErr && hkID.signature == GlobalHotkeyManager.signature && hkID.id == GlobalHotkeyManager.hotKeyID {
                Task { @MainActor in
                    GlobalHotkeyManager.activeInstance?.onTrigger?()
                }
            }
            return noErr
        }

        let installStatus = InstallEventHandler(
            GetApplicationEventTarget(),
            callback,
            1,
            &eventSpec,
            nil,
            &eventHandlerRef
        )
        guard installStatus == noErr else { return }

        let id = EventHotKeyID(signature: Self.signature, id: Self.hotKeyID)
        // ⌘⇧H (kVK_ANSI_H = 0x04)
        let modifiers = UInt32(cmdKey | shiftKey)
        var ref: EventHotKeyRef?
        let regStatus = RegisterEventHotKey(
            UInt32(kVK_ANSI_H),
            modifiers,
            id,
            GetApplicationEventTarget(),
            0,
            &ref
        )
        if regStatus == noErr {
            hotKeyRef = ref
        } else {
            unregister()
        }
    }

    deinit {
        if let hk = hotKeyRef {
            UnregisterEventHotKey(hk)
        }
        if let handler = eventHandlerRef {
            RemoveEventHandler(handler)
        }
    }
}
