//! Who is calling. The gates in front of the interface say who it is by putting
//! a [`Caller`] in the request's extensions, and a tool that writes reads it
//! there to decide whether the caller may, and to record the write as theirs.
//!
//! Spec: `.workhorse/specs/private-server/mcp.md` (id `MCP`), "Access" and
//! "Reads and writes".

use std::sync::Arc;

use database::{
	access::{
		catalogue::{Noun, Verb},
		effective::EffectivePermissions,
	},
	audit::Actor,
	notes::AuthorKind,
	notes_log::Author,
};
use rmcp::{handler::server::tool::Extension, model::ErrorData as McpError};

/// A caller the gates have matched to a principal: a person on the operator
/// path, a fleet query agent on the internet-facing one.
#[derive(Clone, Debug)]
pub struct Caller {
	name: String,
	actor: Actor,
	person: bool,
	permissions: Arc<EffectivePermissions>,
}

impl Caller {
	/// A caller named `name`, recorded as `actor`, holding `permissions`.
	pub fn new(
		name: String,
		actor: Actor,
		person: bool,
		permissions: Arc<EffectivePermissions>,
	) -> Self {
		Self {
			name,
			actor,
			person,
			permissions,
		}
	}

	/// The actor a write is recorded under.
	pub fn actor(&self) -> Actor {
		self.actor.clone()
	}

	/// The name a note or an edit is attributed to: a person's login, an agent's
	/// name.
	pub fn name(&self) -> &str {
		&self.name
	}

	/// Whether the caller is a person.
	pub fn is_person(&self) -> bool {
		self.person
	}

	/// Whether a note the caller writes is a person's or an agent's.
	pub fn note_author_kind(&self) -> AuthorKind {
		if self.person {
			AuthorKind::Operator
		} else {
			AuthorKind::Agent
		}
	}

	/// The caller as the author of a change to notes or memory.
	pub fn notes_author(&self) -> Author<'_> {
		if self.person {
			Author::operator(&self.name)
		} else {
			Author::token(&self.name)
		}
	}

	/// Whether the caller holds a permission.
	pub fn holds(&self, noun: Noun, verb: Verb) -> bool {
		self.permissions.holds(noun, verb)
	}
}

/// Hold the caller to Read on each noun the tool reads, or refuse the tool
/// naming the first noun they do not hold.
///
/// Every tool that reads calls this with the nouns its result draws on: the
/// gates in front of the interface match a principal without holding the
/// request to a permission, so a tool that does not ask is a tool an
/// administrator cannot narrow.
// spec: MCP#reads-and-writes
pub(crate) fn require_read(
	parts: Extension<http::request::Parts>,
	nouns: &[Noun],
) -> Result<Caller, McpError> {
	let caller = of(parts)?;
	for noun in nouns {
		if !caller.holds(*noun, Verb::Read) {
			return Err(McpError::invalid_request(
				format!("reading {noun} needs Read on {}", noun.label()),
				None,
			));
		}
	}
	Ok(caller)
}

/// The caller of the request a tool is answering, as the gate in front of the
/// interface identified them. A request that reached a tool without being
/// identified is refused.
pub(crate) fn of(parts: Extension<http::request::Parts>) -> Result<Caller, McpError> {
	let Extension(parts) = parts;
	parts
		.extensions
		.get::<Caller>()
		.cloned()
		.ok_or_else(|| McpError::invalid_request("the caller could not be identified", None))
}
