use keyala_server::{build_app, Config};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let cfg = Config::from_env().unwrap_or_else(|e| {
        eprintln!("configuration error: {e}");
        std::process::exit(1);
    });
    if cfg.vendor_mock {
        tracing::warn!("KEYALA_VENDOR_MOCK=1: upstream calls are faked");
    }
    let app = build_app(cfg).await.unwrap_or_else(|e| {
        // database errors as a bounded reason (their text can quote stored values); the rest are our own messages
        match e.downcast_ref::<sqlx::Error>() {
            Some(d) => eprintln!("startup error: {}", keyala_server::db_reason(d)),
            None => eprintln!("startup error: {e}"),
        }
        std::process::exit(1);
    });
    let port = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(8080);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .expect("bind");
    tracing::info!("listening on :{port}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .expect("serve");
}
