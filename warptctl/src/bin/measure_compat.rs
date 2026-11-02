#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    warptctl::client::run_measure_compat().await
}
