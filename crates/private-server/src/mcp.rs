//! The operator-surface gate for the MCP mount; the interface itself lives in
//! the `canopy-mcp` crate.
//!
//! Spec: `.workhorse/specs/private-server/mcp.md` (id `MCP`).

use std::sync::Arc;

use commons_errors::AppError;
use commons_servers::access::Caller;
use database::access::catalogue::{Noun, Verb};

/// Put the caller the access layer matched in the request's extensions for the
/// tool that writes to read. The caller's login is logged so each query is
/// attributable, and whether the caller holds the permission a write needs is
/// answered only when a write asks.
pub async fn present_caller(
	mut req: axum::extract::Request,
	next: axum::middleware::Next,
) -> Result<axum::response::Response, AppError> {
	let caller = req
		.extensions()
		.get::<Arc<Caller>>()
		.cloned()
		.ok_or(AppError::AuthMissingHeader("Tailscale-User-Login"))?;
	tracing::info!(principal = %caller.principal.name, "mcp request");
	let admin = {
		let caller = caller.clone();
		canopy_mcp::AdminCheck::new(move || {
			let admin = caller.holds(Noun::Notes, Verb::Write);
			async move { Ok(admin) }
		})
	};
	req.extensions_mut().insert(canopy_mcp::Caller::Operator {
		login: caller.name().to_owned(),
		name: caller.display_name().to_owned(),
		admin,
	});
	Ok(next.run(req).await)
}
