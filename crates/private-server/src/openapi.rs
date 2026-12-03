use utoipa::{
	Modify, OpenApi,
	openapi::security::{ApiKey, ApiKeyValue, SecurityScheme},
};

/// Base OpenAPI document. Concrete paths and schemas are pulled in by
/// `utoipa-axum`'s `OpenApiRouter` as routes are registered.
#[derive(OpenApi)]
#[openapi(
	info(
		title = "canopy private-server",
		version = "",
		description = "Admin/operator API for the canopy fleet manager. Requests are gated behind Tailscale auth; endpoints needing a level above all additionally check the caller holds it, through the access lists or the tailnet policy.\n\nRequest bodies may be sent compressed, and this is recommended for large payloads: the server transparently decodes `Content-Encoding: gzip`, `br`, `deflate`, or `zstd`. The accepted encodings are also listed structurally in the `x-request-compression` extension.",
		contact(name = "BES Developers", email = "contact@bes.au"),
		license(name = "GPL-3.0-or-later"),
	),
	modifiers(&SecuritySchemes, &RequestCompression, &DangerReasons),
	tags(
		(name = "access", description = "Principals, their credentials and holdings, roles, tailnet and machine grants, and who may do what."),
		(name = "audit", description = "The audit log of administrative actions."),
		(name = "backups", description = "Group backup-repo onboarding, scheduling, and stats."),
		(name = "bestool", description = "Bestool SQL snippet library."),
		(name = "certificates", description = "TLS certificates: the DNS names each application holds them for, what it holds, the profile that governs them, and revocation."),
		(name = "clusters", description = "A registered Kubernetes cluster as a host in the fleet: its health, reachability, checks, and the applications it hosts."),
		(name = "commons", description = "Shared configuration and identity helpers."),
		(name = "devices", description = "Device registry, trust, and key management."),
		(name = "dns_names", description = "DNS names: the address records each application asks Canopy to publish, the requests a machine made that resolved to no application, the denials, and the pause that applies to both kinds."),
		(name = "domains", description = "Managed DNS zones and the domains each group controls."),
		(name = "healthchecks", description = "Healthcheck catalog: severities, conditional rules, and sample data."),
		(name = "homepage", description = "The operator's own homepage: the page they chose for the root, and the default the tailnet policy gives them."),
		(name = "identity", description = "Canopy as an OpenID Connect issuer: its signing keys, the relying parties it issues identity tokens for, and which machines and applications hold grants."),
		(name = "incidents", description = "Operational incidents (groups of issues against a server)."),
		(name = "ansible", description = "What Ansible is served for an environment: its machines and the variables that configure them, the lease a run holds, and the run state."),
		(name = "issues", description = "Per-server issues raised from device events."),
		(name = "kubernetes_clusters", description = "The Kubernetes cluster registry: registering a cluster and its relay, and confirming the relay is answering."),
		(name = "machines", description = "The hosts applications run on: their group, location, and monitoring."),
		(name = "maintenance", description = "Windows declaring that a server or a group is being worked on."),
		(name = "memory", description = "Incident memory: what past incidents taught, for the next investigation."),
		(name = "mcp_tokens", description = "Bearer tokens for the public MCP mount."),
		(name = "upgrade_plans", description = "Where each group is going: the version it intends to move to, and when."),
		(name = "migration_tests", description = "Where each server stands against the version it would take next."),
		(name = "reporting_schemas", description = "Which of a group's versions have a reporting schema built for them."),
		(name = "restore_replicas", description = "Managed restore replicas: capabilities, worklist, and health."),
		(name = "self_alerts", description = "Canopy's alerts about its own operation."),
		(name = "safety", description = "The operator's own safety-mode session: reading it, raising it, lowering it."),
		(name = "server_groups", description = "Application group management and group-level configuration."),
		(name = "applications", description = "Application inventory, hierarchy, and metadata."),
		(name = "silenced_refs", description = "Silencing of issues, incidents, and healthchecks."),
		(name = "sql", description = "Read-only SQL playground."),
		(name = "statuses", description = "Live server status and version-distance summaries."),
		(name = "tamanu_sign_in", description = "Signing in to a Tamanu through Canopy."),
		(name = "versions", description = "Canopy release versions and downloadable artifacts."),
		(name = "vulnerabilities", description = "Published vulnerabilities in what the production fleet runs, and their triage."),
		(name = "wal_archiving", description = "Continuous WAL archiving for postgres clusters: the switch at each layer, how each archive is faring, and the schedule base backups follow while WAL is archived."),
	),
)]
pub struct ApiDoc;

/// Advertises the request-body Content-Encodings the server accepts as the
/// top-level `x-request-compression` vendor extension. Sourced from
/// [`commons_servers::request_compression_extension`] so it tracks the actual
/// decompression layer.
struct RequestCompression;

impl Modify for RequestCompression {
	fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
		openapi.extensions = Some(
			utoipa::openapi::extensions::ExtensionsBuilder::new()
				.add(
					"x-request-compression",
					commons_servers::request_compression_extension(),
				)
				.build(),
		);
	}
}

/// Every reason a handler can be danger for, in the order the operator is given
/// them, so the interface reads the list from the document rather than keeping
/// its own copy. Merged in, so it runs after [`RequestCompression`].
struct DangerReasons;

impl Modify for DangerReasons {
	fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
		openapi
			.extensions
			.get_or_insert_with(Default::default)
			.merge(utoipa::openapi::extensions::Extensions::from_iter([(
				canopy_utoipa_axum::DANGER_REASONS_EXTENSION,
				canopy_utoipa_axum::DANGER_REASONS.to_vec(),
			)]));
	}
}

struct SecuritySchemes;

impl Modify for SecuritySchemes {
	fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
		let components = openapi.components.get_or_insert_with(Default::default);
		components.add_security_scheme(
			"tailscale-user",
			SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description(
				"Tailscale-User-Login",
				"Identity header injected by the Tailscale sidecar. Required for any caller-identifying endpoint.",
			))),
		);
		components.add_security_scheme(
			"tailscale-pm",
			SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description(
				"Tailscale-User-Login",
				"Identity header injected by the Tailscale sidecar. The login must additionally hold the PM level or above: on the PM or admin list, or granted either by the tailnet policy.",
			))),
		);
		components.add_security_scheme(
			"tailscale-admin",
			SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description(
				"Tailscale-User-Login",
				"Identity header injected by the Tailscale sidecar. The login must additionally hold the admin level: on the admin list, or granted admin by the tailnet policy.",
			))),
		);
	}
}
