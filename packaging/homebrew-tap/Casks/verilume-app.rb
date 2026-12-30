# Verilume.app for the Applications folder, with verilume-cli on the PATH. The tap's update
# workflow keeps `version` and the checksums at the latest release.
cask "verilume-app" do
  arch arm: "arm64", intel: "x64"

  version "0.27.0"
  sha256 arm:   "965923715f45a107f7a51fbfa1e2b9f8cb1181aec811e4903eb8d48faf042372",
         intel: "5631259ea2f154d051220649e29bbfcb29d6e4477b84e89d1b876ddd3b42c98f"

  url "https://github.com/guangzhuwu/Verilume/releases/download/v#{version}/verilume-macos-#{arch}.app.zip"
  name "Verilume"
  desc "Text editor for huge files that never loads them into memory"
  homepage "https://guangzhuwu.github.io/Verilume/"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on macos: ">= :big_sur"

  app "Verilume.app"
  binary "#{appdir}/Verilume.app/Contents/MacOS/verilume-cli"

  zap trash: "~/Library/Application Support/Verilume"

  caveats <<~EOS
    Verilume is not signed. If macOS refuses to open it, run once:
      xattr -dr com.apple.quarantine "#{appdir}/Verilume.app"
    Or install the command-line build instead, which macOS opens without asking:
      brew install guangzhuwu/tap/verilume
  EOS
end
