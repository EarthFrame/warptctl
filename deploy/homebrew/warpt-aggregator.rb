class WarptAggregator < Formula
  include Language::Python::Virtualenv

  desc "Fleet power telemetry aggregator and dashboard for warptctl"
  homepage "https://github.com/earthframe/warpt-daemon"
  url "https://github.com/earthframe/warpt-daemon/archive/refs/tags/v0.2.0.tar.gz"
  sha256 "0019dfc4b32d63c1392aa264aed2253c1e0c2fb09216f8e2cc269bbfb8bb49b5"
  license "MIT"
  head "https://github.com/earthframe/warpt-daemon.git", branch: "main"

  depends_on "python@3.12"

  def install
    virtualenv_create(libexec, "python3.12")
    system libexec/"bin/pip", "install", *std_pip_args, "./aggregator"
    bin.install_symlink libexec/"bin/warpt-aggregator" => "warpt-aggregator"
    bin.install_symlink libexec/"bin/warpt-aggregator" => "aggregator"
  end

  def caveats
    <<~EOS
      warpt-aggregator collects power telemetry from nodes running `warptctl`.

      To run warpt-aggregator as a background service:
        brew services start warpt-aggregator

      Dashboard will be available at:
        http://localhost:8000

      To enroll a compute node running warptctl into this aggregator:
        warptctl join --aggregator http://<aggregator-host>:8000 --token <TOKEN>
    EOS
  end

  service do
    run [opt_bin/"warpt-aggregator"]
    keep_alive true
    log_path var/"log/warpt-aggregator.log"
    error_log_path var/"log/warpt-aggregator.log"
    environment_variables AGGREGATOR_PORT: "8000"
  end

  test do
    output = shell_output("#{bin}/warpt-aggregator --help 2>&1", 2)
    assert_match "aggregator", output
  end
end
