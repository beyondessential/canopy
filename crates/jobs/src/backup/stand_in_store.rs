//! A stand-in object store and writer for testing Canopy's reading of a WAL
//! archive.
//!
//! The writer here makes an archive object from the contract in the device
//! backups spec, with no use of the barman library's own writing, so a read
//! of it shows the two agree rather than that the library reads what it
//! wrote.

use std::{
	collections::HashMap,
	io::Write as _,
	net::Ipv4Addr,
	sync::{Arc, Mutex},
};

use age::{Encryptor, x25519};
use axum::{
	Router,
	extract::{Path, State},
	http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
	response::{IntoResponse, Response},
	routing::get,
};
use bestool_kopia::{
	barman::{Client, Destination},
	proxy::{Credentials, StaticCredentialProvider},
};
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::{Digest as _, Sha256};
use tokio::net::TcpListener;

/// The bucket every stand-in object sits in.
pub const BUCKET: &str = "wal-bucket";

/// What the store holds at a key.
#[derive(Clone)]
struct Stored {
	body: Vec<u8>,
	/// `(key id, checksum)` pairs, as user metadata.
	checksums: Vec<(String, String)>,
}

type Objects = Arc<Mutex<HashMap<String, Stored>>>;

/// A loopback store answering the GETs the library makes.
pub struct StandInStore {
	endpoint: String,
	objects: Objects,
}

impl StandInStore {
	pub async fn start() -> Self {
		let objects: Objects = Arc::default();
		let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
			.await
			.expect("bind the stand-in store");
		let endpoint = format!("http://{}", listener.local_addr().expect("its address"));
		let app = Router::new()
			.route("/{bucket}/{*key}", get(object))
			.with_state(objects.clone());
		tokio::spawn(async move {
			axum::serve(listener, app).await.expect("serve the store");
		});
		Self { endpoint, objects }
	}

	/// A library client for the archives beneath `prefix`.
	pub fn client(&self, prefix: &str) -> Client {
		let host = self.endpoint.trim_start_matches("http://").to_string();
		Client::new(
			Destination {
				bucket: BUCKET.into(),
				prefix: prefix.into(),
				region: "us-east-1".into(),
				endpoint: self.endpoint.clone(),
				host,
			},
			Arc::new(StaticCredentialProvider(Credentials {
				access_key: "test".into(),
				secret_key: "test".into(),
				session_token: None,
			})),
		)
		.expect("a client for the stand-in store")
	}

	/// Store `object` at `key`.
	pub fn put(&self, key: &str, object: Written) {
		self.objects.lock().unwrap().insert(
			key.to_string(),
			Stored {
				body: object.body,
				checksums: object.checksums,
			},
		);
	}
}

async fn object(
	State(objects): State<Objects>,
	Path((bucket, key)): Path<(String, String)>,
) -> Response {
	let stored = (bucket == BUCKET)
		.then(|| objects.lock().unwrap().get(&key).cloned())
		.flatten();
	let Some(stored) = stored else {
		return (
			StatusCode::NOT_FOUND,
			"<Error><Code>NoSuchKey</Code></Error>",
		)
			.into_response();
	};
	let mut headers = HeaderMap::new();
	headers.insert(
		header::LAST_MODIFIED,
		HeaderValue::from_static("Tue, 01 Dec 2026 00:00:00 GMT"),
	);
	for (key_id, checksum) in &stored.checksums {
		headers.insert(
			HeaderName::from_bytes(format!("x-amz-meta-checksum-{key_id}").as_bytes())
				.expect("a header name"),
			HeaderValue::from_str(checksum).expect("a header value"),
		);
	}
	(headers, stored.body).into_response()
}

/// An archive object as the writer's contract makes it.
pub struct Written {
	pub body: Vec<u8>,
	pub checksums: Vec<(String, String)>,
}

/// The first sixteen lowercase hexadecimal characters of the SHA-256 of a
/// recipient's 32-byte X25519 public key.
pub fn key_id(recipient: &str) -> String {
	hex::encode(&Sha256::digest(public_key(recipient))[..8])
}

fn public_key(recipient: &str) -> Vec<u8> {
	let (_, data) = bech32::decode(recipient).expect("an age recipient is bech32");
	assert_eq!(data.len(), 32, "an X25519 public key is 32 bytes");
	data
}

/// The HMAC-SHA-256 of `content` under the checksum key derived from a
/// recipient's public key (HKDF-SHA-256, no salt, info
/// `canopy-wal-checksum-v1`), in lowercase hexadecimal.
pub fn checksum(recipient: &str, content: &[u8]) -> String {
	let mut key = [0u8; 32];
	Hkdf::<Sha256>::new(None, &public_key(recipient))
		.expand(b"canopy-wal-checksum-v1", &mut key)
		.expect("32 bytes is a valid output length");
	let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("any key length");
	mac.update(content);
	hex::encode(mac.finalize().into_bytes())
}

/// Compress `content`, then encrypt it to every one of `recipients` as one
/// age file, recording a checksum for each.
pub fn write(content: &[u8], recipients: &[&str]) -> Written {
	let compressed = zstd::encode_all(content, 1).expect("compress");
	let parsed: Vec<x25519::Recipient> = recipients
		.iter()
		.map(|r| r.parse().expect("an age recipient"))
		.collect();
	let encryptor = Encryptor::with_recipients(parsed.iter().map(|r| r as &dyn age::Recipient))
		.expect("recipients");
	let mut body = Vec::new();
	let mut out = encryptor.wrap_output(&mut body).expect("start encrypting");
	out.write_all(&compressed).expect("encrypt");
	out.finish().expect("finish");
	Written {
		body,
		checksums: recipients
			.iter()
			.map(|r| (key_id(r), checksum(r, content)))
			.collect(),
	}
}
