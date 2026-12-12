class Cwolf < Formula
  desc "Dual-pane terminal file manager with Vim-style controls and media previews"
  homepage "https://github.com/max-wolf-cpp/commander-wolf"
  url "https://github.com/max-wolf-cpp/commander-wolf/releases/download/v0.1.1/commander-wolf-0.1.1-macos-arm64.tar.gz"
  sha256 "5344f64a3dd0f70468c4e18654710c7ba48bb64eb07d841cfeeb760978341ba7"
  license "MIT"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  # Preserve the signed release and its executable-relative library layout.
  preserve_rpath
  skip_clean "libexec"

  def install
    libexec.install Dir["*"]
    # Keep Homebrew's automatic metafile installation from moving the payload license.
    prefix.install_symlink libexec/"LICENSE"
    bin.write_exec_script libexec/"cwolf"
  end

  def caveats
    <<~EOS
      Launch cwolf from a terminal.
      A Nerd Font is recommended for the default icons.
    EOS
  end

  test do
    assert_match "cwolf: usage: cwolf [--clean] [--protocol PROTOCOL] [path]",
                 shell_output("#{bin}/cwolf __package_probe_one__ __package_probe_two__ 2>&1", 1)
  end
end
