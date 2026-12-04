//! The operator-surface gate for the MCP mount; the interface itself lives in
//! the `canopy-mcp` crate.
//!
//! Spec: `.workhorse/specs/private-server/mcp.md` (id `MCP`).

use std::sync::Arc;

use commons_errors::AppError;
use commons_servers::access::Caller;

/// Put the caller the access layer matched in the request's extensions for the
/// tool that writes to read. The caller's name is logged so each query is
/// attributable. What a write needs is decided by the tool, from the caller's
/// effective permissions.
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
	req.extensions_mut().insert(canopy_mcp::Caller::new(
		caller.name().to_owned(),
		caller.actor(),
		caller.is_person(),
		caller.permissions.clone(),
	));
	Ok(next.run(req).await)
}
