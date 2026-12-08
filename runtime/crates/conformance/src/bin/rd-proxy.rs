use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use clap::Parser;
use rustydream_conformance::{
    CORPUS_FORMAT_VERSION, Capture, CaptureManifest, Direction, TransportChunk,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Mutex,
};

#[derive(Debug, Parser)]
#[command(about = "Record one BYOND TCP session through a research proxy")]
struct Args {
    #[arg(long)]
    listen: SocketAddr,
    #[arg(long)]
    upstream: SocketAddr,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    probe: String,
    #[arg(long, default_value = "516.1687")]
    client_version: String,
    #[arg(long, default_value = "516.1687")]
    server_version: String,
    #[arg(long, default_value = "unknown")]
    cache_state: String,
    /// Stop recording and write the capture after this many seconds.
    #[arg(long)]
    duration_seconds: Option<u64>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let listener = TcpListener::bind(args.listen).await?;
    eprintln!("capture proxy listening on {}", args.listen);
    let (client, peer) = listener.accept().await?;
    let server = TcpStream::connect(args.upstream)
        .await
        .with_context(|| format!("connect upstream {}", args.upstream))?;
    eprintln!("recording {peer} -> {}", args.upstream);

    let (client_read, client_write) = client.into_split();
    let (server_read, server_write) = server.into_split();
    let chunks = Arc::new(Mutex::new(Vec::new()));
    let sequence = Arc::new(AtomicU64::new(0));

    let mut client_to_server = tokio::spawn(pump(
        client_read,
        server_write,
        Direction::ClientToServer,
        Arc::clone(&chunks),
        Arc::clone(&sequence),
    ));
    let mut server_to_client = tokio::spawn(pump(
        server_read,
        client_write,
        Direction::ServerToClient,
        Arc::clone(&chunks),
        Arc::clone(&sequence),
    ));
    let duration = async {
        match args.duration_seconds {
            Some(seconds) => tokio::time::sleep(std::time::Duration::from_secs(seconds)).await,
            None => std::future::pending::<()>().await,
        }
    };
    tokio::pin!(duration);
    tokio::select! {
        result = &mut client_to_server => {
            report_end(result);
            server_to_client.abort();
            let _ = server_to_client.await;
        }
        result = &mut server_to_client => {
            report_end(result);
            client_to_server.abort();
            let _ = client_to_server.await;
        }
        () = &mut duration => {
            client_to_server.abort();
            server_to_client.abort();
            let _ = client_to_server.await;
            let _ = server_to_client.await;
        }
    }

    let mut capture = Capture {
        manifest: CaptureManifest {
            format_version: CORPUS_FORMAT_VERSION,
            probe: args.probe,
            client_version: args.client_version,
            server_version: args.server_version,
            cache_state: args.cache_state,
            upstream: args.upstream.to_string(),
        },
        chunks: Arc::try_unwrap(chunks)
            .map_err(|_| anyhow::anyhow!("capture still has owners"))?
            .into_inner(),
    };
    capture.normalize();
    capture.validate()?;
    let json = serde_json::to_vec_pretty(&capture)?;
    std::fs::write(&args.output, json)
        .with_context(|| format!("write {}", args.output.display()))?;
    eprintln!(
        "wrote {} chunks to {}",
        capture.chunks.len(),
        args.output.display()
    );
    Ok(())
}

/// A stream that ends in an error (the client killed mid-write) still ends the recording: what was captured is written.
fn report_end(result: std::result::Result<Result<()>, tokio::task::JoinError>) {
    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => eprintln!("stream ended with an error: {error:#}"),
        Err(error) => eprintln!("stream task failed: {error}"),
    }
}

async fn pump<R, W>(
    mut reader: R,
    mut writer: W,
    direction: Direction,
    chunks: Arc<Mutex<Vec<TransportChunk>>>,
    sequence: Arc<AtomicU64>,
) -> Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let length = match reader.read(&mut buffer).await {
            Ok(length) => length,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::BrokenPipe
                ) =>
            {
                let _ = writer.shutdown().await;
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        };
        if length == 0 {
            writer.shutdown().await?;
            return Ok(());
        }
        writer.write_all(&buffer[..length]).await?;
        let unix_time_ns = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        chunks.lock().await.push(TransportChunk {
            sequence: sequence.fetch_add(1, Ordering::Relaxed),
            unix_time_ns,
            direction,
            bytes_hex: hex::encode(&buffer[..length]),
        });
    }
}
