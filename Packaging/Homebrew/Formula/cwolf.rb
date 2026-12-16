class Cwolf < Formula
  desc "Dual-pane terminal file manager with Vim-style controls and media previews"
  homepage "https://github.com/max-wolf-cpp/commander-wolf"
  url "https://github.com/max-wolf-cpp/commander-wolf/releases/download/v0.2.0/commander-wolf-0.2.0-macos-arm64.tar.gz"
  sha256 "3b7823646def02f63dcdd744f47b07eaae25a0e3f44e363a3878f9cc85621961"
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
