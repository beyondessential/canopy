//! The principal a request was matched to, and what it may do.

use std::sync::Arc;

use axum::extract::{FromRequestParts, OptionalFromRequestParts};
use commons_errors::{AppError, Result};
use database::{
	access::{
		catalogue::{Noun, Permission, Verb},
		effective::EffectivePermissions,
		principals::{Principal, PrincipalKind},
	},
	audit::Actor,
};
use http::request::Parts;
use uuid::Uuid;

/// How the request was matched to its principal.
#[derive(Clone, Debug)]
pub enum Matched {
	/// A person, by the tailnet user identity the request carries.
	Person {
		login: String,
		name: String,
		profile_pic: Option<String>,
		/// The tailnet login credential that matched, so it is noted as having
		/// matched like every other kind.
		credential_id: Uuid,
	},
	/// The fixed administrator of a debug build.
	DevShortcut,
	/// A credential that names the one principal it identifies.
	Credential { credential_id: Uuid },
	/// A tailnet tag credential, which names no one node: the node that made the
	/// request.
	Tag {
		credential_id: Uuid,
		node_id: String,
		node_name: String,
	},
}

/// The principal a request was matched to, and its effective permissions as
/// they stood when the request arrived.
#[derive(Clone, Debug)]
pub struct Caller {
	pub principal: Principal,
	pub permissions: Arc<EffectivePermissions>,
	pub matched: Matched,
}

impl Caller {
	/// Whether the caller holds Read or Write on a noun.
	pub fn holds(&self, noun: Noun, verb: Verb) -> bool {
		self.permissions.holds(noun, verb)
	}

	/// Refuse unless the caller holds the permission.
	///
	/// For a handler whose permission depends on what it is asked, such as a
	/// second noun a request reaches.
	pub fn require(&self, noun: Noun, verb: Verb) -> Result<()> {
		if self.holds(noun, verb) {
			Ok(())
		} else {
			Err(refusal(Permission { noun, verb }))
		}
	}

	/// The login, for a person principal.
	pub fn login(&self) -> Option<&str> {
		match &self.matched {
			Matched::Person { login, .. } => Some(login),
			Matched::DevShortcut => Some(DEV_LOGIN),
			_ => None,
		}
	}

	/// The name a note or an edit is attributed to: a person's login, any other
	/// principal's name.
	pub fn name(&self) -> &str {
		self.login().unwrap_or(&self.principal.name)
	}

	/// A person's display name, where the tailnet gave one.
	pub fn display_name(&self) -> &str {
		match &self.matched {
			Matched::Person { name, .. } => name,
			Matched::DevShortcut => DEV_NAME,
			_ => &self.principal.name,
		}
	}

	/// The actor an audit entry for this caller's action names.
	// spec: ACC#requests
	pub fn actor(&self) -> Actor {
		match &self.matched {
			Matched::Person { login, name, .. } => Actor::operator(login, Some(name.clone())),
			Matched::DevShortcut => Actor::operator(DEV_LOGIN, Some(DEV_NAME.to_owned())),
			Matched::Credential { .. } => self.principal_actor(None, None),
			Matched::Tag { node_name, .. } => self.principal_actor(Some(node_name.clone()), None),
		}
	}

	/// The actor, naming the application the caller acted for.
	pub fn actor_for(&self, application: Option<Uuid>) -> Actor {
		match self.actor() {
			Actor::Principal {
				id,
				name,
				principal_kind,
				node,
				..
			} => Actor::Principal {
				id,
				name,
				principal_kind,
				node,
				application,
			},
			other => other,
		}
	}

	fn principal_actor(&self, node: Option<String>, application: Option<Uuid>) -> Actor {
		Actor::Principal {
			id: self.principal.id,
			name: self.principal.name.clone(),
			principal_kind: self.principal.kind,
			node,
			application,
		}
	}

	/// Whether the caller is the fixed administrator of a debug build.
	pub fn matched_dev(&self) -> bool {
		matches!(self.matched, Matched::DevShortcut)
	}

	/// Whether the caller is a person.
	pub fn is_person(&self) -> bool {
		self.principal.kind == PrincipalKind::Person
	}
}

/// The login of the fixed administrator of a debug build.
pub(super) const DEV_LOGIN: &str = "admin@localhost";
pub(super) const DEV_NAME: &str = "You";

/// The refusal for a missing permission, saying which.
pub fn refusal(permission: Permission) -> AppError {
	AppError::AuthInsufficientPermissions {
		required: permission.to_string(),
	}
}

impl<S> FromRequestParts<S> for Caller
where
	S: Send + Sync,
{
	type Rejection = AppError;

	async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self> {
		parts
			.extensions
			.get::<Arc<Caller>>()
			.map(|caller| caller.as_ref().clone())
			.ok_or(AppError::AuthMissingHeader("a credential"))
	}
}

/// A route that answers a caller it does not require: absent only where the
/// request presented no credential.
impl<S> OptionalFromRequestParts<S> for Caller
where
	S: Send + Sync,
{
	type Rejection = AppError;

	async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Option<Self>> {
		Ok(parts
			.extensions
			.get::<Arc<Caller>>()
			.map(|caller| caller.as_ref().clone()))
	}
}
