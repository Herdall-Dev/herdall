# Homebrew Cask for Herdall (published to Herdall-Dev/homebrew-tap/Casks/herdall.rb).
cask "herdall" do
  version "1.7.0"
  sha256 "b8860f61a8642efb92983a5f2821e0cec5e54d4663519e2026057daed4b74b51"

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
