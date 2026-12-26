# Homebrew Cask for Herdall (published to Herdall-Dev/homebrew-tap/Casks/herdall.rb).
cask "herdall" do
  version "1.1.0"
  sha256 "bba0833b2a1a26ea57622d3b61983d0e88c46a279e354065c879ed191441cdcc"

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

  # Takes Herdall's hooks and plugins out of the agents before its folder goes.
  zap script: {
        executable:   "/bin/sh",
        args:         [
          "-c", "[ ! -x \"$1\" ] || exec \"$1\" uninstall-hooks", "sh", "#{Dir.home}/.herdall/bin/herdall"
        ],
        must_succeed: false,
      },
      trash:  [
        "~/.herdall",
        "~/Library/LaunchAgents/dev.herdall.daemon.plist",
        "~/Library/Preferences/dev.herdall.mac.plist",
      ]
end
