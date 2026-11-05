class Warptctl < Formula
  desc "Node-level power measurement daemon and CLI for Warpt"
  homepage "https://github.com/earthframe/warpt-daemon"
  url "https://github.com/earthframe/warpt-daemon/archive/refs/tags/v0.2.0.tar.gz"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"
  license "MIT"
  head "https://github.com/earthframe/warpt-daemon.git", branch: "main"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args(path: "warptctl"), "--bin", "warptctl"
    bin.install_symlink "warptctl" => "powermeasure"
    bin.install_symlink "warptctl" => "warpt-power-daemon"
    bin.install_symlink "warptctl" => "power-client"
  end

  def post_install
    (etc/"warpt").mkpath
    config_file = etc/"warpt/config.toml"
    unless config_file.exist?
      config_file.write <<~EOS
        [daemon]
        addr = "127.0.0.1:8088"
        sample_interval_ms = 1000
        mask_hostname = true

        [fleet]
        push_enabled = false
        allow_remote_policy = true
      EOS
      config_file.chmod 0640
    end
  end

  def caveats
    <<~EOS
      warptctl measures hardware power consumption on this node.

      To run warptctl as a background service:
        brew services start warptctl

      To enroll this node into a fleet aggregator:
        warptctl join --aggregator http://<aggregator-host>:8090 --token <TOKEN>
    EOS
  end

  service do
    run [opt_bin/"warptctl", "daemon"]
    keep_alive true
    log_path var/"log/warptctl.log"
    error_log_path var/"log/warptctl.log"
    environment_variables POWER_DAEMON_ADDR: "127.0.0.1:8088"
  end

  test do
    assert_match "warptctl", shell_output("#{bin}/warptctl --version")
    assert_match "powermeasure", shell_output("#{bin}/powermeasure --help")
    assert_match "power-client", shell_output("#{bin}/power-client --help")
  end
end
