//! Reference proof resolver for the Civic Proof protocol.
//!
//! A resolver lets markers stay short: it stores the sealed proof a marker refers to.
//! It is designed to know as little as possible:
//!
//! * It stores opaque ciphertext under a lookup identifier. Both are derived from the
//!   marker's secret, which the resolver never receives, so it cannot read issuer,
//!   claim, digest or dates, and cannot test guesses of message texts.
//! * Entries are write-once. A proof cannot be replaced after publication.
//! * The signer can delete an entry with a token chosen at upload. Deleted identifiers
//!   stay reserved so nobody else can attach a different proof to an old marker.
//! * It records the UTC day an entry was first stored and nothing finer. It writes no
//!   access log and never records client addresses.
//!
//! API:
//!
//! * `PUT /v1/proofs/{lookup_id}` – body: sealed proof. Optional header
//!   `X-Delete-Token-Hash: base64url(SHA-256(token))`. `201`, or `409` if taken.
//! * `GET /v1/proofs/{lookup_id}` – `200` with the sealed proof and `X-Stored-On`,
//!   `404` if unknown, `410` if withdrawn by the signer.
//! * `DELETE /v1/proofs/{lookup_id}` – header `X-Delete-Token: token`. `204`.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use civic_proof_core::seal::{is_lookup_id, MAX_SEALED_BYTES};
use civic_proof_core::{b64, Date};
use clap::Parser;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use subtle::ConstantTimeEq;
use tower_http::cors::{Any, CorsLayer};

const STORED_ON: HeaderName = HeaderName::from_static("x-stored-on");
const DELETE_TOKEN: HeaderName = HeaderName::from_static("x-delete-token");
const DELETE_TOKEN_HASH: HeaderName = HeaderName::from_static("x-delete-token-hash");

#[derive(Parser)]
#[command(version, about = "Civic Proof reference resolver: write-once storage of sealed proofs (prototype)")]
struct Cli {
    /// Address to listen on.
    #[arg(long, env = "CIVIC_PROOF_RESOLVER_LISTEN", default_value = "127.0.0.1:8788")]
    listen: SocketAddr,
    /// Append-only data file. Without it, proofs are kept in memory only.
    #[arg(long, env = "CIVIC_PROOF_RESOLVER_DATA")]
    data_file: Option<PathBuf>,
    /// Maximum number of stored entries.
    #[arg(long, default_value_t = 1_000_000)]
    max_entries: usize,
}

/// One line of the append-only data file.
#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Record {
    Put {
        id: String,
        sealed: String,
        stored_on: Date,
        delete_hash: Option<String>,
    },
    Del {
        id: String,
    },
}

enum Entry {
    Stored {
        sealed: Vec<u8>,
        stored_on: Date,
        delete_hash: Option<[u8; 32]>,
    },
    /// Deleted by the signer; the identifier stays reserved.
    Withdrawn,
}

struct Store {
    entries: HashMap<String, Entry>,
    file: Option<std::fs::File>,
    max_entries: usize,
}

impl Store {
    fn apply(&mut self, record: &Record) {
        match record {
            Record::Put {
                id,
                sealed,
                stored_on,
                delete_hash,
            } => {
                let (Ok(sealed), true) = (b64::decode(sealed), is_lookup_id(id)) else {
                    return;
                };
                let delete_hash = delete_hash.as_deref().and_then(|h| b64::decode_array(h).ok());
                self.entries.entry(id.clone()).or_insert(Entry::Stored {
                    sealed,
                    stored_on: *stored_on,
                    delete_hash,
                });
            }
            Record::Del { id } => {
                self.entries.insert(id.clone(), Entry::Withdrawn);
            }
        }
    }

    fn persist(&mut self, record: &Record) -> std::io::Result<()> {
        if let Some(file) = &mut self.file {
            let mut line = serde_json::to_vec(record).expect("serializable");
            line.push(b'\n');
            file.write_all(&line)?;
            file.sync_data()?;
        }
        Ok(())
    }
}

type Shared = Arc<Mutex<Store>>;

fn open_store(cli: &Cli) -> std::io::Result<Store> {
    let mut store = Store {
        entries: HashMap::new(),
        file: None,
        max_entries: cli.max_entries,
    };
    if let Some(path) = &cli.data_file {
        if let Ok(existing) = std::fs::read_to_string(path) {
            for line in existing.lines().filter(|l| !l.trim().is_empty()) {
                match serde_json::from_str::<Record>(line) {
                    Ok(record) => store.apply(&record),
                    Err(e) => eprintln!("skipping unreadable record in {}: {e}", path.display()),
                }
            }
        }
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        store.file = Some(std::fs::OpenOptions::new().create(true).append(true).open(path)?);
    }
    Ok(store)
}

fn app(store: Shared) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/v1/proofs/{id}", get(fetch).put(publish).delete(withdraw))
        .layer(DefaultBodyLimit::max(MAX_SEALED_BYTES))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([Method::GET, Method::PUT, Method::DELETE])
                .allow_headers([header::CONTENT_TYPE, DELETE_TOKEN, DELETE_TOKEN_HASH])
                .expose_headers([STORED_ON]),
        )
        .with_state(store)
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let store = open_store(&cli).unwrap_or_else(|e| {
        eprintln!("cannot open data file: {e}");
        std::process::exit(2);
    });
    eprintln!(
        "civic-proof-resolver listening on http://{} ({} entries, {})",
        cli.listen,
        store.entries.len(),
        if store.file.is_some() { "persistent" } else { "in memory only" }
    );
    let listener = tokio::net::TcpListener::bind(cli.listen).await.unwrap_or_else(|e| {
        eprintln!("cannot listen on {}: {e}", cli.listen);
        std::process::exit(2);
    });
    axum::serve(listener, app(Arc::new(Mutex::new(store))))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server");
}

fn error(status: StatusCode, error: &str) -> Response {
    (status, Json(json!({ "error": error }))).into_response()
}

async fn index() -> Json<serde_json::Value> {
    Json(json!({
        "service": "civic-proof-resolver",
        "protocol": 1,
        "stores": "sealed proofs only; no access logs",
    }))
}

async fn fetch(State(store): State<Shared>, Path(id): Path<String>) -> Response {
    let store = store.lock().expect("lock");
    match store.entries.get(&id) {
        Some(Entry::Stored { sealed, stored_on, .. }) => (
            [
                (header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream")),
                // Short-lived caching reduces repeat lookups without pinning withdrawn proofs for long.
                (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=600")),
                (STORED_ON, HeaderValue::from_str(&stored_on.to_string()).expect("date is ascii")),
            ],
            sealed.clone(),
        )
            .into_response(),
        Some(Entry::Withdrawn) => error(StatusCode::GONE, "withdrawn"),
        None => error(StatusCode::NOT_FOUND, "not_found"),
    }
}

async fn publish(State(store): State<Shared>, Path(id): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_lookup_id(&id) || body.is_empty() || body.len() > MAX_SEALED_BYTES {
        return error(StatusCode::BAD_REQUEST, "invalid_request");
    }
    let delete_hash = match headers.get(DELETE_TOKEN_HASH) {
        None => None,
        Some(value) => match value.to_str().ok().and_then(|v| b64::decode_array::<32>(v).ok()) {
            Some(hash) => Some(hash),
            None => return error(StatusCode::BAD_REQUEST, "invalid_delete_token_hash"),
        },
    };
    let mut store = store.lock().expect("lock");
    if store.entries.contains_key(&id) {
        return error(StatusCode::CONFLICT, "exists");
    }
    if store.entries.len() >= store.max_entries {
        return error(StatusCode::INSUFFICIENT_STORAGE, "full");
    }
    let stored_on = Date::today_utc();
    let record = Record::Put {
        id: id.clone(),
        sealed: b64::encode(&body),
        stored_on,
        delete_hash: delete_hash.map(b64::encode),
    };
    if store.persist(&record).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "storage_failure");
    }
    store.entries.insert(
        id,
        Entry::Stored {
            sealed: body.to_vec(),
            stored_on,
            delete_hash,
        },
    );
    (StatusCode::CREATED, Json(json!({ "stored_on": stored_on }))).into_response()
}

async fn withdraw(State(store): State<Shared>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let Some(token) = headers.get(DELETE_TOKEN).and_then(|v| v.to_str().ok()) else {
        return error(StatusCode::FORBIDDEN, "delete_token_required");
    };
    let presented: [u8; 32] = Sha256::digest(token.as_bytes()).into();
    let mut store = store.lock().expect("lock");
    match store.entries.get(&id) {
        None => error(StatusCode::NOT_FOUND, "not_found"),
        Some(Entry::Withdrawn) => StatusCode::NO_CONTENT.into_response(),
        Some(Entry::Stored { delete_hash, .. }) => {
            let allowed = delete_hash.is_some_and(|expected| bool::from(expected.ct_eq(&presented)));
            if !allowed {
                return error(StatusCode::FORBIDDEN, "wrong_delete_token");
            }
            if store.persist(&Record::Del { id: id.clone() }).is_err() {
                return error(StatusCode::INTERNAL_SERVER_ERROR, "storage_failure");
            }
            store.entries.insert(id, Entry::Withdrawn);
            StatusCode::NO_CONTENT.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use tower::ServiceExt;

    const ID: &str = "j3EHm65beAVu8jcRViNLjQ";
    const OTHER_ID: &str = "AAAAAAAAAAAAAAAAAAAAAA";

    fn store(max_entries: usize, file: Option<std::fs::File>) -> Shared {
        Arc::new(Mutex::new(Store {
            entries: HashMap::new(),
            file,
            max_entries,
        }))
    }

    fn token_hash(token: &str) -> String {
        b64::encode(Sha256::digest(token.as_bytes()))
    }

    async fn call(store: &Shared, method: Method, id: &str, headers: &[(&HeaderName, &str)], body: &[u8]) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut request = Request::builder().method(method).uri(format!("/v1/proofs/{id}"));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = app(store.clone()).oneshot(request.body(Body::from(body.to_vec())).unwrap()).await.unwrap();
        let (parts, body) = response.into_parts();
        (parts.status, parts.headers, to_bytes(body, usize::MAX).await.unwrap().to_vec())
    }

    #[tokio::test]
    async fn stores_once_and_returns_the_same_bytes() {
        let store = store(10, None);
        assert_eq!(call(&store, Method::GET, ID, &[], b"").await.0, StatusCode::NOT_FOUND);

        assert_eq!(call(&store, Method::PUT, ID, &[], b"sealed bytes").await.0, StatusCode::CREATED);
        let (status, headers, body) = call(&store, Method::GET, ID, &[], b"").await;
        assert_eq!((status, body.as_slice()), (StatusCode::OK, b"sealed bytes".as_slice()));
        // The storage day, and nothing finer.
        assert_eq!(headers[&STORED_ON].to_str().unwrap(), Date::today_utc().to_string());

        // Write-once: a second upload cannot replace the proof.
        assert_eq!(call(&store, Method::PUT, ID, &[], b"something else").await.0, StatusCode::CONFLICT);
        assert_eq!(call(&store, Method::GET, ID, &[], b"").await.2, b"sealed bytes");
    }

    #[tokio::test]
    async fn rejects_malformed_uploads() {
        let store = store(10, None);
        for bad_id in ["short", "j3EHm65beAVu8jcRViNLjQA", "j3EHm65beAVu8jcRViNLjR", "j3EHm65beAVu8jcRViNLj="] {
            assert_eq!(call(&store, Method::PUT, bad_id, &[], b"x").await.0, StatusCode::BAD_REQUEST, "{bad_id}");
        }
        assert_eq!(call(&store, Method::PUT, ID, &[], b"").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(
            call(&store, Method::PUT, ID, &[(&DELETE_TOKEN_HASH, "not a hash")], b"x").await.0,
            StatusCode::BAD_REQUEST
        );
        let too_large = vec![0u8; MAX_SEALED_BYTES + 1];
        assert_eq!(call(&store, Method::PUT, ID, &[], &too_large).await.0, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(call(&store, Method::PUT, ID, &[], &too_large[..MAX_SEALED_BYTES]).await.0, StatusCode::CREATED);
    }

    #[tokio::test]
    async fn only_the_token_holder_can_withdraw_and_the_slot_stays_reserved() {
        let store = store(10, None);
        let hash = token_hash("the signer's token");
        assert_eq!(
            call(&store, Method::PUT, ID, &[(&DELETE_TOKEN_HASH, &hash)], b"sealed").await.0,
            StatusCode::CREATED
        );
        // An entry uploaded without a token hash can never be deleted.
        assert_eq!(call(&store, Method::PUT, OTHER_ID, &[], b"permanent").await.0, StatusCode::CREATED);

        assert_eq!(call(&store, Method::DELETE, ID, &[], b"").await.0, StatusCode::FORBIDDEN);
        assert_eq!(
            call(&store, Method::DELETE, ID, &[(&DELETE_TOKEN, "a guess")], b"").await.0,
            StatusCode::FORBIDDEN
        );
        // Knowing the stored hash is not knowing the token.
        assert_eq!(call(&store, Method::DELETE, ID, &[(&DELETE_TOKEN, &hash)], b"").await.0, StatusCode::FORBIDDEN);
        assert_eq!(
            call(&store, Method::DELETE, OTHER_ID, &[(&DELETE_TOKEN, "anything")], b"").await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(call(&store, Method::GET, ID, &[], b"").await.0, StatusCode::OK);

        assert_eq!(
            call(&store, Method::DELETE, ID, &[(&DELETE_TOKEN, "the signer's token")], b"").await.0,
            StatusCode::NO_CONTENT
        );
        let (status, _, body) = call(&store, Method::GET, ID, &[], b"").await;
        assert_eq!(status, StatusCode::GONE);
        assert!(!String::from_utf8_lossy(&body).contains("sealed"));
        // Nothing else can ever be attached to the old marker.
        assert_eq!(call(&store, Method::PUT, ID, &[], b"replacement").await.0, StatusCode::CONFLICT);
        assert_eq!(call(&store, Method::GET, OTHER_ID, &[], b"").await.2, b"permanent");
        assert_eq!(
            call(&store, Method::DELETE, "unknownunknownunknownAA", &[(&DELETE_TOKEN, "x")], b"").await.0,
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn refuses_uploads_when_full() {
        let store = store(1, None);
        assert_eq!(call(&store, Method::PUT, ID, &[], b"one").await.0, StatusCode::CREATED);
        assert_eq!(call(&store, Method::PUT, OTHER_ID, &[], b"two").await.0, StatusCode::INSUFFICIENT_STORAGE);
    }

    #[tokio::test]
    async fn data_file_restores_proofs_and_withdrawals_and_holds_no_client_data() {
        let path = std::env::temp_dir().join(format!("civic-proof-resolver-test-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let cli = Cli {
            listen: "127.0.0.1:0".parse().unwrap(),
            data_file: Some(path.clone()),
            max_entries: 10,
        };
        let hash = token_hash("token");
        {
            let store: Shared = Arc::new(Mutex::new(open_store(&cli).unwrap()));
            assert_eq!(
                call(&store, Method::PUT, ID, &[(&DELETE_TOKEN_HASH, &hash)], b"kept").await.0,
                StatusCode::CREATED
            );
            assert_eq!(
                call(&store, Method::PUT, OTHER_ID, &[(&DELETE_TOKEN_HASH, &hash)], b"withdrawn later").await.0,
                StatusCode::CREATED
            );
            assert_eq!(
                call(&store, Method::DELETE, OTHER_ID, &[(&DELETE_TOKEN, "token")], b"").await.0,
                StatusCode::NO_CONTENT
            );
        }

        // Every record is an identifier, ciphertext, a day and a token hash: no
        // address, user agent or time of day.
        let written = std::fs::read_to_string(&path).unwrap();
        for line in written.lines() {
            let record: serde_json::Value = serde_json::from_str(line).unwrap();
            let mut keys: Vec<&str> = record.as_object().unwrap().keys().map(String::as_str).collect();
            keys.sort_unstable();
            assert!(keys == ["delete_hash", "id", "op", "sealed", "stored_on"] || keys == ["id", "op"], "{keys:?}");
        }

        let store: Shared = Arc::new(Mutex::new(open_store(&cli).unwrap()));
        assert_eq!(call(&store, Method::GET, ID, &[], b"").await.2, b"kept");
        assert_eq!(call(&store, Method::GET, OTHER_ID, &[], b"").await.0, StatusCode::GONE);
        assert_eq!(
            call(&store, Method::DELETE, ID, &[(&DELETE_TOKEN, "token")], b"").await.0,
            StatusCode::NO_CONTENT
        );
        std::fs::remove_file(&path).unwrap();
    }
}
