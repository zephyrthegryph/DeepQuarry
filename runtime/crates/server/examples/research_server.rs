use std::net::SocketAddr;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let bind: SocketAddr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:17778".to_owned())
        .parse()?;
    tracing_subscriber::fmt().init();
    rustydream_server::serve(bind).await
}
