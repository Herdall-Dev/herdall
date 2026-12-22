# Homebrew Cask for Herdall (published to Herdall-Dev/homebrew-tap/Casks/herdall.rb).
cask "herdall" do
  version "0.8.2"
  sha256 "9c8b7fc6a1e0b5225885e7c54cf50faaf3216b6e903ba7b37451ad3c6f15710b"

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
