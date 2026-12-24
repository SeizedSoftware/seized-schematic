//! HTTPS for the server (ECA-013, ADR-0199): the certificate and its key from a key store
//! file, as the usual tools for requesting a certificate write them.

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{ConnectInfo, Request, connect_info::Connected};
use axum::middleware::Next;
use axum::response::Response;
use axum::serve::IncomingStream;
use p12_keystore::{KeyStore, Pkcs12ImportPolicy};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::rustls::{self, ServerConfig, pki_types};
use tokio_rustls::{TlsAcceptor, server::TlsStream};

/// Where the server answers over HTTPS, and with which certificate.
#[derive(Clone, PartialEq, Eq)]
pub struct Https {
    /// `host:port`; port 0 for any free one.
    pub addr: String,
    /// A PKCS#12 key store (`.p12`, `.pfx`, or a `keytool` store of that type) holding the
    /// certificate with its chain and its private key.
    pub key_store: PathBuf,
    pub password: String,
}

impl std::fmt::Debug for Https {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Https")
            .field("addr", &self.addr)
            .field("key_store", &self.key_store)
            .finish_non_exhaustive()
    }
}

/// How long a connection may take to agree on its encryption.
const HANDSHAKE: Duration = Duration::from_secs(10);

/// The connections agreed on and not yet served.
const WAITING: usize = 64;

/// The TLS side of a server with the certificate of `store`.
pub fn config(store: &Path, password: &str) -> Result<ServerConfig, String> {
    let at = |e: &dyn std::fmt::Display| format!("{}: {e}", store.display());
    let data = std::fs::read(store).map_err(|e| at(&e))?;
    let keys = KeyStore::from_pkcs12(&data, password, Pkcs12ImportPolicy::Strict).map_err(|e| {
        at(&format!(
            "the key store does not open ({e}); check its password"
        ))
    })?;
    let (_, chain) = keys
        .private_key_chain()
        .ok_or_else(|| at(&"the key store holds no certificate with its private key"))?;
    let certs = chain
        .certs()
        .iter()
        .map(|c| pki_types::CertificateDer::from(c.as_der().to_vec()))
        .collect();
    let key = pki_types::PrivatePkcs8KeyDer::from(chain.key().as_der().to_vec());
    // The provider is named: with two of them in the program, none is the default.
    ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(certs, key.into())
        .map_err(|e| at(&e))
}

/// Connections with their encryption agreed on. Each agrees in a task of its own, so that one
/// that says nothing keeps no other waiting.
pub struct Listener {
    ready: mpsc::Receiver<(TlsStream<TcpStream>, SocketAddr)>,
    addr: SocketAddr,
}

impl Listener {
    pub async fn bind(https: &Https) -> Result<Listener, String> {
        let acceptor = TlsAcceptor::from(Arc::new(config(&https.key_store, &https.password)?));
        let listener = TcpListener::bind(&https.addr)
            .await
            .map_err(|e| format!("{}: {e}", https.addr))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let (tx, ready) = mpsc::channel(WAITING);
        tokio::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    a = listener.accept() => a,
                    // The server is shutting down.
                    () = tx.closed() => return,
                };
                let Ok((stream, from)) = accepted else {
                    // Out of file handles, say: others may close theirs.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                let (acceptor, tx) = (acceptor.clone(), tx.clone());
                tokio::spawn(async move {
                    if let Ok(Ok(s)) =
                        tokio::time::timeout(HANDSHAKE, acceptor.accept(stream)).await
                    {
                        let _ = tx.send((s, from)).await;
                    }
                });
            }
        });
        Ok(Listener { ready, addr })
    }
}

impl axum::serve::Listener for Listener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.ready.recv().await {
            Some(c) => c,
            // The accepting task ends only with its runtime.
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        Ok(self.addr)
    }
}

/// Whom a connection of [`Listener`] came from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Peer(SocketAddr);

impl Connected<IncomingStream<'_, Listener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, Listener>) -> Peer {
        Peer(*stream.remote_addr())
    }
}

/// Names the caller of a request as the unencrypted listener does, where the handlers look.
pub(crate) async fn peer(
    ConnectInfo(Peer(from)): ConnectInfo<Peer>,
    mut request: Request,
    next: Next,
) -> Response {
    request.extensions_mut().insert(ConnectInfo(from));
    next.run(request).await
}
