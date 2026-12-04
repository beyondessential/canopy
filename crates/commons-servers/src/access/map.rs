//! What each route needs of its caller, read back from the OpenAPI document the
//! `routes!` entries produced, the way the audit declarations and safety grades
//! are.

use std::collections::HashMap;

use axum::http::Method;
use canopy_utoipa_axum::PERMISSION_EXTENSION;
use database::access::catalogue::{Noun, Permission, Verb};

/// Whom a device API route acts for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
	/// For the calling machine: the caller must be bound to one.
	Bound,
	/// Not for a machine: a principal bound to one is refused.
	Unbound,
}

/// What one route needs of its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
	/// Nothing: the route does not hold its caller to a permission. It may still
	/// answer only an authenticated caller.
	Open,
	/// Nothing, and the request is not matched to a principal: the route
	/// authenticates its caller itself, as enrolment proves possession of the key
	/// it enrols.
	Anonymous,
	Permission {
		permission: Permission,
		binding: Option<Binding>,
	},
}

impl Need {
	/// Read a declaration as `routes!` wrote it: `open`, or `noun:verb`, with
	/// `:bound` or `:unbound` after it.
	pub fn parse(declared: &str) -> Option<Self> {
		match declared {
			"open" => return Some(Self::Open),
			"anonymous" => return Some(Self::Anonymous),
			_ => {}
		}
		let mut parts = declared.split(':');
		let noun = Noun::from_name(parts.next()?)?;
		let verb = Verb::from_name(parts.next()?)?;
		let binding = match parts.next() {
			None => None,
			Some("bound") => Some(Binding::Bound),
			Some("unbound") => Some(Binding::Unbound),
			Some(_) => return None,
		};
		Some(Self::Permission {
			permission: Permission::new(noun, verb)?,
			binding,
		})
	}
}

/// The permission each route declares, keyed by the method and routed path.
#[derive(Debug, Default)]
pub struct AccessMap(HashMap<(Method, String), Need>);

impl AccessMap {
	/// Read every operation's declaration out of the built OpenAPI document. An
	/// operation that declares none, or declares one that is not understood, is
	/// absent from the map, which the layer refuses.
	pub fn from_openapi(api: &utoipa::openapi::OpenApi) -> Self {
		let mut map = HashMap::new();
		for (path, item) in &api.paths.paths {
			let operations = [
				(Method::GET, &item.get),
				(Method::PUT, &item.put),
				(Method::POST, &item.post),
				(Method::DELETE, &item.delete),
				(Method::OPTIONS, &item.options),
				(Method::HEAD, &item.head),
				(Method::PATCH, &item.patch),
				(Method::TRACE, &item.trace),
			];
			for (method, operation) in operations {
				let Some(need) = operation
					.as_ref()
					.and_then(|operation| operation.extensions.as_ref())
					.and_then(|ext| ext.get(PERMISSION_EXTENSION))
					.and_then(|value| value.as_str())
					.and_then(Need::parse)
				else {
					continue;
				};
				map.insert((method, path.clone()), need);
			}
		}
		Self(map)
	}

	/// What a request matching this method and path needs, `None` where the
	/// route declares nothing.
	pub fn need(&self, method: &Method, path: &str) -> Option<Need> {
		self.0
			.get(&(crate::routing::declaring_method(method), path.to_owned()))
			.copied()
	}

	/// Whether any method on this path declares something.
	pub fn knows_path(&self, path: &str) -> bool {
		self.0.keys().any(|(_, known)| known == path)
	}

	pub fn len(&self) -> usize {
		self.0.len()
	}

	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn declarations_are_read_as_written() {
		let permission = |noun, verb| Permission::new(noun, verb).unwrap();
		assert_eq!(Need::parse("open"), Some(Need::Open));
		assert_eq!(Need::parse("anonymous"), Some(Need::Anonymous));
		assert_eq!(
			Need::parse("maintenance_windows:write"),
			Some(Need::Permission {
				permission: permission(Noun::MaintenanceWindows, Verb::Write),
				binding: None
			})
		);
		assert_eq!(
			Need::parse("backup_runs:write:bound"),
			Some(Need::Permission {
				permission: permission(Noun::BackupRuns, Verb::Write),
				binding: Some(Binding::Bound)
			})
		);
		assert_eq!(
			Need::parse("restore_replica_work:write:unbound"),
			Some(Need::Permission {
				permission: permission(Noun::RestoreReplicaWork, Verb::Write),
				binding: Some(Binding::Unbound)
			})
		);
	}

	/// axum answers a `HEAD` from the route's `GET` handler, so the `GET`
	/// declaration has to govern it; otherwise the layer finds nothing declared
	/// and passes the request through to a handler it never checked.
	#[test]
	fn a_head_request_is_held_to_what_the_get_declares() {
		let mut map = HashMap::new();
		map.insert(
			(Method::GET, "/secrets".to_owned()),
			Need::Permission {
				permission: Permission::new(Noun::SecretAnsibleValues, Verb::Read).unwrap(),
				binding: None,
			},
		);
		let map = AccessMap(map);
		assert_eq!(
			map.need(&Method::HEAD, "/secrets"),
			map.need(&Method::GET, "/secrets"),
		);
		assert_eq!(map.need(&Method::POST, "/secrets"), None);
	}

	#[test]
	fn a_declaration_the_catalogue_does_not_hold_is_not_understood() {
		for declared in [
			"widgets:read",
			"audit_log:write",
			"groups",
			"groups:read:near",
			"",
		] {
			assert_eq!(Need::parse(declared), None, "{declared:?}");
		}
	}
}
