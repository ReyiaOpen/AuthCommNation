//! Two fictional social platforms for demonstrating the protocol.
//!
//! Neither platform knows anything about Civic Proof: they store and render plain
//! text, each in its own way, exactly like an uncooperative real platform would.
//!
//! * **Chirp** (microblog): `<textarea>` composer, posts rendered as one
//!   pre-wrapped text block, posts can be edited after publication.
//! * **Torvet** (forum): rich-text (`contenteditable`) composer, posts re-rendered as
//!   paragraphs with collapsed white space and linkified URLs, posts can be quoted.
//!
//! The differences are deliberate: a statement signed on one must still verify when
//! copied to the other, and an edit after publication must be detected.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use clap::Parser;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

#[derive(Parser)]
#[command(version, about = "Fictional demo platforms for the Civic Proof prototype")]
struct Cli {
    /// Address of the Chirp microblog.
    #[arg(long, default_value = "127.0.0.1:8801")]
    chirp: SocketAddr,
    /// Address of the Torvet forum.
    #[arg(long, default_value = "127.0.0.1:8802")]
    torvet: SocketAddr,
}

const MAX_TEXT: usize = 5000;
const MAX_POSTS: usize = 500;

#[derive(Serialize, Clone)]
struct Post {
    id: u64,
    author: String,
    text: String,
    /// Torvet only: the post this one quotes.
    #[serde(skip_serializing_if = "Option::is_none")]
    quote: Option<Quote>,
    edited: bool,
}

#[derive(Serialize, Deserialize, Clone)]
struct Quote {
    author: String,
    text: String,
}

#[derive(Default)]
struct Platform {
    next_id: u64,
    posts: Vec<Post>,
}

type Shared = Arc<Mutex<Platform>>;

#[derive(Deserialize)]
struct NewPost {
    author: String,
    text: String,
    #[serde(default)]
    quote: Option<Quote>,
}

#[derive(Deserialize)]
struct EditPost {
    text: String,
}

fn clean_author(author: &str) -> String {
    let name: String = author.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if name.is_empty() {
        "anonymous".to_owned()
    } else {
        name
    }
}

async fn list(State(platform): State<Shared>) -> Json<Vec<Post>> {
    let platform = platform.lock().expect("lock");
    Json(platform.posts.iter().rev().cloned().collect())
}

async fn create(State(platform): State<Shared>, Json(new): Json<NewPost>) -> Response {
    if new.text.trim().is_empty() || new.text.len() > MAX_TEXT || new.quote.as_ref().is_some_and(|q| q.text.len() > MAX_TEXT) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut platform = platform.lock().expect("lock");
    if platform.posts.len() >= MAX_POSTS {
        platform.posts.remove(0);
    }
    platform.next_id += 1;
    let post = Post {
        id: platform.next_id,
        author: clean_author(&new.author),
        // Platforms routinely trim what users submit.
        text: new.text.trim().to_owned(),
        quote: new.quote.map(|q| Quote {
            author: clean_author(&q.author),
            text: q.text.trim().to_owned(),
        }),
        edited: false,
    };
    platform.posts.push(post.clone());
    (StatusCode::CREATED, Json(post)).into_response()
}

async fn edit(State(platform): State<Shared>, Path(id): Path<u64>, Json(edit): Json<EditPost>) -> Response {
    if edit.text.trim().is_empty() || edit.text.len() > MAX_TEXT {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut platform = platform.lock().expect("lock");
    match platform.posts.iter_mut().find(|p| p.id == id) {
        Some(post) => {
            post.text = edit.text.trim().to_owned();
            post.edited = true;
            Json(post.clone()).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn remove(State(platform): State<Shared>, Path(id): Path<u64>) -> StatusCode {
    let mut platform = platform.lock().expect("lock");
    platform.posts.retain(|p| p.id != id);
    StatusCode::NO_CONTENT
}

fn page(html: &'static str) -> Response {
    let mut response = Html(html).into_response();
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'",
        ),
    );
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn app(html: &'static str, seed: &[(&str, &str)]) -> Router {
    let mut platform = Platform::default();
    for (author, text) in seed {
        platform.next_id += 1;
        platform.posts.push(Post {
            id: platform.next_id,
            author: (*author).to_owned(),
            text: (*text).to_owned(),
            quote: None,
            edited: false,
        });
    }
    Router::new()
        .route("/", get(move || async move { page(html) }))
        .route("/api/posts", get(list).post(create))
        .route("/api/posts/{id}", axum::routing::put(edit).delete(remove))
        .with_state(Arc::new(Mutex::new(platform)))
}

async fn serve(name: &str, addr: SocketAddr, app: Router) {
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap_or_else(|e| {
        eprintln!("cannot listen on {addr}: {e}");
        std::process::exit(2);
    });
    eprintln!("{name} demo platform on http://{addr}");
    axum::serve(listener, app).await.expect("server");
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let chirp = app(
        include_str!("../assets/chirp.html"),
        &[
            ("@havmaage", "First snow in Aarhus this morning. The harbour looks unreal."),
            ("@kaffe_og_kode", "Unpopular opinion: rugbrød is a perfectly good breakfast, lunch and dinner."),
        ],
    );
    let torvet = app(
        include_str!("../assets/torvet.html"),
        &[(
            "Lærke fra Odense",
            "Welcome to Torvet, the town square.\n\nBe kind, argue well, and cite your sources: https://example.org/house-rules",
        )],
    );
    tokio::select! {
        _ = serve("Chirp", cli.chirp, chirp) => {}
        _ = serve("Torvet", cli.torvet, torvet) => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}
