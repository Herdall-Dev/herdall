#if DEBUG
if Harness.isRequested {
    MainActor.assumeIsolated { Harness.run() }
} else {
    HerdallMacApp.main()
}
#else
HerdallMacApp.main()
#endif
