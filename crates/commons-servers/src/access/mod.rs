//! Who may call Canopy: matching a request to a principal, and deciding it by the
//! principal's effective permissions.
//!
//! Spec: `ACC`, `ACCROL` and `ACCGRT` under
//! `.workhorse/specs/private-server/access/`.
//!
//! Every route declares the permission it needs as a clause of its `routes!`
//! entry (see `canopy_utoipa_axum::routes!`). That declaration is an OpenAPI
//! operation extension, which [`AccessMap`] reads back at startup, the way the
//! audit declarations and safety grades are read back. [`enforce`] is the layer:
//! it matches the request to one principal by the means the path it arrives on
//! fixes, loads the principal's effective permissions, refuses a request that
//! needs one the principal lacks, and leaves a [`Caller`] in the request's
//! extensions for the handler.

mod caller;
mod github;
mod layer;
mod map;
mod people;
mod resolve;

pub use caller::{Caller, Matched, refusal};
pub use github::{AUDIENCE_ENV, GithubVerifier};
pub use layer::{
	AccessPath, AccessState, authenticate, enforce, identify, note_permissions_used,
	require_operator_identity,
};
pub use map::{AccessMap, Binding, Need};
pub use people::provision_people;
pub use resolve::{Resolved, STAMP_EVERY, enrolled_key, fleet_query_token, use_dev_identity};
