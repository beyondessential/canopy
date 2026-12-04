pub mod access_guard;
pub mod backup_probe;
pub mod fns;
pub mod mcp;
pub mod openapi;
pub mod run_pairing;
pub mod safety;
pub mod spa;
pub mod state;

pub fn routes(state: crate::state::AppState) -> commons_errors::Result<axum::routing::Router<()>> {
	use axum::middleware;
	use axum::routing::Router;
	use canopy_utoipa_axum::router::OpenApiRouter;
	use utoipa::OpenApi;
	use utoipa_swagger_ui::SwaggerUi;

	let (api_router, api_spec) = OpenApiRouter::with_openapi(openapi::ApiDoc::openapi())
		.merge(fns::routes())
		.split_for_parts();

	// Every graded handler is decided against the caller's session here (see the
	// SAFE spec). The grades come from the document the `routes!` entries just
	// produced, so there is one declaration per handler and no second copy to
	// drift. Applied to the API routes only: the SPA and Swagger are not the
	// operator surface.
	let safety = crate::safety::SafetyState {
		app: state.clone(),
		grades: std::sync::Arc::new(crate::safety::GradeMap::from_openapi(&api_spec)),
		touched: Default::default(),
	};
	tracing::debug!(graded = safety.grades.len(), "safety-mode grades loaded");
	// Inside it, every audited handler is held to the actions it declares (see
	// the AUD spec), read from the same document.
	let audit = commons_servers::audit::AuditState {
		db: state.db.clone(),
		map: std::sync::Arc::new(commons_servers::audit::AuditMap::from_openapi(&api_spec)),
		mount: "",
	};
	tracing::debug!(
		declared = audit.map.len(),
		audited = audit.map.audited(),
		"audit declarations loaded"
	);
	// Outside both, every request is matched to a principal and held to the
	// permission its route declares (see the ACC spec), so the layers within it
	// name the principal the request acts as.
	let access = commons_servers::access::AccessState {
		db: state.db.clone(),
		map: std::sync::Arc::new(commons_servers::access::AccessMap::from_openapi(&api_spec)),
		path: commons_servers::access::AccessPath::Operator,
		directory: state.tailnet_directory.clone(),
		cert_header: state.client_cert_header,
		github: None,
		mount: "",
	};
	let api_router = api_router
		.layer(middleware::from_fn_with_state(
			audit,
			commons_servers::audit::enforce,
		))
		.layer(middleware::from_fn_with_state(
			safety,
			crate::safety::enforce,
		))
		.layer(middleware::from_fn_with_state(
			access,
			commons_servers::access::enforce,
		));

	// Read-only fleet query interface. The access layer matches its caller to a
	// principal; each tool decides what that caller may read.
	let mcp: Router<crate::state::AppState> = Router::new()
		.fallback_service(canopy_mcp::service(state.db_read.clone(), state.db.clone()))
		.layer(middleware::from_fn(mcp::present_caller))
		.layer(middleware::from_fn_with_state(
			commons_servers::access::AccessState {
				db: state.db.clone(),
				map: Default::default(),
				path: commons_servers::access::AccessPath::Operator,
				directory: state.tailnet_directory.clone(),
				cert_header: state.client_cert_header,
				github: None,
				mount: "",
			},
			commons_servers::access::authenticate,
		));

	// Beside the API, not within it: a redirect reaches no handler and so
	// carries no safety mode, and the API's own layer refuses what it cannot
	// grade. They carry the `/api` prefix themselves.
	//
	// Nothing here is a route of the documented API, so nothing declares a
	// permission and the access layer never sees it: the document naming every
	// route's permission, the Swagger UI over it, and the SPA are kept to
	// callers that are operators at all. The API is gated by its own layer,
	// which reads the identity properly and answers a caller that has none
	// where the route allows it, so this must not cover it.
	let beside_api = Router::new()
		.merge(fns::moved_paths())
		.merge(SwaggerUi::new("/api/docs").url("/api/openapi.json", api_spec))
		.fallback(spa::handler)
		.layer(middleware::from_fn(
			commons_servers::access::require_operator_identity,
		));

	let non_public = Router::new()
		.merge(api_router)
		.merge(beside_api)
		.nest("/api/mcp", mcp);

	// Wire the backup-credential clients (STS + kube Secret store) so the nested
	// public API can issue backup credentials and serve the repo target/password,
	// not just the DB-only endpoints.
	let public_state = public_server::state::AppState::for_nested_mount(
		state.db.clone(),
		state.tailnet_directory.clone(),
		state.sts.clone(),
		state.kube.clone(),
		state.artifacts.clone(),
		state.identity.issuer().cloned(),
	)?;
	let (public_router, _) =
		public_server::audited_under(public_server::routes(), &public_state, "/public");

	Ok(Router::new()
		.nest("/public", public_router.with_state(public_state))
		.merge(non_public)
		.with_state(state))
}
