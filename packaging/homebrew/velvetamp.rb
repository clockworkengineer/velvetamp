cask "velvetamp" do
  version "0.3.0"
  sha256 :no_check # Replace with SHA-256 of the published v0.3.0 DMG

  url "https://github.com/clockworkengineer/velvetamp/releases/download/v#{version}/VelvetAmp-#{version}-macos-universal.dmg"
  name "VelvetAmp"
  desc "Sleek native Rust MPEG and audio player with 10-band EQ, FFT visualizer, and Music Library"
  homepage "https://github.com/clockworkengineer/velvetamp"

  livecheck do
    url :url
    strategy :github_latest
  end

  app "VelvetAmp.app"

  zap trash: [
    "~/Library/Application Support/velvetamp",
    "~/Library/Preferences/io.velvetamp.player.plist",
  ]
end
