# Homebrew Cask for Herdall (published to Herdall-Dev/homebrew-tap/Casks/herdall.rb).
cask "herdall" do
  version "1.0.0"
  sha256 "5d58fdea105d846888392239ddf46b27b3d0d28f200c0f07a726f56557aa8690"

  url "https://github.com/Herdall-Dev/herdall-releases/releases/download/v#{version}/Herdall-#{version}.dmg"
  name "Herdall"
  desc "Passive mission control & mobile companion for coding agents"
  homepage "https://herdall.dev"

  depends_on macos: :sonoma
  depends_on arch: :arm64

  app "Herdall.app"
  binary "#{appdir}/Herdall.app/Contents/Helpers/herdall"

  uninstall launchctl: "dev.herdall.daemon",
            quit:      "dev.herdall.mac"

  zap trash: [
    "~/.herdall",
    "~/Library/LaunchAgents/dev.herdall.daemon.plist",
    "~/Library/Preferences/dev.herdall.mac.plist",
  ]
end
