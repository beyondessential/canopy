//! Fetching and caching the keys GitHub signs Actions identity tokens with, and
//! verifying a token against them.

use std::{sync::Arc, time::Duration};

use commons_errors::{AppError, Result};
use jiff::Timestamp;
use oidc::github::{self, Claims, Keys};
use reqwest::Client;
use tokio::{sync::RwLock, time::Instant};

/// How long fetched keys are kept before they are fetched again.
const KEYS_FRESH_FOR: Duration = Duration::from_secs(60 * 60);

/// The soonest a key GitHub has not published is looked for again, so a token
/// naming made-up keys cannot make Canopy fetch on every request.
const REFETCH_AFTER_MISS: Duration = Duration::from_secs(60);

/// The environment variable naming the audience GitHub Actions tokens must be
/// issued for. Unset, no GitHub Actions claim credential authenticates.
pub const AUDIENCE_ENV: &str = "CANOPY_GITHUB_ACTIONS_AUDIENCE";

#[derive(Debug)]
struct Cached {
	keys: Keys,
	fetched: Instant,
}

/// The keys as they stand, and when one was last asked for.
#[derive(Debug, Default)]
struct Cache {
	held: Option<Cached>,
	/// When a fetch was last made, whether or not it answered. An unknown key
	/// id, or an upstream that is down, would otherwise send every request
	/// presenting a token to GitHub: the device API takes those before anything
	/// has authenticated.
	asked: Option<Instant>,
}

/// Verifies the identity tokens GitHub Actions issues, for one audience.
#[derive(Clone, Debug)]
pub struct GithubVerifier {
	audience: String,
	client: Client,
	url: String,
	cache: Arc<RwLock<Cache>>,
}

impl GithubVerifier {
	/// The verifier the environment configures, `None` where it names no
	/// audience.
	pub fn from_env() -> Result<Option<Self>> {
		let Some(audience) = std::env::var(AUDIENCE_ENV)
			.ok()
			.map(|audience| audience.trim().to_owned())
			.filter(|audience| !audience.is_empty())
		else {
			return Ok(None);
		};
		Ok(Some(Self::new(audience, github::JWKS_URL.to_owned())?))
	}

	pub fn new(audience: String, url: String) -> Result<Self> {
		let client = Client::builder()
			.timeout(Duration::from_secs(10))
			.build()
			.map_err(|err| AppError::custom(format!("building the GitHub keys client: {err}")))?;
		Ok(Self {
			audience,
			client,
			url,
			cache: Arc::default(),
		})
	}

	/// A verifier holding these keys, for tests.
	pub fn for_test(audience: &str, keys: Keys) -> Self {
		Self {
			audience: audience.to_owned(),
			client: Client::new(),
			url: String::new(),
			cache: Arc::new(RwLock::new(Cache {
				held: Some(Cached {
					keys,
					fetched: Instant::now(),
				}),
				asked: Some(Instant::now()),
			})),
		}
	}

	async fn fetch(&self) -> Result<Keys> {
		let response = self
			.client
			.get(&self.url)
			.send()
			.await
			.and_then(|response| response.error_for_status())
			.map_err(|err| AppError::Upstream(format!("GitHub's keys: {err}")))?;
		let body = response
			.bytes()
			.await
			.map_err(|err| AppError::Upstream(format!("GitHub's keys: {err}")))?;
		Keys::parse(&body).map_err(|err| AppError::Upstream(format!("GitHub's keys: {err}")))
	}

	/// Whether these keys answer a request for `kid` without fetching again.
	fn serve(held: Option<&Cached>, kid: Option<&str>) -> Option<Keys> {
		let cached = held?;
		let age = cached.fetched.elapsed();
		let missing = kid.is_some_and(|kid| !cached.keys.has(kid));
		(age < KEYS_FRESH_FOR && !(missing && age >= REFETCH_AFTER_MISS))
			.then(|| cached.keys.clone())
	}

	/// The keys, fetched again when they are stale, or when `kid` is one they
	/// do not hold and they were not fetched just now.
	///
	/// One fetch runs at a time, under the write lock: a burst of requests
	/// naming an unknown key would otherwise each open their own request to
	/// GitHub and wait out its timeout. Whoever reaches the lock second finds
	/// the answer the first one wrote.
	async fn keys_for(&self, kid: Option<&str>) -> Result<Keys> {
		if let Some(keys) = Self::serve(self.cache.read().await.held.as_ref(), kid) {
			return Ok(keys);
		}

		let mut cache = self.cache.write().await;
		if let Some(keys) = Self::serve(cache.held.as_ref(), kid) {
			return Ok(keys);
		}
		// A fetch just made did not answer for this key, so asking again now
		// would only repeat it.
		if cache
			.asked
			.is_some_and(|at| at.elapsed() < REFETCH_AFTER_MISS)
		{
			return match cache.held.as_ref() {
				Some(cached) => Ok(cached.keys.clone()),
				None => Err(AppError::Upstream(
					"GitHub's keys: none held, and one was just asked for".into(),
				)),
			};
		}

		cache.asked = Some(Instant::now());
		let keys = self.fetch().await?;
		cache.held = Some(Cached {
			keys: keys.clone(),
			fetched: Instant::now(),
		});
		Ok(keys)
	}

	/// What a token claims, once it verifies.
	pub async fn verify(&self, token: &str) -> Result<Claims> {
		let keys = self.keys_for(github::key_id(token).as_deref()).await?;
		github::verify(token, &keys, &self.audience, Timestamp::now())
			.map_err(|refusal| AppError::AuthGithubTokenRefused(refusal.to_string()))
	}
}
