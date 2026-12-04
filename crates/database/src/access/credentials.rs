//! Credentials: the ways a request authenticates, each held by one principal.
//!
//! Spec: `ACC#credentials`.
//!
//! Storage is one table with one nullable column set per kind, held to its kind
//! by a `CHECK`. In Rust a credential's kind is the one [`CredentialKind`]
//! enum, mapped to and from the columns by [`CredentialKind::to_columns`] and
//! [`CredentialKind::from_columns`], never matched over the columns by hand.

use std::collections::HashMap;

use commons_errors::{AppError, Result};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

/// The kind of credential, and the identifying fields of that kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CredentialKind {
	/// One public key, in PublicKeyInfo form.
	EnrolledKey { key_data: Vec<u8> },
	/// One tailnet node.
	TailnetNode {
		node_id: String,
		node_name: Option<String>,
		tailnet: Option<String>,
	},
	/// Every tailnet node carrying one tag.
	TailnetTag { tag: String },
	/// One person's tailnet login.
	TailnetLogin { login: String },
	/// Runs of one workflow file of one repository, in one deployment
	/// environment where it names one.
	GithubActions {
		repository: String,
		workflow_file: String,
		environment: Option<String>,
	},
	/// A secret Canopy minted, held as its digest.
	BearerToken {
		token_digest: Vec<u8>,
		#[schema(value_type = String)]
		expires_at: Timestamp,
	},
}

/// Recognizable prefix on a bearer token's secret, so a leaked one is
/// identifiable in secret scanning, and so a fleet query access token is told
/// from other bearer tokens.
pub const TOKEN_PREFIX: &str = "canopy_mcp_";

/// The digest a bearer token's secret is stored as.
// spec: ACC#bearer-token
pub fn token_digest(plaintext: &str) -> Vec<u8> {
	use sha2::{Digest, Sha256};

	Sha256::digest(plaintext.as_bytes()).to_vec()
}

/// What a request presents, to find the credentials that identify it.
#[derive(Clone, Copy, Debug)]
pub enum Presented<'a> {
	/// A public key in PublicKeyInfo form.
	Key(&'a [u8]),
	/// A tailnet node.
	Node(&'a str),
	/// The tags a tailnet node carries.
	Tags(&'a [String]),
	/// A tailnet login, compared ignoring case.
	Login(&'a str),
	/// The repository and workflow file of a GitHub Actions run.
	GithubWorkflow {
		repository: &'a str,
		workflow_file: &'a str,
	},
	/// The digest of a bearer token's secret.
	Token(&'a [u8]),
}

/// The identifying columns of a credential, one set per kind.
#[derive(Clone, Debug, Default, Insertable, AsChangeset)]
#[diesel(table_name = crate::schema::credentials)]
#[diesel(treat_none_as_null = true)]
pub struct CredentialColumns {
	pub key_data: Option<Vec<u8>>,
	pub node_id: Option<String>,
	pub node_name: Option<String>,
	pub tailnet: Option<String>,
	pub tag: Option<String>,
	pub login: Option<String>,
	pub repository: Option<String>,
	pub workflow_file: Option<String>,
	pub environment: Option<String>,
	pub token_digest: Option<Vec<u8>>,
	#[diesel(serialize_as = jiff_diesel::NullableTimestamp)]
	pub expires_at: Option<Timestamp>,
}

impl CredentialKind {
	/// The name of the kind, as stored.
	pub const fn name(&self) -> &'static str {
		match self {
			Self::EnrolledKey { .. } => "enrolled_key",
			Self::TailnetNode { .. } => "tailnet_node",
			Self::TailnetTag { .. } => "tailnet_tag",
			Self::TailnetLogin { .. } => "tailnet_login",
			Self::GithubActions { .. } => "github_actions",
			Self::BearerToken { .. } => "bearer_token",
		}
	}

	/// The columns that hold this kind, and only them.
	pub fn to_columns(&self) -> CredentialColumns {
		let mut columns = CredentialColumns::default();
		match self {
			Self::EnrolledKey { key_data } => columns.key_data = Some(key_data.clone()),
			Self::TailnetNode {
				node_id,
				node_name,
				tailnet,
			} => {
				columns.node_id = Some(node_id.clone());
				columns.node_name = node_name.clone();
				columns.tailnet = tailnet.clone();
			}
			Self::TailnetTag { tag } => columns.tag = Some(tag.clone()),
			Self::TailnetLogin { login } => columns.login = Some(login.clone()),
			Self::GithubActions {
				repository,
				workflow_file,
				environment,
			} => {
				columns.repository = Some(repository.clone());
				columns.workflow_file = Some(workflow_file.clone());
				columns.environment = environment.clone();
			}
			Self::BearerToken {
				token_digest,
				expires_at,
			} => {
				columns.token_digest = Some(token_digest.clone());
				columns.expires_at = Some(*expires_at);
			}
		}
		columns
	}

	/// The kind a row of `kind` holds in `columns`.
	pub fn from_columns(kind: &str, columns: CredentialColumns) -> Result<Self> {
		let missing = |column: &str| {
			AppError::custom(format!("{kind} credential without its {column} column"))
		};
		Ok(match kind {
			"enrolled_key" => Self::EnrolledKey {
				key_data: columns.key_data.ok_or_else(|| missing("key_data"))?,
			},
			"tailnet_node" => Self::TailnetNode {
				node_id: columns.node_id.ok_or_else(|| missing("node_id"))?,
				node_name: columns.node_name,
				tailnet: columns.tailnet,
			},
			"tailnet_tag" => Self::TailnetTag {
				tag: columns.tag.ok_or_else(|| missing("tag"))?,
			},
			"tailnet_login" => Self::TailnetLogin {
				login: columns.login.ok_or_else(|| missing("login"))?,
			},
			"github_actions" => Self::GithubActions {
				repository: columns.repository.ok_or_else(|| missing("repository"))?,
				workflow_file: columns
					.workflow_file
					.ok_or_else(|| missing("workflow_file"))?,
				environment: columns.environment,
			},
			"bearer_token" => Self::BearerToken {
				token_digest: columns
					.token_digest
					.ok_or_else(|| missing("token_digest"))?,
				expires_at: columns.expires_at.ok_or_else(|| missing("expires_at"))?,
			},
			other => return Err(AppError::custom(format!("unknown credential kind {other}"))),
		})
	}
}

#[derive(Clone, Debug, Queryable, Selectable)]
#[diesel(table_name = crate::schema::credentials)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct CredentialRow {
	id: Uuid,
	principal_id: Uuid,
	kind: String,
	name: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	created_at: Timestamp,
	created_by: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	revoked_at: Option<Timestamp>,
	revoked_by: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	last_matched_at: Option<Timestamp>,
	key_data: Option<Vec<u8>>,
	node_id: Option<String>,
	node_name: Option<String>,
	tailnet: Option<String>,
	tag: Option<String>,
	login: Option<String>,
	repository: Option<String>,
	workflow_file: Option<String>,
	environment: Option<String>,
	token_digest: Option<Vec<u8>>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	expires_at: Option<Timestamp>,
}

/// One way of authenticating, held by one principal.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Credential {
	/// The credential's identifier.
	pub id: Uuid,
	/// The principal that holds the credential.
	pub principal_id: Uuid,
	/// What the credential is called, such as an enrolled key's name.
	pub name: Option<String>,
	/// When the credential was added.
	#[schema(value_type = String)]
	pub created_at: Timestamp,
	/// Who added it.
	pub created_by: Option<String>,
	/// When the credential was revoked, which refuses every request presented
	/// with it from then on.
	#[schema(value_type = Option<String>)]
	pub revoked_at: Option<Timestamp>,
	/// Who revoked it.
	pub revoked_by: Option<String>,
	/// When it last matched a request.
	#[schema(value_type = Option<String>)]
	pub last_matched_at: Option<Timestamp>,
	/// The kind of principal.
	#[serde(flatten)]
	pub kind: CredentialKind,
}

/// What a list of principals shows of one principal's credentials.
#[derive(Clone, Debug, Default)]
pub struct CredentialSummary {
	/// The kinds of its live credentials, sorted and each once.
	pub live_kinds: Vec<String>,
	/// Whether it holds a revoked credential.
	pub has_revoked: bool,
}

impl Credential {
	/// Whether the credential has not been revoked.
	pub fn is_live(&self) -> bool {
		self.revoked_at.is_none()
	}

	fn from_row(row: CredentialRow) -> Result<Self> {
		let kind = CredentialKind::from_columns(
			&row.kind,
			CredentialColumns {
				key_data: row.key_data,
				node_id: row.node_id,
				node_name: row.node_name,
				tailnet: row.tailnet,
				tag: row.tag,
				login: row.login,
				repository: row.repository,
				workflow_file: row.workflow_file,
				environment: row.environment,
				token_digest: row.token_digest,
				expires_at: row.expires_at,
			},
		)?;
		Ok(Self {
			id: row.id,
			principal_id: row.principal_id,
			name: row.name,
			created_at: row.created_at,
			created_by: row.created_by,
			revoked_at: row.revoked_at,
			revoked_by: row.revoked_by,
			last_matched_at: row.last_matched_at,
			kind,
		})
	}

	/// Every credential `principal_id` holds, live first, oldest first.
	pub async fn list_for(conn: &mut AsyncPgConnection, principal_id: Uuid) -> Result<Vec<Self>> {
		use crate::schema::credentials;

		credentials::table
			.filter(credentials::principal_id.eq(principal_id))
			.order((
				credentials::revoked_at.is_not_null(),
				credentials::created_at,
			))
			.select(CredentialRow::as_select())
			.load(conn)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.map(Self::from_row)
			.collect()
	}

	/// What a list of principals shows of the credentials each of `principal_ids`
	/// holds: the kinds of its live ones, sorted and each once, and whether it has
	/// a revoked one. One narrow query, so the rows, key material among them, are
	/// not read to answer two questions per principal.
	pub async fn summaries_of(
		conn: &mut AsyncPgConnection,
		principal_ids: &[Uuid],
	) -> Result<HashMap<Uuid, CredentialSummary>> {
		use crate::schema::credentials;

		let rows: Vec<(Uuid, String, bool)> = credentials::table
			.filter(credentials::principal_id.eq_any(principal_ids))
			.select((
				credentials::principal_id,
				credentials::kind,
				credentials::revoked_at.is_not_null(),
			))
			.distinct()
			.order((credentials::principal_id, credentials::kind))
			.load(conn)
			.await
			.map_err(AppError::from)?;
		let mut by_principal: HashMap<Uuid, CredentialSummary> = HashMap::new();
		for (principal, kind, revoked) in rows {
			let summary = by_principal.entry(principal).or_default();
			if revoked {
				summary.has_revoked = true;
			} else {
				summary.live_kinds.push(kind);
			}
		}
		Ok(by_principal)
	}

	/// Every credential, live or revoked, that `presented` identifies.
	///
	/// A GitHub Actions workflow is matched by repository and workflow file; the
	/// caller then holds each credential to the environment the run claims.
	pub async fn matching(
		conn: &mut AsyncPgConnection,
		presented: Presented<'_>,
	) -> Result<Vec<Self>> {
		use crate::schema::credentials as c;

		let query = c::table.into_boxed();
		let query = match presented {
			Presented::Key(key) => query
				.filter(c::kind.eq("enrolled_key"))
				.filter(c::key_data.eq(key.to_vec())),
			Presented::Node(node) => query
				.filter(c::kind.eq("tailnet_node"))
				.filter(c::node_id.eq(node.to_owned())),
			Presented::Tags(tags) => query
				.filter(c::kind.eq("tailnet_tag"))
				.filter(c::tag.eq_any(tags.to_vec())),
			Presented::Login(login) => query
				.filter(c::kind.eq("tailnet_login"))
				.filter(super::lower(c::login.assume_not_null()).eq(login.trim().to_lowercase())),
			Presented::GithubWorkflow {
				repository,
				workflow_file,
			} => query
				.filter(c::kind.eq("github_actions"))
				.filter(c::repository.eq(repository.to_owned()))
				.filter(c::workflow_file.eq(workflow_file.to_owned())),
			Presented::Token(digest) => query
				.filter(c::kind.eq("bearer_token"))
				.filter(c::token_digest.eq(digest.to_vec())),
		};
		query
			.select(CredentialRow::as_select())
			.load(conn)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.map(Self::from_row)
			.collect()
	}

	/// Which of `logins` a live tailnet login credential already holds,
	/// lowercased. One query, for a sweep that would otherwise ask per login.
	pub async fn live_logins_among(
		conn: &mut AsyncPgConnection,
		logins: &[String],
	) -> Result<std::collections::HashSet<String>> {
		use crate::schema::credentials as c;

		let lowered: Vec<String> = logins.iter().map(|l| l.trim().to_lowercase()).collect();
		let held: Vec<Option<String>> = c::table
			.filter(c::kind.eq("tailnet_login"))
			.filter(c::revoked_at.is_null())
			.filter(super::lower(c::login.assume_not_null()).eq_any(&lowered))
			.select(c::login)
			.load(conn)
			.await
			.map_err(AppError::from)?;
		Ok(held
			.into_iter()
			.flatten()
			.map(|login| login.trim().to_lowercase())
			.collect())
	}

	/// Note that the credential matched a request, unless it was noted within
	/// `every`, so the request path does not write on every request.
	pub async fn stamp_matched(
		conn: &mut AsyncPgConnection,
		id: Uuid,
		now: Timestamp,
		every: std::time::Duration,
	) -> Result<()> {
		use crate::schema::credentials as c;

		let stale = now - jiff::SignedDuration::try_from(every).unwrap_or_default();
		diesel::update(c::table.find(id))
			.filter(
				c::last_matched_at
					.is_null()
					.or(c::last_matched_at.lt(Some(jiff_diesel::Timestamp::from(stale)))),
			)
			.set(c::last_matched_at.eq(Some(jiff_diesel::Timestamp::from(now))))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Ok(())
	}

	/// Add a credential to a principal, holding it to the kinds the principal's
	/// kind may hold.
	// spec: ACC#credentials
	pub async fn add(
		conn: &mut AsyncPgConnection,
		principal: &super::principals::Principal,
		name: Option<&str>,
		by: &str,
		kind: CredentialKind,
	) -> Result<Self> {
		use super::principals::{Principal, PrincipalKind};
		use crate::schema::credentials;

		match (&kind, principal.kind) {
			(CredentialKind::TailnetLogin { .. }, PrincipalKind::Person) => {}
			(CredentialKind::TailnetLogin { .. }, _) => {
				return Err(AppError::BadRequest(
					"only a person principal holds a tailnet login credential".into(),
				));
			}
			(_, PrincipalKind::Person) => {
				return Err(AppError::BadRequest(
					"a person principal holds no credential but its tailnet login".into(),
				));
			}
			(CredentialKind::BearerToken { .. }, PrincipalKind::FleetQueryAgent) => {}
			(CredentialKind::BearerToken { .. }, _) => {
				return Err(AppError::BadRequest(
					"only a fleet query agent holds a bearer token credential".into(),
				));
			}
			// Its token reaches the query interface and nothing else, so any
			// other credential would give it a way into the device API.
			(_, PrincipalKind::FleetQueryAgent) => {
				return Err(AppError::BadRequest(
					"a fleet query agent holds no credential but its bearer token".into(),
				));
			}
			(CredentialKind::TailnetTag { .. } | CredentialKind::GithubActions { .. }, _)
				if Principal::is_bound(conn, principal.id).await? =>
			{
				return Err(AppError::BadRequest(format!(
					"a principal bound to a machine holds no {} credential",
					kind.name()
				)));
			}
			_ => {}
		}
		// A device is attached to one tailnet node, so a second live one would
		// give two nodes authenticating as it and leave which one it reads by
		// to the query. `Device::attach_tailscale` replaces the incumbent;
		// reaching `add` directly is refused and told to.
		// spec: DTR#tailnet-attachment
		if matches!(kind, CredentialKind::TailnetNode { .. })
			&& Self::list_for(conn, principal.id)
				.await?
				.iter()
				.any(|held| {
					held.is_live() && matches!(held.kind, CredentialKind::TailnetNode { .. })
				}) {
			return Err(AppError::ConflictStated(format!(
				"{} already holds a tailnet node credential; revoke it first",
				principal.name
			)));
		}

		let blank = |text: &str| text.trim().is_empty();
		let empty = match &kind {
			CredentialKind::TailnetTag { tag } => blank(tag),
			CredentialKind::TailnetNode { node_id, .. } => blank(node_id),
			CredentialKind::GithubActions {
				repository,
				workflow_file,
				..
			} => blank(repository) || blank(workflow_file),
			CredentialKind::TailnetLogin { login } => blank(login),
			CredentialKind::EnrolledKey { key_data } => key_data.is_empty(),
			CredentialKind::BearerToken { .. } => false,
		};
		if empty {
			return Err(AppError::BadRequest(format!(
				"a {} credential names what it identifies",
				kind.name()
			)));
		}

		let columns = kind.to_columns();
		let id: Uuid = diesel::insert_into(credentials::table)
			.values((
				credentials::principal_id.eq(principal.id),
				credentials::kind.eq(kind.name()),
				credentials::name.eq(name),
				credentials::created_by.eq(by),
				columns,
			))
			.returning(credentials::id)
			.get_result(conn)
			.await
			.map_err(|err| match err {
				diesel::result::Error::DatabaseError(
					diesel::result::DatabaseErrorKind::UniqueViolation,
					_,
				) => AppError::ConflictStated(
					"another principal holds an identical live credential".into(),
				),
				other => AppError::from(other),
			})?;
		Self::get(conn, id).await
	}

	/// Mint a bearer token for a fleet query agent: the credential, and the
	/// secret, which is returned this once and stored only as its digest.
	// spec: ACC#bearer-token
	pub async fn mint_token(
		conn: &mut AsyncPgConnection,
		principal: &super::principals::Principal,
		name: Option<&str>,
		by: &str,
	) -> Result<(Self, String)> {
		use base64::Engine as _;

		let mut raw = [0u8; 32];
		getrandom::fill(&mut raw).map_err(|e| AppError::custom(format!("CSPRNG failure: {e}")))?;
		let secret = format!(
			"{TOKEN_PREFIX}{}",
			base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
		);
		let expires_at = Timestamp::now()
			.checked_add(jiff::SignedDuration::from_hours(365 * 24))
			.map_err(|e| AppError::custom(format!("bad token lifetime: {e}")))?;
		let credential = Self::add(
			conn,
			principal,
			name,
			by,
			CredentialKind::BearerToken {
				token_digest: token_digest(&secret),
				expires_at,
			},
		)
		.await?;
		Ok((credential, secret))
	}

	pub async fn get(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::credentials;

		Self::from_row(
			credentials::table
				.find(id)
				.select(CredentialRow::as_select())
				.first(conn)
				.await
				.map_err(AppError::from)?,
		)
	}

	/// Revoke a credential, recording who did it. Revoking one already revoked
	/// changes nothing.
	// spec: ACC#credentials
	pub async fn revoke(conn: &mut AsyncPgConnection, id: Uuid, by: &str) -> Result<Self> {
		use crate::schema::credentials;

		diesel::update(
			credentials::table
				.find(id)
				.filter(credentials::revoked_at.is_null()),
		)
		.set((
			credentials::revoked_at.eq(Some(jiff_diesel::Timestamp::from(Timestamp::now()))),
			credentials::revoked_by.eq(by),
		))
		.execute(conn)
		.await
		.map_err(AppError::from)?;
		Self::get(conn, id).await
	}

	/// Reinstate a revoked credential, which authenticates again from that
	/// moment. Refused where another principal now holds an identical live one.
	// spec: DTR#device-administration
	pub async fn reinstate(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::credentials;

		diesel::update(credentials::table.find(id))
			.set((
				credentials::revoked_at.eq(None::<jiff_diesel::Timestamp>),
				credentials::revoked_by.eq(None::<String>),
			))
			.execute(conn)
			.await
			.map_err(|err| match err {
				diesel::result::Error::DatabaseError(
					diesel::result::DatabaseErrorKind::UniqueViolation,
					_,
				) => AppError::ConflictStated(
					"another principal holds an identical live credential".into(),
				),
				other => AppError::from(other),
			})?;
		Self::get(conn, id).await
	}

	/// Rename a credential.
	pub async fn rename(
		conn: &mut AsyncPgConnection,
		id: Uuid,
		name: Option<&str>,
	) -> Result<Self> {
		use crate::schema::credentials;

		diesel::update(credentials::table.find(id))
			.set(credentials::name.eq(name))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Self::get(conn, id).await
	}
}
