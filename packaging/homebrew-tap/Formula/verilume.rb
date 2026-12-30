# verilume and verilume-cli from the release binaries, for macOS and Linux. Homebrew does not
# quarantine a formula's downloads, so macOS opens them without the unsigned-app warning. The
# tap's update workflow keeps `version` and the checksums at the latest release.
class Verilume < Formula
  desc "Text editor for huge files that never loads them into memory"
  homepage "https://guangzhuwu.github.io/Verilume/"
  version "0.27.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/guangzhuwu/Verilume/releases/download/v#{version}/verilume-macos-arm64.tar.gz"
      sha256 "d899e09c2abd7f61ee52f26562a1e0d9de7d00c31377be4022b7ac8ea59236a6"
    end
    on_intel do
      url "https://github.com/guangzhuwu/Verilume/releases/download/v#{version}/verilume-macos-x64.tar.gz"
      sha256 "5ebd4018a281ebbb14cc82bcb573d9da8fa857bec5416233c00943c3278e067b"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/guangzhuwu/Verilume/releases/download/v#{version}/verilume-linux-x64.tar.gz"
      sha256 "f5edac18b2e4a329f5b71688d6421a26ef94be780e40b4e4e4f5cd76dbe32a2b"
    end
  end

  livecheck do
    url :stable
    strategy :github_latest
  end

  def install
    bin.install "verilume", "verilume-cli"
    doc.install "README.md", "FEATURES.md", "USAGE.md"
  end

  test do
    (testpath/"app.log").write "2024-05-01 10:00:00 INFO a\n2024-05-01 10:00:01 ERROR b\n"
    assert_equal "1", shell_output("#{bin}/verilume-cli count ERROR #{testpath}/app.log").strip
  end
end
