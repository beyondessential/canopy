// Seeding helpers for Playwright e2e specs. Connect once per worker
// to the per-worker Postgres database; expose typed insert helpers
// for the rows the UI tests need to see. Each helper returns the
// inserted row's id (and a few readable fields) so the test can
// assert on the value it just produced.
//
// We talk to the database directly rather than going through the
// private-server API because (a) most state we want isn't reachable
// over admin endpoints (statuses, issues, devices in arbitrary
// roles) and (b) the API enforces validation and side-effects we
// often don't want in setup (e.g. submitting a status fires events
// and opens incidents).

import { createHash, randomBytes, randomUUID } from "node:crypto";
import { Client } from "pg";

export interface Sql {
	query<R extends Record<string, unknown> = Record<string, unknown>>(
		text: string,
		params?: unknown[],
	): Promise<R[]>;
	end(): Promise<void>;
}

export async function connect(databaseUrl: string): Promise<Sql> {
	const client = new Client({ connectionString: databaseUrl });
	await client.connect();
	return {
		async query<R extends Record<string, unknown> = Record<string, unknown>>(
			text: string,
			params: unknown[] = [],
		): Promise<R[]> {
			const result = await client.query(text, params);
			return result.rows as R[];
		},
		end: () => client.end(),
	};
}

function randomLabel(prefix: string): string {
	return `${prefix}-${randomBytes(4).toString("hex")}`;
}

// ── The check namespace ─────────────────────────────────────────────────────
//
// A check's identity is its source, its namespace, and its name, so a seeded
// catalog row or silence that leaves the namespace off is one ingestion could
// never produce: the UI would then be reading a row nothing files into.
// These helpers derive it the way `Namespace::of` does, so the rows a spec
// seeds are the rows a real report would have made.

/** The checks that describe the box rather than the workload on it, which is
 * how a unified push's checks are split between the two.
 *
 * A snapshot of MACHINE_SUBJECT_CHECKS in crates/commons-types/src/subject.rs.
 * `the_e2e_seed_snapshot_matches_the_subject_list`, beside that list, parses
 * this array to hold the two together, so keep the quoting as it is. */
const MACHINE_SUBJECT_CHECKS = [
	"billing_tags",
	"btrfs",
	"caddy_resolvers",
	"caddy_version",
	"caddyfile_version",
	"canopy_registration",
	"disk_free",
	"external_users",
	"held_captures",
	"inodes",
	"ips",
	"load",
	"memory",
	"munin",
	"tailscale",
	"tailscale_config",
	"time_sync",
	"uptime",
];

/** The reported detail fields that describe the box rather than the workload
 * on it.
 *
 * A snapshot of MACHINE_SUBJECT_DETAIL in crates/commons-types/src/subject.rs.
 * `the_e2e_seed_snapshot_matches_the_detail_list`, beside that list, parses
 * this array to hold the two together, so keep the quoting as it is. */
const MACHINE_SUBJECT_DETAIL = [
	"arch",
	"bestoolVersion",
	"cpuCores",
	"filesystems",
	"hostname",
	"instanceTags",
	"ipv4",
	"ipv6",
	"kernel",
	"lanIps",
	"munin",
	"nat64",
	"osKind",
	"osName",
	"osTimezone",
	"osVersion",
	"reportingSchemaVersion",
	"services",
	"totalMemoryBytes",
	"uptimeSecs",
	"virtualisation",
	"virtualised",
	"wanIpv4",
	"wanIpv6",
];

/** Split a push's detail the way ingestion does: the box's fields to the
 * machine, everything else to the application. */
export function splitDetail(extra: Record<string, unknown>): {
	machine: Record<string, unknown>;
	application: Record<string, unknown>;
} {
	const machine: Record<string, unknown> = {};
	const application: Record<string, unknown> = {};
	for (const [key, value] of Object.entries(extra)) {
		if (MACHINE_SUBJECT_DETAIL.includes(key)) machine[key] = value;
		else application[key] = value;
	}
	return { machine, application };
}

/** Sources whose check names canopy curates itself. Their names mean one
 * thing fleet-wide, so they are namespaced flat. */
const RESERVED_SOURCES = ["canopy", "manual", "kubernetes"];

/** The two namespace columns, as `Namespace::to_columns` writes them. */
export interface SeedNamespace {
	subject: string | null;
	applicationType: string | null;
}

/** The namespace a check lands in: flat for a curated source, and otherwise
 * that of the target it was filed against, whatever the check is called. Pass
 * the type of the application it was filed against, or `null` for a machine. */
export function namespaceOf(
	source: string,
	applicationType: string | null,
): SeedNamespace {
	if (RESERVED_SOURCES.includes(source)) {
		return { subject: null, applicationType: null };
	}
	if (applicationType === null) {
		return { subject: "machine", applicationType: null };
	}
	return { subject: "application", applicationType };
}

/** What kind of application a seeded row is, for the namespace its checks
 * land in. Falls back to a Tamanu central, which is what `seedServer`
 * defaults to. */
async function applicationTypeOf(sql: Sql, applicationId: string): Promise<string> {
	const rows = await sql.query<{ type: string }>(
		"SELECT type FROM applications WHERE id = $1",
		[applicationId],
	);
	return rows[0]?.type ?? "tamanu-central";
}

/** Wipe every table this suite seeds into. Use from a `beforeEach`
 * when a test needs to make assertions that depend on the absence
 * of data (the "empty state" UI banners, mostly). Fast — single
 * statement with CASCADE. */
export async function resetSeededTables(sql: Sql): Promise<void> {
	await sql.query(
		"TRUNCATE statuses, application_reported_detail, machine_reported_detail, issues, credentials, applications, machines, server_groups, server_group_domains, principals, versions, tailscale_users, check_policies, scoped_check_policies, source_policies, server_group_backup_config, server_group_backup_schedule, machine_backup_capabilities, backup_requests, backup_runs, backup_run_progress, backup_repo_stats, backup_maintenance_runs, backup_credential_issuances, wal_archiving_switch, wal_archives, backup_archiving_schedules, machine_schedule_chain, restore_replicas, restore_consumer_capabilities, backup_restore_checks, migration_tests, migration_timings, reporting_schema_builds, reporting_schema_requests, migration_test_requests, upgrade_plans, maintenance_windows, ansible_variables, ansible_leases, ansible_catalogue, version_known_issues, recovery_vault_writes, application_names, application_certificate_names, application_certificates, kubernetes_clusters, compromised_keys, relying_parties, identity_keys, vulnerabilities, repository_reads, repository_packages RESTART IDENTITY CASCADE",
	);
	// Grants naming a group go with the groups, and the truncate cascades to
	// every grant, so put back the four the migration seeds.
	await sql.query(
		`INSERT INTO grants (origin, name, is_default, capability_key, capability_operator, capability_value)
		 VALUES ('tailnet', 'admin', false, 'admin', 'equals', 'true'::jsonb),
		        ('tailnet', 'pm', false, 'pm', 'equals', 'true'::jsonb)`,
	);
	await sql.query(
		"INSERT INTO grants (origin, is_default) VALUES ('tailnet', true), ('machine', true)",
	);
	await sql.query(
		`INSERT INTO grant_roles (grant_id, role_id)
		 SELECT g.id, r.id FROM grants g JOIN roles r ON (
			(g.origin = 'tailnet' AND g.name = 'admin' AND r.name = 'admin')
			OR (g.origin = 'tailnet' AND g.name = 'pm' AND r.name = 'pm')
			OR (g.origin = 'tailnet' AND g.is_default AND r.name = 'everyone')
			OR (g.origin = 'machine' AND g.is_default AND r.name = 'fleet-machine'))`,
	);
	// The truncate takes the migration-seeded nil "Canopy" application with
	// it; self-alerts attach to that row, so put it back.
	// The machine goes back with it: an application runs on exactly one, and
	// the split's backfill gave this row a machine sharing its id.
	await sql.query(
		"INSERT INTO machines (id, name) VALUES ('00000000-0000-0000-0000-000000000000', 'Canopy')",
	);
	await sql.query(
		"INSERT INTO applications (id, type, name, host, machine_id) VALUES ('00000000-0000-0000-0000-000000000000', 'canopy', 'Canopy', 'http://localhost', '00000000-0000-0000-0000-000000000000')",
	);
	// Same for the migration's one seeded source policy: tamanu reports on
	// its own schedule, so its silence is not a reachability signal.
	await sql.query(
		"INSERT INTO source_policies (source, reachability) VALUES ('tamanu', 'quiet')",
	);
	// And the catalog row the server registers at startup for canopy's own
	// reachability check: every server presents a passing reachability, and
	// that presentation is gated on this row existing.
	await sql.query(
		"INSERT INTO check_policies (source, check_name, ceiling, reviewed_at, reviewed_by) \
		 VALUES ('canopy', 'reachability', 'failed', NOW(), 'canopy')",
	);
}

export interface SeededServerGroup {
	id: string;
	name: string;
}

export async function seedServerGroup(
	sql: Sql,
	opts: {
		name?: string;
		notes?: string;
		tags?: Record<string, string>;
		/** Slack open cooldown in seconds. Omit to keep the migration default. */
		slackOpenDelaySeconds?: number;
		/** Incident linger window in seconds. Omit to keep the migration default. */
		slackCloseDelaySeconds?: number;
		/** The project details, each unset when omitted. */
		project?: string;
		pmInCharge?: string;
		groundContact?: string;
	} = {},
): Promise<SeededServerGroup> {
	const id = randomUUID();
	const name = opts.name ?? randomLabel("group");
	const columns = ["id", "name", "notes", "tags"];
	const values: unknown[] = [
		id,
		name,
		opts.notes ?? "",
		JSON.stringify(opts.tags ?? {}),
	];
	const exprs = ["$1", "$2", "$3", "$4::jsonb"];
	if (opts.slackOpenDelaySeconds !== undefined) {
		columns.push("slack_open_delay");
		values.push(opts.slackOpenDelaySeconds);
		exprs.push(`make_interval(secs => $${values.length})`);
	}
	if (opts.slackCloseDelaySeconds !== undefined) {
		columns.push("slack_close_delay");
		values.push(opts.slackCloseDelaySeconds);
		exprs.push(`make_interval(secs => $${values.length})`);
	}
	for (const [column, value] of [
		["project", opts.project],
		["pm_in_charge", opts.pmInCharge],
		["ground_contact", opts.groundContact],
	] as const) {
		if (value === undefined) continue;
		columns.push(column);
		values.push(value);
		exprs.push(`$${values.length}`);
	}
	await sql.query(
		`INSERT INTO server_groups (${columns.join(", ")})
		 VALUES (${exprs.join(", ")})`,
		values,
	);
	return { id, name };
}

export type ServerRank = "production" | "clone" | "demo" | "test" | "dev";
export type ApplicationType =
	| "tamanu-central"
	| "tamanu-facility"
	| "senaite"
	| "canopy";

export interface SeededServer {
	id: string;
	/** `null` when the application was seeded unnamed, which is how one Canopy
	 * learned about from a report arrives: a name is the operator's to set. */
	name: string | null;
	host: string | null;
	type: ApplicationType;
	rank: ServerRank | null;
	/** The box this workload runs on. */
	machineId: string;
}

/** A box on its own, with no workload on it — the state a machine is in
 * between an operator adding it and the first report arriving. */
export async function seedMachine(
	sql: Sql,
	opts: {
		name?: string;
		groupId?: string | null;
		deviceId?: string;
		/** Unranked by default, as a box an operator has just added is. */
		rank?: ServerRank | null;
	} = {},
): Promise<{ id: string; name: string }> {
	const id = randomUUID();
	const name = opts.name ?? randomLabel("box");
	await sql.query(
		`INSERT INTO machines (id, name, group_id, device_id, rank) VALUES ($1, $2, $3, $4, $5)`,
		[id, name, opts.groupId ?? null, opts.deviceId ?? null, opts.rank ?? null],
	);
	return { id, name };
}

/** What a box reports about itself. */
export async function seedMachineReport(
	sql: Sql,
	opts: {
		machineId: string;
		source?: string;
		extra?: Record<string, unknown>;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO machine_reported_detail (machine_id, source, extra, reported_at)
		 VALUES ($1, $2, $3::jsonb, NOW())`,
		[opts.machineId, opts.source ?? "alertd", JSON.stringify(opts.extra ?? {})],
	);
}

/** What an application last reported, written straight to the current-state
 * projection with no matching status row.
 *
 * This is the state a long-quiet application is really in: `statuses` is
 * pruned and read through a lookback window, so history from months ago is
 * gone, while the projection carries one row per (application, source) for as
 * long as the application exists. Seeding it alone gives an application that
 * has reported, just not recently, which is what separates unreachable from
 * never heard from. */
export async function seedApplicationReport(
	sql: Sql,
	opts: {
		applicationId: string;
		source?: string;
		version?: string | null;
		extra?: Record<string, unknown>;
		/** ISO 8601 timestamp or relative SQL like `NOW() - INTERVAL '90 days'`.
		 * Defaults to NOW(). */
		reportedAt?: string;
		/** What the source declares the application accepts. */
		capabilities?: string[];
	},
): Promise<void> {
	const useSqlExpr =
		opts.reportedAt !== undefined && opts.reportedAt.toUpperCase().startsWith("NOW");
	const reportedAtClause = opts.reportedAt === undefined
		? "NOW()"
		: useSqlExpr
			? opts.reportedAt
			: "$6";
	const params: unknown[] = [
		opts.applicationId,
		opts.source ?? "alertd",
		JSON.stringify(opts.extra ?? {}),
		opts.version ?? null,
		opts.capabilities ?? [],
	];
	if (!useSqlExpr && opts.reportedAt !== undefined) params.push(opts.reportedAt);
	await sql.query(
		`INSERT INTO application_reported_detail (application_id, source, extra, version, capabilities, reported_at)
		 VALUES ($1, $2, $3::jsonb, $4, $5, ${reportedAtClause})
		 ON CONFLICT (application_id, source) DO UPDATE
		 SET extra = EXCLUDED.extra, version = EXCLUDED.version,
		     capabilities = EXCLUDED.capabilities, reported_at = EXCLUDED.reported_at`,
		params,
	);
}

export async function seedServer(
	sql: Sql,
	opts: {
		/** Pass `null` for an application nobody has named. */
		name?: string | null;
		/** Its configured URL. Pass `null` for one configured with none. */
		host?: string | null;
		/** What the application is. Defaults to a Tamanu central. */
		type?: ApplicationType;
		/** Defaults to the rank of the box it goes on, or production for a box
		 * of its own or one not yet ranked. Pass `null` for a pending
		 * application, which only an unranked box can carry: on a ranked box
		 * it takes the box's rank. */
		rank?: ServerRank | null;
		groupId?: string | null;
		deviceId?: string;
		notes?: string;
		tags?: Record<string, string>;
		/** Whether canopy actively monitors this server. Off by default so
		 * e2e seeds don't accidentally trip the reachability sweep. */
		isMonitored?: boolean;
		/** Threshold in seconds; defaults to 600 (10 min). Must be > 0. */
		alertWhenDownFor?: number;
		/** Whether the server may manage its own DNS records / obtain its own
		 * TLS certificates under its group's domains. Both off by default, as
		 * they are for a real server. */
		mayManageDns?: boolean;
		mayManageTls?: boolean;
		/** The box to put this workload on. Omit for a box of its own; pass
		 * another application's `machineId` for the two-workloads-on-one-box
		 * case. */
		machineId?: string;
		/** Give the application its box's id, the state a migration left some
		 * in. Only for a box of its own. */
		sharesMachineId?: boolean;
		/** Whether the application has reported, which is what makes a box
		 * without a bound device one a run can reach. */
		reported?: boolean;
		/** The key its reporter names it by. */
		reportedKey?: string;
	} = {},
): Promise<SeededServer> {
	const machineId = opts.machineId ?? randomUUID();
	const id = opts.sharesMachineId ? machineId : randomUUID();
	const name = opts.name === null ? null : (opts.name ?? randomLabel("srv"));
	const host =
		opts.host === null
			? null
			: (opts.host ?? `https://${randomLabel("host")}.e2e.invalid`);
	const type = opts.type ?? "tamanu-central";
	let rank: ServerRank | null;
	if (opts.rank !== undefined) {
		rank = opts.rank;
	} else if (opts.machineId !== undefined) {
		// A box's workloads share its rank, which the schema holds.
		const rows = await sql.query<{ rank: ServerRank | null }>(
			`SELECT rank FROM machines WHERE id = $1`,
			[opts.machineId],
		);
		rank = rows[0]?.rank ?? "production";
	} else {
		rank = "production";
	}
	const isMonitored = opts.isMonitored ?? false;
	const alertWhenDownFor = opts.alertWhenDownFor ?? 600;
	// A box of its own for each seeded workload unless the caller names one,
	// carrying the same group so the machine and the application agree on
	// which group they're in.
	//
	// An identity belongs to the box, so a seeded device binds to the machine.
	// Anything that resolves a device to what it speaks for — backups, reports —
	// goes through the machine.
	if (opts.machineId === undefined) {
		await sql.query(
			`INSERT INTO machines (id, name, group_id, device_id) VALUES ($1, $2, $3, $4)`,
			// A machine is always named, whether or not the workload on it is.
			[
				machineId,
				name ?? randomLabel("box"),
				opts.groupId ?? null,
				opts.deviceId ?? null,
			],
		);
	}
	await sql.query(
		`INSERT INTO applications (id, name, host, type, rank, group_id, is_monitored, alert_when_down_for, notes, tags, may_manage_dns, may_manage_tls, machine_id, registered_at, reported_key)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10::jsonb, $11, $12, $13,
		         CASE WHEN $14::boolean THEN NOW() ELSE NULL END, $15)`,
		[
			id,
			name,
			host,
			type,
			rank,
			opts.groupId ?? null,
			isMonitored,
			alertWhenDownFor,
			opts.notes ?? "",
			JSON.stringify(opts.tags ?? {}),
			opts.mayManageDns ?? false,
			opts.mayManageTls ?? false,
			machineId,
			opts.reported ?? false,
			opts.reportedKey ?? null,
		],
	);
	return { id, name, host, type, rank, machineId };
}

export interface SeededDevice {
	id: string;
	role: string;
}

/** The role a device of this `role` holds, by the name the role catalogue
 * gives it. A machine holds `fleet-machine` through the default machine grant,
 * so it is given no holding of its own. */
const DEVICE_ROLES: Record<string, string | null> = {
	machine: null,
	server: null,
	"backup-restore": "restore-consumer",
	relay: "relay",
	releaser: "releaser",
	admin: "admin",
};

export async function seedDevice(
	sql: Sql,
	opts: { role?: string; tailscaleNodeName?: string } = {},
): Promise<SeededDevice> {
	const id = randomUUID();
	const role = opts.role ?? "machine";
	if (!(role in DEVICE_ROLES)) throw new Error(`seedDevice: no role called ${role}`);
	const held = DEVICE_ROLES[role];
	await sql.query(
		`INSERT INTO principals (id, kind, name)
		 VALUES ($1::uuid, $2::text, 'seed-' || $1::text)`,
		[id, held === null ? "machine" : "service"],
	);
	if (held !== null) {
		await sql.query(
			`INSERT INTO holdings (principal_id, role_id, reason, given_by)
			 SELECT $1::uuid, id, 'seed', 'seed' FROM roles WHERE name = $2`,
			[id, held],
		);
	}
	if (opts.tailscaleNodeName) {
		// A tailnet node is named by its node id, with the hostname a label on
		// it, so a seeded name carries an id of its own.
		await sql.query(
			`INSERT INTO credentials (principal_id, kind, node_id, node_name)
			 VALUES ($1::uuid, 'tailnet_node', 'nodekey:' || $1::text, $2)`,
			[id, opts.tailscaleNodeName],
		);
	}
	return { id, role };
}

/** Add a device_key row for a device (active or inactive). */
export async function seedDeviceKey(
	sql: Sql,
	opts: {
		deviceId: string;
		name?: string;
		isActive?: boolean;
		keyData?: Buffer;
		/** Whether the box has authenticated with it over mutual TLS. */
		authenticated?: boolean;
	},
): Promise<{ id: string }> {
	const id = randomUUID();
	await sql.query(
		`INSERT INTO credentials (id, principal_id, kind, name, revoked_at, revoked_by, key_data, last_matched_at)
		 VALUES ($1, $2, 'enrolled_key', $3,
			CASE WHEN $4::boolean THEN NULL ELSE NOW() END,
			CASE WHEN $4::boolean THEN NULL ELSE 'seed' END,
			$5, CASE WHEN $6::boolean THEN NOW() ELSE NULL END)`,
		[
			id,
			opts.deviceId,
			opts.name ?? randomLabel("key"),
			opts.isActive ?? true,
			opts.keyData ?? randomBytes(32),
			opts.authenticated ?? false,
		],
	);
	return { id };
}

/** A connection an identity made to canopy, carrying the User-Agent it
 * presented.
 *
 * The runtime an application reports is read out of this when a push doesn't
 * name one, so it goes on the identity bound to the application's *machine*,
 * not on whichever identity happened to file a push. */
export async function seedDeviceConnection(
	sql: Sql,
	opts: { deviceId: string; userAgent: string; ip?: string },
): Promise<{ id: string }> {
	const id = randomUUID();
	await sql.query(
		`INSERT INTO device_connections (id, device_id, ip, user_agent)
		 VALUES ($1, $2, $3, $4)`,
		[id, opts.deviceId, opts.ip ?? "203.0.113.7", opts.userAgent],
	);
	return { id };
}

export interface SeededStatus {
	id: string;
	createdAt: string;
}

export async function seedStatus(
	sql: Sql,
	opts: {
		serverId: string;
		deviceId?: string | null;
		version?: string | null;
		healthy?: boolean;
		health?: unknown[];
		extra?: Record<string, unknown>;
		/** Reporting source. Defaults to `alertd`, as ingestion does. */
		source?: string;
		/** ISO 8601 timestamp or relative SQL like `NOW() - INTERVAL '1 hour'`.
		 * Defaults to NOW(). */
		createdAt?: string;
	},
): Promise<SeededStatus> {
	const id = randomUUID();
	const source = opts.source ?? "alertd";
	const useSqlExpr =
		opts.createdAt !== undefined && opts.createdAt.toUpperCase().startsWith("NOW");
	const createdAtClause = opts.createdAt === undefined
		? "NOW()"
		: useSqlExpr
			? opts.createdAt
			: "$9";
	const params: unknown[] = [
		id,
		opts.serverId,
		opts.deviceId ?? null,
		opts.version ?? null,
		opts.healthy ?? true,
		JSON.stringify(opts.health ?? []),
		JSON.stringify(opts.extra ?? {}),
		source,
	];
	if (!useSqlExpr && opts.createdAt !== undefined) params.push(opts.createdAt);
	const rows = await sql.query<{ created_at: string }>(
		`INSERT INTO statuses
		 (id, server_id, device_id, version, healthy, health, extra, source, created_at)
		 VALUES ($1, $2, $3, $4, $5, $6::jsonb, $7::jsonb, $8, ${createdAtClause})
		 RETURNING created_at`,
		params,
	);

	const machineRows = await sql.query<{ machine_id: string }>(
		"SELECT machine_id FROM applications WHERE id = $1",
		[opts.serverId],
	);
	const machineId = machineRows[0]?.machine_id ?? null;

	// Mirror ingestion: the push is the source's current detail, which is what
	// the live figures read — they never search status history. Ordered by the
	// status's own timestamp so out-of-order seeding still resolves
	// newest-wins correctly.
	//
	// Ingestion splits the push by grain, so the seed does too: a field about
	// the box is the machine's report, and a fleet spread that counts machines
	// reads it there. Writing it all to the application would make a
	// two-workload box report the same fact twice.
	const detail = splitDetail(opts.extra ?? {});
	await sql.query(
		`INSERT INTO application_reported_detail (application_id, source, extra, version, reported_at)
		 VALUES ($1, $2, $3::jsonb, $4, $5)
		 ON CONFLICT (application_id, source) DO UPDATE
		 SET extra = EXCLUDED.extra, version = EXCLUDED.version, reported_at = EXCLUDED.reported_at
		 WHERE application_reported_detail.reported_at <= EXCLUDED.reported_at`,
		[
			opts.serverId,
			source,
			JSON.stringify(detail.application),
			opts.version ?? null,
			rows[0]!.created_at,
		],
	);
	if (machineId !== null && Object.keys(detail.machine).length > 0) {
		await sql.query(
			`INSERT INTO machine_reported_detail (machine_id, source, extra, reported_at)
			 VALUES ($1, $2, $3::jsonb, $4)
			 ON CONFLICT (machine_id, source) DO UPDATE
			 SET extra = EXCLUDED.extra, reported_at = EXCLUDED.reported_at
			 WHERE machine_reported_detail.reported_at <= EXCLUDED.reported_at`,
			[machineId, source, JSON.stringify(detail.machine), rows[0]!.created_at],
		);
	}

	// Mirror ingestion: each check in the push has a check-state row, which
	// is what the health rollup and attention pages read. Degraded checks
	// carry the degraded-streak stamps; healthy ones record inactive state.
	// The reporting application's type decides the namespace a check that
	// names the workload belongs to.
	const applicationType = await applicationTypeOf(sql, opts.serverId);
	// Ingestion splits a unified push by each check's subject: a check about
	// the box files against the machine, not against the workload that
	// happened to report it. Seeded state has to land the same way or a box
	// with two workloads reads as two sets of the same facts.
	for (const entry of (opts.health ?? []) as Record<string, unknown>[]) {
		const check = entry.check;
		if (typeof check !== "string") continue;
		const result =
			typeof entry.result === "string"
				? entry.result
				: typeof entry.healthy === "boolean"
					? entry.healthy
						? "passed"
						: "failed"
					: null;
		if (result === null) continue;
		// Mirror ingestion's upsert_default: a check-state only presents and
		// counts if a live catalog row backs it, in the namespace the reporter
		// files into. Never clobbers an explicit seedCheckPolicy for the same
		// entry.
		const onMachine = machineId !== null && MACHINE_SUBJECT_CHECKS.includes(check);
		const ns = namespaceOf(source, onMachine ? null : applicationType);
		await sql.query(
			`INSERT INTO check_policies (source, subject, application_type, check_name)
			 VALUES ($1, $2, $3, $4)
			 ON CONFLICT (source, subject, application_type, check_name) DO NOTHING`,
			[source, ns.subject, ns.applicationType, check],
		);
		const degraded = ["failed", "warning", "broken"].includes(result);
		await sql.query(
			`INSERT INTO issues
			 (application_id, machine_id, source, ref, check_name, observed_result, effective_result, detail, message, active, first_seen, last_seen, degraded_since, last_degraded_at)
			 VALUES ($1, $11, $10, $2, $3, $4, $4, $5::jsonb, $6, $7, NOW(), NOW(), $8, $9)
			 ON CONFLICT DO NOTHING`,
			[
				onMachine ? null : opts.serverId,
				`health/${check}`,
				check,
				result,
				JSON.stringify(entry),
				`Health check '${check}' ${degraded ? "degraded" : "recorded"}`,
				degraded,
				degraded ? new Date().toISOString() : null,
				degraded ? new Date().toISOString() : null,
				source,
				onMachine ? machineId : null,
			],
		);
	}

	return { id, createdAt: String(rows[0]!.created_at) };
}

/** Stability record for a check state previously seeded via `seedStatus`
 * (or `seedIssue`), keyed by the (server, source, ref) it created.
 * `transitions` is the healthy↔degraded ring, oldest first; `dutyBuckets`
 * maps hour-of-week bucket indexes (UTC, Monday 00:00 = 0) to
 * [observations, degraded] pairs, all other buckets zero. */
export async function seedCheckStability(
	sql: Sql,
	opts: {
		serverId: string;
		source?: string;
		check: string;
		observations?: number;
		degradedObservations?: number;
		transitions?: Array<{ at: string; degraded: boolean }>;
		dutyBuckets?: Record<number, [number, number]>;
	},
): Promise<void> {
	const transitions = opts.transitions ?? [];
	const duty: [number, number][] = Array.from({ length: 168 }, (_, i) => {
		const bucket = opts.dutyBuckets?.[i];
		return bucket ? [bucket[0], bucket[1]] : [0, 0];
	});
	const last = transitions[transitions.length - 1];
	await sql.query(
		`INSERT INTO check_stability
		 (issue_id, observations, degraded_observations, last_observed_at, last_observed_degraded, transitions, duty_cycle)
		 SELECT id, $4, $5, $6::timestamptz, $7, $8::jsonb, $9::jsonb
		 FROM issues WHERE application_id = $1 AND source = $2 AND ref = $3`,
		[
			opts.serverId,
			opts.source ?? "alertd",
			`health/${opts.check}`,
			opts.observations ?? transitions.length,
			opts.degradedObservations ?? transitions.filter((t) => t.degraded).length,
			last?.at ?? null,
			last?.degraded ?? null,
			JSON.stringify(transitions),
			JSON.stringify(duty),
		],
	);
}

export interface SeededCheckPolicy {
	source: string;
	checkName: string;
	namespace: SeedNamespace;
}

/** Policy row for a (source, check), as ingestion would have upserted
 * (plus an operator-set ceiling). Upserts so tests can call it without
 * worrying whether ingestion already created a default row. */
export async function seedCheckPolicy(
	sql: Sql,
	opts: {
		checkName: string;
		source?: string;
		ceiling?: string;
		escalates?: boolean;
		notes?: string | null;
		documentation?: string | null;
		/** Fleet-wide last-seen, as the liveness reconciler would set it.
		 * Backdate it past 7 days to make the check a decommissioning
		 * candidate ("gone quiet"). */
		lastSeen?: string | null;
		decommissionedAt?: string | null;
		/** Which application type reports it, or `null` for a check a machine
		 * reports. Defaults to a Tamanu central, as `seedServer` does. */
		applicationType?: ApplicationType | null;
	},
): Promise<SeededCheckPolicy> {
	const source = opts.source ?? "alertd";
	const namespace = namespaceOf(
		source,
		opts.applicationType === undefined ? "tamanu-central" : opts.applicationType,
	);
	await sql.query(
		`INSERT INTO check_policies (source, subject, application_type, check_name, ceiling, escalates, notes, documentation, last_seen, decommissioned_at)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
		 ON CONFLICT (source, subject, application_type, check_name)
		 DO UPDATE SET ceiling = EXCLUDED.ceiling, escalates = EXCLUDED.escalates, notes = EXCLUDED.notes, documentation = EXCLUDED.documentation, last_seen = EXCLUDED.last_seen, decommissioned_at = EXCLUDED.decommissioned_at`,
		[
			source,
			namespace.subject,
			namespace.applicationType,
			opts.checkName,
			opts.ceiling ?? "warning",
			opts.escalates ?? false,
			opts.notes ?? null,
			opts.documentation ?? null,
			opts.lastSeen ?? null,
			opts.decommissionedAt ?? null,
		],
	);
	return { source, checkName: opts.checkName, namespace };
}

/** The check name a silence ref maps to in scoped-policy storage:
 * refs of source-reported checks carry the `health/` prefix. */
function refToCheck(ref: string): string {
	return ref.startsWith("health/") ? ref.slice("health/".length) : ref;
}

/** Server-scope silence for a `(source, ref)` pair, as the UI's
 * silence button would create: a scoped check policy with a skipped
 * ceiling. For a healthcheck, pass `ref: "health/<check>"` (source
 * defaults to "alertd"). */
export async function seedServerSilencedRef(
	sql: Sql,
	opts: {
		serverId: string;
		ref: string;
		source?: string;
		createdBy?: string | null;
		/** Silence one instance of the check, by key, rather than all of it. */
		instance?: string | null;
	},
): Promise<void> {
	const source = opts.source ?? "alertd";
	const check = refToCheck(opts.ref);
	// A silence names a check, so it names a namespace: quieting one
	// application type's check leaves another type's same-named check alone.
	const ns = namespaceOf(source, await applicationTypeOf(sql, opts.serverId));
	await sql.query(
		`INSERT INTO scoped_check_policies (application_id, source, subject, application_type, check_name, ceiling, created_by, instance_key)
		 VALUES ($1, $2, $3, $4, $5, 'skipped', $6, $7)
		 ON CONFLICT DO NOTHING`,
		[
			opts.serverId,
			source,
			ns.subject,
			ns.applicationType,
			check,
			opts.createdBy ?? null,
			opts.instance ?? null,
		],
	);
}

/** Group-scope silence for a `(source, ref)` pair; see
 * {@link seedServerSilencedRef}. */
export async function seedGroupSilencedRef(
	sql: Sql,
	opts: {
		groupId: string;
		ref: string;
		source?: string;
		createdBy?: string | null;
		/** Which application type's check is silenced, or `null` for the check
		 * a machine reports. A group spans several, so the same name reported by
		 * another type is another silence. Defaults to a Tamanu central, as
		 * `seedServer` does. */
		applicationType?: ApplicationType | null;
		/** Silence one instance of the check, by key, rather than all of it. */
		instance?: string | null;
	},
): Promise<void> {
	const source = opts.source ?? "alertd";
	const check = refToCheck(opts.ref);
	const ns = namespaceOf(
		source,
		opts.applicationType === undefined ? "tamanu-central" : opts.applicationType,
	);
	await sql.query(
		`INSERT INTO scoped_check_policies (server_group_id, source, subject, application_type, check_name, ceiling, created_by, instance_key)
		 VALUES ($1, $2, $3, $4, $5, 'skipped', $6, $7)
		 ON CONFLICT DO NOTHING`,
		[
			opts.groupId,
			source,
			ns.subject,
			ns.applicationType,
			check,
			opts.createdBy ?? null,
			opts.instance ?? null,
		],
	);
}

/** Results most urgent first, as the check settles on its instances. */
const URGENCY = ["failed", "warning", "broken", "passed", "skipped"];

/** One instance of a seeded instanced check. */
export interface SeedInstance {
	/** What the instance observed. */
	result: "failed" | "warning" | "passed" | "skipped";
	/** What policy graded it to; defaults to what it observed. */
	effective?: "failed" | "warning" | "passed" | "skipped";
	label?: string;
	detail?: Record<string, unknown>;
}

/** An application's check state for a check with instances, as ingestion
 * stores one: every instance by key in `issues.instances`, the shared fields
 * in `detail`, the check settled on its most urgent instance that was not
 * skipped, and the grading inputs kept beside them so a silence set from the
 * interface can re-grade it. The catalog entry is reviewed at a `failed`
 * ceiling, so an instance's failure stays a failure when it is re-graded.
 * spec: CHK#checks-with-instances */
export async function seedInstancedCheck(
	sql: Sql,
	opts: {
		serverId: string;
		check: string;
		source?: string;
		/** The fields every instance shares. */
		detail?: Record<string, unknown>;
		instances: Record<string, SeedInstance>;
	},
): Promise<SeededIssue> {
	const id = randomUUID();
	const source = opts.source ?? "alertd";
	const ns = namespaceOf(source, await applicationTypeOf(sql, opts.serverId));
	await sql.query(
		`INSERT INTO check_policies (source, subject, application_type, check_name, ceiling, reviewed_at, reviewed_by)
		 VALUES ($1, $2, $3, $4, 'failed', NOW(), 'e2e')
		 ON CONFLICT (source, subject, application_type, check_name)
		 DO UPDATE SET ceiling = 'failed', reviewed_at = NOW(), reviewed_by = 'e2e'`,
		[source, ns.subject, ns.applicationType, opts.check],
	);
	const stored: Record<string, unknown> = {};
	for (const [key, instance] of Object.entries(opts.instances)) {
		stored[key] = {
			...(instance.label ? { label: instance.label } : {}),
			observed: instance.result,
			effective: instance.effective ?? instance.result,
			...(instance.detail ? { detail: instance.detail } : {}),
		};
	}
	const settle = (results: string[]): string => {
		const counted = results.filter((r) => r !== "skipped");
		if (counted.length === 0) return "skipped";
		return counted.sort((a, b) => URGENCY.indexOf(a) - URGENCY.indexOf(b))[0]!;
	};
	const instances = Object.entries(opts.instances);
	const observed = settle(instances.map(([, i]) => i.result));
	const effective = settle(instances.map(([, i]) => i.effective ?? i.result));
	const degraded = instances.filter(([, i]) =>
		["failed", "warning"].includes(i.effective ?? i.result),
	);
	const active = degraded.length > 0;
	const name = (key: string) => opts.instances[key]!.label ?? key;
	const title = `Health check '${opts.check}' is degraded`;
	const message = active
		? `${opts.check} is degraded for ${degraded.length} of ${instances.length} instances: ${degraded
				.map(([key, i]) => `${name(key)} (${i.effective ?? i.result})`)
				.join(", ")}`
		: `${opts.check}: no instance is degraded`;
	await sql.query(
		`INSERT INTO issues
		 (id, application_id, source, ref, check_name, observed_result, effective_result, detail, instances, grading_context, message, title, description, active, first_seen, last_seen, degraded_since, last_degraded_at)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8::jsonb, $9::jsonb, '{"status": {}, "tags": {}}'::jsonb, $10, $11, $12, $13, NOW(), NOW(), $14, $14)`,
		[
			id,
			opts.serverId,
			source,
			`health/${opts.check}`,
			opts.check,
			observed,
			effective,
			JSON.stringify(opts.detail ?? {}),
			JSON.stringify(stored),
			message,
			title,
			active ? title : null,
			active,
			active ? new Date().toISOString() : null,
		],
	);
	return { id };
}

/** Cache row for a Tailscale user's display info, as the auth layer
 * would have upserted it. Used to test avatar/name enrichment. */
export async function seedTailscaleUser(
	sql: Sql,
	opts: { login: string; name?: string; profilePic?: string | null },
): Promise<void> {
	await sql.query(
		`INSERT INTO tailscale_users (login, name, profile_pic) VALUES ($1, $2, $3)`,
		[
			opts.login,
			opts.name ?? opts.login.split("@")[0]!,
			opts.profilePic ?? null,
		],
	);
}

export interface SeededIssue {
	id: string;
}

export async function seedIssue(
	sql: Sql,
	opts: {
		/** Server-scoped issue. Mutually exclusive with `serverGroupId` — the
		 * `issues` scope CHECK allows at most one set. */
		serverId?: string | null;
		/** Machine-scoped issue: a fact about the box rather than a workload on
		 * it. Mutually exclusive with the other two. */
		machineId?: string | null;
		/** Cluster-scoped issue: a condition its relay filed about the cluster.
		 * Mutually exclusive with the others. */
		clusterId?: string | null;
		/** Group-scoped issue (e.g. a backup issue spanning the group). When set,
		 * leave `serverId` unset so the row satisfies the scope constraint.
		 * Leaving all unset seeds a canopy-wide issue (a self-alert). */
		serverGroupId?: string | null;
		source?: string;
		ref?: string;
		severity?: string;
		message?: string;
		description?: string | null;
		active?: boolean;
		deviceId?: string | null;
		/** Mark the issue resolved. `resolvedBy` null (with `resolved: true`)
		 * is the "retired on its own" case — the healthcheck recovered with
		 * no operator attributed. A login string attributes it to that
		 * operator (seed a matching tailscale_user for the name lookup). */
		resolved?: boolean;
		resolvedBy?: string | null;
		resolvedReason?: string | null;
		/** ISO 8601 timestamp for `first_seen`. Defaults to NOW(). Set it in
		 * the past to test "since when" displays (e.g. the per-healthcheck
		 * page's failing-since column). */
		firstSeen?: string;
		/** ISO 8601 timestamp for `last_seen`: when the source last reported
		 * the check. Defaults to NOW(). Set it in the past to seed a source gone
		 * quiet, or a check its source has stopped reporting. */
		lastSeen?: string;
		/** Structured detail the condition attached, as the filing path stores
		 * it. The self-alert surface links from this. */
		detail?: unknown;
	},
): Promise<SeededIssue> {
	const id = randomUUID();
	const resolved = opts.resolved ?? false;
	const active = resolved ? false : (opts.active ?? true);
	const severity = opts.severity ?? "error";
	// Mirror the filing path's result stamping so seeded rows look like
	// real check state: active rows degraded per the legacy severity the
	// caller speaks, closed rows recovered. Critical means escalating.
	const result = !active
		? "passed"
		: severity === "warning"
			? "warning"
			: "failed";
	const check = (opts.ref ?? "health").replace(/^health\//, "");
	// A server-scoped check-state only presents/counts if a live catalog row
	// backs it (mirrors ingestion's upsert_default); never clobbers an
	// explicit seedCheckPolicy for the same (source, check).
	if (opts.serverId || opts.machineId || opts.clusterId) {
		const source = opts.source ?? "alertd";
		// The namespace follows the target: a server-scoped issue is its
		// application type's, anything else the machine's.
		const ns = namespaceOf(
			source,
			opts.serverId ? await applicationTypeOf(sql, opts.serverId) : null,
		);
		await sql.query(
			`INSERT INTO check_policies (source, subject, application_type, check_name)
			 VALUES ($1, $2, $3, $4)
			 ON CONFLICT (source, subject, application_type, check_name) DO NOTHING`,
			[source, ns.subject, ns.applicationType, check],
		);
	}
	// Every seeded issue was degraded at some point — that's what makes it
	// an issue rather than healthy check state, which the listings exclude.
	await sql.query(
		`INSERT INTO issues
		 (id, application_id, machine_id, server_group_id, kubernetes_cluster_id, device_id, source, ref, check_name, observed_result, effective_result, escalates, message, description, active, first_seen, last_seen, resolved_at, resolved_by, resolved_reason, degraded_since, last_degraded_at, detail)
		 VALUES ($1, $2, $3, $4, $20, $5, $6, $7, $8, $9, $9, $10, $11, $12, $13, COALESCE($14::timestamptz, NOW()), COALESCE($21::timestamptz, NOW()), $15, $16, $17, $18, NOW(), $19)`,
		[
			id,
			opts.serverId ?? null,
			opts.machineId ?? null,
			opts.serverGroupId ?? null,
			opts.deviceId ?? null,
			opts.source ?? "alertd",
			opts.ref ?? "health",
			check,
			result,
			severity === "critical",
			opts.message ?? "Issue message",
			opts.description ?? null,
			active,
			opts.firstSeen ?? null,
			resolved ? new Date().toISOString() : null,
			resolved ? (opts.resolvedBy ?? null) : null,
			resolved ? (opts.resolvedReason ?? null) : null,
			active ? (opts.firstSeen ?? new Date().toISOString()) : null,
			opts.detail === undefined ? null : JSON.stringify(opts.detail),
			opts.clusterId ?? null,
			opts.lastSeen ?? null,
		],
	);
	return { id };
}

export interface SeededCluster {
	id: string;
	name: string;
}

/** A registered cluster, with the relay identity it is registered to. */
export async function seedCluster(
	sql: Sql,
	opts: { name: string; alertWhenDownForSecs?: number },
): Promise<SeededCluster> {
	const relay = await seedDevice(sql, { role: "relay" });
	const rows = await sql.query<{ id: string }>(
		`INSERT INTO kubernetes_clusters (name, relay_identity_id, registered_at, alert_when_down_for)
		 VALUES ($1, $2, NOW(), make_interval(secs => $3))
		 RETURNING id`,
		[opts.name, relay.id, opts.alertWhenDownForSecs ?? 300],
	);
	return { id: rows[0]!.id, name: opts.name };
}

export interface SeededIncident {
	id: string;
}

/** Seed an open incident directly, optionally lingering (`closingAt` set:
 * its last effective failure recovered then and it closes if things stay
 * quiet) and optionally linking issues into its timeline. */
export async function seedIncident(
	sql: Sql,
	opts: {
		/** Group the incident targets; null/absent seeds a canopy-wide one. */
		serverGroupId?: string | null;
		/** Which of the group's environments; production when absent. A canopy-wide
		 * incident has none. */
		rank?: ServerRank | null;
		/** ISO 8601; defaults to NOW(). */
		openedAt?: string;
		/** ISO 8601; sets the incident lingering since this time. */
		closingAt?: string | null;
		/** Issues to link, each with optional join/leave times. */
		issues?: Array<{
			issueId: string;
			joinedAt?: string;
			leftAt?: string | null;
		}>;
	} = {},
): Promise<SeededIncident> {
	const id = randomUUID();
	await sql.query(
		`INSERT INTO incidents (id, server_group_id, rank, opened_at, closing_at)
		 VALUES ($1, $2, $3, COALESCE($4::timestamptz, NOW()), $5::timestamptz)`,
		[
			id,
			opts.serverGroupId ?? null,
			opts.serverGroupId ? (opts.rank ?? "production") : null,
			opts.openedAt ?? null,
			opts.closingAt ?? null,
		],
	);
	for (const link of opts.issues ?? []) {
		await sql.query(
			`INSERT INTO incident_issues (incident_id, issue_id, joined_at, left_at)
			 VALUES ($1, $2, COALESCE($3::timestamptz, NOW()), $4::timestamptz)`,
			[id, link.issueId, link.joinedAt ?? null, link.leftAt ?? null],
		);
	}
	return { id };
}

/** Add an operator note to an incident's timeline. */
export async function seedIncidentNote(
	sql: Sql,
	opts: {
		incidentId: string;
		author?: string;
		body?: string;
		/** ISO 8601; defaults to NOW(). */
		createdAt?: string;
		/** Written by an agent through an access token; operator when absent. */
		agent?: boolean;
		/** Who deleted it; a note with this set is deleted. */
		deletedBy?: string;
	},
): Promise<{ id: string }> {
	const id = randomUUID();
	await sql.query(
		`INSERT INTO incident_notes
		   (id, incident_id, author, body, created_at, author_kind, deleted_at, deleted_by)
		 VALUES ($1, $2, $3, $4, COALESCE($5::timestamptz, NOW()), $6,
		   CASE WHEN $7::text IS NULL THEN NULL ELSE NOW() END, $7::text)`,
		[
			id,
			opts.incidentId,
			opts.author ?? "operator@example.com",
			opts.body ?? "a note",
			opts.createdAt ?? null,
			opts.agent ? "agent" : "operator",
			opts.deletedBy ?? null,
		],
	);
	return { id };
}

/** One entry in a group's, machine's or application's notes revision log. */
export async function seedNotesRevision(
	sql: Sql,
	opts: {
		groupId?: string;
		machineId?: string;
		applicationId?: string;
		revision: number;
		notes: string;
		author?: string | null;
		via?: "operator" | "ansible_import" | "token" | null;
		/** ISO 8601; defaults to NOW(). */
		createdAt?: string;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO notes_revisions
		   (server_group_id, machine_id, application_id, revision, notes, author, via, created_at)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, COALESCE($8::timestamptz, NOW()))`,
		[
			opts.groupId ?? null,
			opts.machineId ?? null,
			opts.applicationId ?? null,
			opts.revision,
			opts.notes,
			opts.author === undefined ? "operator@example.com" : opts.author,
			opts.via === undefined ? "operator" : opts.via,
			opts.createdAt ?? null,
		],
	);
}

/** An incident memory entry, with its first version in the history. */
export async function seedMemoryEntry(
	sql: Sql,
	opts: {
		title: string;
		body?: string;
		groupId?: string;
		incidentId?: string;
		check?: { source: string; name: string };
		retiredReason?: string;
		createdBy?: string;
	},
): Promise<{ id: string }> {
	const id = randomUUID();
	const by = opts.createdBy ?? "operator@example.com";
	await sql.query(
		`INSERT INTO memory_entries
		   (id, title, body, server_group_id, incident_id, check_source, check_name,
		    created_by, updated_by, retired_at, retired_by, retired_reason)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8,
		   CASE WHEN $9::text IS NULL THEN NULL ELSE NOW() END,
		   CASE WHEN $9::text IS NULL THEN NULL ELSE $8 END, $9::text)`,
		[
			id,
			opts.title,
			opts.body ?? `${opts.title} body`,
			opts.groupId ?? null,
			opts.incidentId ?? null,
			opts.check?.source ?? null,
			opts.check?.name ?? null,
			by,
			opts.retiredReason ?? null,
		],
	);
	await sql.query(
		`INSERT INTO memory_entry_revisions
		   (entry_id, revision, kind, title, body, server_group_id, incident_id,
		    check_source, check_name, actor, via)
		 SELECT id, 1, 'recorded', title, body, server_group_id, incident_id,
		   check_source, check_name, created_by, 'operator'
		 FROM memory_entries WHERE id = $1`,
		[id],
	);
	return { id };
}

export interface SeededVersion {
	id: string;
	major: number;
	minor: number;
	patch: number;
}

/** Flag a version and every later patch in its minor as carrying a known issue.
 * Pass `fixedIn` to close the range at the first unaffected patch. */
export async function seedVersionKnownIssue(
	sql: Sql,
	opts: {
		major: number;
		minor: number;
		patch: number;
		fixedIn?: number;
		description?: string;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO version_known_issues
			(author, description, min_major, min_minor, min_patch, max_major, max_minor, max_patch)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)`,
		[
			"e2e@example.com",
			opts.description ?? "breaks on upgrade",
			opts.major,
			opts.minor,
			opts.patch,
			opts.fixedIn == null ? null : opts.major,
			opts.fixedIn == null ? null : opts.minor,
			opts.fixedIn ?? null,
		],
	);
}

export async function seedVersion(
	sql: Sql,
	opts: {
		major?: number;
		minor?: number;
		patch?: number;
		status?: "draft" | "published" | "deprecated";
		changelog?: string;
	} = {},
): Promise<SeededVersion> {
	const id = randomUUID();
	const major = opts.major ?? 1;
	const minor = opts.minor ?? Math.floor(Math.random() * 1000);
	const patch = opts.patch ?? 0;
	await sql.query(
		`INSERT INTO versions (id, major, minor, patch, status, changelog)
		 VALUES ($1, $2, $3, $4, $5, $6)`,
		[id, major, minor, patch, opts.status ?? "published", opts.changelog ?? ""],
	);
	return { id, major, minor, patch };
}

/** Seed an artifact for a version. Naming a group makes Canopy hold the bytes
 * rather than record a location; `content` is what its digest is taken of, the
 * bytes themselves resting in the store rather than the row. */
export async function seedArtifact(
	sql: Sql,
	opts: {
		versionId?: string | null;
		artifactType?: string;
		platform?: string;
		downloadUrl?: string;
		rangePattern?: string | null;
		groupId?: string | null;
		content?: string;
	},
): Promise<string> {
	const id = randomUUID();
	const scoped = opts.groupId != null;
	const content = opts.content ?? "held bytes";
	const digest = scoped
		? createHash("sha256").update(content).digest()
		: null;

	await sql.query(
		`INSERT INTO artifacts
			(id, version_id, artifact_type, platform, download_url, version_range_pattern,
			 group_id, content_type, digest)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)`,
		[
			id,
			opts.versionId ?? null,
			opts.artifactType ?? "installer",
			opts.platform ?? "windows",
			scoped ? null : (opts.downloadUrl ?? "https://example.com/installer.exe"),
			opts.rangePattern ?? null,
			opts.groupId ?? null,
			scoped ? "application/sql" : null,
			digest,
		],
	);
	return id;
}

// ── Backup-credentials seeding ──────────────────────────────────────────────

export type BackupConfigStatus = "provisioning" | "ready";
export type BackupRepoMode = "from_birth" | "passphrase";

/** Seed a `server_group_backup_config` row for a group, optionally with a
 * `(group, tamanu-postgres)` schedule. */
export async function seedServerGroupBackupConfig(
	sql: Sql,
	opts: {
		groupId: string;
		bucket?: string;
		prefix?: string;
		targetRoleArn?: string;
		maintenanceRoleArn?: string;
		region?: string | null;
		repoPasswordRef?: string;
		status?: BackupConfigStatus;
		mode?: BackupRepoMode;
		lastInitError?: string | null;
		/** Seconds; null = manual-only. Omit to leave the schedule to inherit. */
		intervalSeconds?: number | null;
		/** A cron schedule override, in place of `intervalSeconds`. */
		cron?: { expression: string; zone?: string | null };
		/** Seeds a retention override. With no schedule given, the row overrides
		 * retention alone. */
		retention?: Record<string, number>;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO server_group_backup_config
		 (group_id, bucket, prefix, target_role_arn, maintenance_role_arn, region, repo_password_ref, status, mode, last_init_error)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)`,
		[
			opts.groupId,
			opts.bucket ?? "bes-kopia-e2e",
			opts.prefix ?? "",
			opts.targetRoleArn ?? "arn:aws:iam::123456789012:role/e2e",
			opts.maintenanceRoleArn ?? "arn:aws:iam::123456789012:role/e2e-maint",
			opts.region ?? null,
			opts.repoPasswordRef ?? `backup-repo-${opts.groupId}`,
			opts.status ?? "ready",
			opts.mode ?? "from_birth",
			opts.lastInitError ?? null,
		],
	);
	if (
		opts.intervalSeconds !== undefined ||
		opts.cron !== undefined ||
		opts.retention !== undefined
	) {
		const hasSchedule =
			opts.intervalSeconds !== undefined || opts.cron !== undefined;
		await sql.query(
			`INSERT INTO server_group_backup_schedule
			 (group_id, type, expected_interval, expected_cron, schedule_zone, has_schedule, retention)
			 VALUES ($1, 'tamanu-postgres',
			         CASE WHEN $2::int IS NULL THEN NULL ELSE make_interval(secs => $2::int) END,
			         $3, $4, $5, $6::jsonb)`,
			[
				opts.groupId,
				opts.intervalSeconds ?? null,
				opts.cron?.expression ?? null,
				opts.cron?.zone ?? null,
				hasSchedule,
				opts.retention ? JSON.stringify(opts.retention) : null,
			],
		);
	}
}

/** Seed a machine's own schedule override for a type: an interval, a cron
 * expression, or (neither) manual-only. */
export async function seedMachineBackupSchedule(
	sql: Sql,
	opts: {
		machineId: string;
		type?: string;
		intervalSeconds?: number;
		cron?: { expression: string; zone?: string | null };
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO machine_backup_schedule
		 (machine_id, type, expected_interval, expected_cron, schedule_zone)
		 VALUES ($1, $2,
		         CASE WHEN $3::int IS NULL THEN NULL ELSE make_interval(secs => $3::int) END,
		         $4, $5)`,
		[
			opts.machineId,
			opts.type ?? "tamanu-postgres",
			opts.intervalSeconds ?? null,
			opts.cron?.expression ?? null,
			opts.cron?.zone ?? null,
		],
	);
}

/** The operating system timezone a machine reports. A machine with no row
 * reports none, which a cron schedule reads as UTC. */
export async function seedMachineTimezone(
	sql: Sql,
	opts: { machineId: string; timezone: string },
): Promise<void> {
	await sql.query(
		`INSERT INTO machine_reported_timezone (machine_id, timezone) VALUES ($1, $2)
		 ON CONFLICT (machine_id) DO UPDATE SET timezone = EXCLUDED.timezone`,
		[opts.machineId, opts.timezone],
	);
}

/** Seed a reported `backup_runs` row. */
export async function seedBackupRun(
	sql: Sql,
	opts: {
		deviceId: string;
		groupId: string;
		machineId?: string | null;
		type?: string;
		purpose?: "backup" | "restore";
		outcome?: "success" | "failure";
		error?: string | null;
		bytesUploaded?: number | null;
		snapshotId?: string | null;
		snapshotLogicalBytes?: number | null;
		s3SentRawBytes?: number | null;
		s3SentPayloadBytes?: number | null;
		s3ReceivedRawBytes?: number | null;
		s3ReceivedPayloadBytes?: number | null;
		/** Backdate `reported_at` by this many seconds (default: now). */
		reportedAgoSecs?: number;
		/** How long before now the run froze its data. Omit for a run that
		 * reported no freeze moment (the pre-progress client behaviour). */
		snapshotTakenAgoSecs?: number | null;
		/** Force the run's id, so progress samples can be correlated to it. */
		id?: string;
	},
): Promise<{ id: string }> {
	const id = opts.id ?? randomUUID();
	await sql.query(
		`INSERT INTO backup_runs
		 (id, device_id, group_id, machine_id, type, purpose, outcome, error, bytes_uploaded, snapshot_id,
		  s3_sent_raw_bytes, s3_sent_payload_bytes, s3_received_raw_bytes, s3_received_payload_bytes,
		  snapshot_logical_bytes, reported_at, snapshot_taken_at)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15,
		  NOW() - make_interval(secs => $16),
		  CASE WHEN $17::float8 IS NULL THEN NULL ELSE NOW() - make_interval(secs => $17) END)`,
		[
			id,
			opts.deviceId,
			opts.groupId,
			opts.machineId ?? null,
			opts.type ?? "tamanu-postgres",
			opts.purpose ?? "backup",
			opts.outcome ?? "success",
			opts.error ?? null,
			opts.bytesUploaded ?? null,
			opts.snapshotId ?? null,
			opts.s3SentRawBytes ?? null,
			opts.s3SentPayloadBytes ?? null,
			opts.s3ReceivedRawBytes ?? null,
			opts.s3ReceivedPayloadBytes ?? null,
			opts.snapshotLogicalBytes ?? null,
			opts.reportedAgoSecs ?? 0,
			opts.snapshotTakenAgoSecs ?? null,
		],
	);
	return { id };
}

/** Seed a `backup_maintenance_runs` row. `finishedAgoSecs` backdates
 * `finished_at`, and `started_at` a further `durationSecs` (default 0) before
 * that; omit `outcome` for an in-flight run. */
export async function seedBackupMaintenanceRun(
	sql: Sql,
	opts: {
		groupId: string;
		kind?: "quick" | "full";
		outcome?: "success" | "failure" | null;
		error?: string | null;
		bytesReclaimed?: number | null;
		finishedAgoSecs?: number;
		durationSecs?: number;
	},
): Promise<void> {
	const ago = String(opts.finishedAgoSecs ?? 0);
	const startedAgo = String(
		(opts.finishedAgoSecs ?? 0) + (opts.durationSecs ?? 0),
	);
	const outcome = opts.outcome ?? null;
	await sql.query(
		`INSERT INTO backup_maintenance_runs
		 (group_id, kind, started_at, finished_at, outcome, error, bytes_reclaimed)
		 VALUES ($1, $2, NOW() - ($3 || ' seconds')::interval,
		         CASE WHEN $5::text IS NULL THEN NULL ELSE NOW() - ($4 || ' seconds')::interval END,
		         $5, $6, $7)`,
		[
			opts.groupId,
			opts.kind ?? "full",
			startedAgo,
			ago,
			outcome,
			opts.error ?? null,
			opts.bytesReclaimed ?? null,
		],
	);
}

/** Seed a `backup_credential_issuances` row. `issuedAgoSecs` controls how long
 * ago the creds were issued (default 0 = now); `ttlSecs` their lifetime. */
export async function seedBackupCredentialIssuance(
	sql: Sql,
	opts: {
		deviceId: string;
		groupId: string;
		type?: string;
		purpose?: "backup" | "restore";
		issuedAgoSecs?: number;
		ttlSecs?: number;
		/** Optional run correlation id, matching a run/check's run_id. */
		runId?: string | null;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO backup_credential_issuances
		 (device_id, group_id, type, issued_at, expires_at, purpose, sts_assumed_role, bucket, prefix, run_id)
		 VALUES ($1, $2, $3, NOW() - ($4 || ' seconds')::interval,
		         NOW() - ($4 || ' seconds')::interval + ($5 || ' seconds')::interval,
		         $6, $7, $8, $9, $10)`,
		[
			opts.deviceId,
			opts.groupId,
			opts.type ?? "tamanu-postgres",
			String(opts.issuedAgoSecs ?? 0),
			String(opts.ttlSecs ?? 3600),
			opts.purpose ?? "backup",
			"arn:aws:iam::000:role/test",
			"bes-test-bucket",
			"",
			opts.runId ?? null,
		],
	);
}

/** Seed a `backup_run_progress` sample.
 *
 * `observedAgoSecs` backdates `observed_at`, which is normally server-stamped on
 * receipt — a series is built by seeding several samples at decreasing ages.
 * Counters are cumulative from the start of the run, so each successive sample's
 * figures should be equal to or larger than the previous one's. */
export async function seedBackupRunProgress(
	sql: Sql,
	opts: {
		runId: string;
		deviceId: string;
		groupId: string;
		machineId?: string | null;
		type?: string;
		purpose?: "backup" | "restore";
		observedAgoSecs?: number;
		snapshotTakenAgoSecs?: number | null;
		bytesRead?: number | null;
		bytesHashed?: number | null;
		bytesUploaded?: number | null;
		bytesCached?: number | null;
		bytesEstimated?: number | null;
		filesDone?: number | null;
		filesEstimated?: number | null;
		errors?: number | null;
		ignoredErrors?: number | null;
		currentPath?: string | null;
		s3SentRawBytes?: number | null;
		s3SentPayloadBytes?: number | null;
		s3ReceivedRawBytes?: number | null;
		s3ReceivedPayloadBytes?: number | null;
		extra?: unknown;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO backup_run_progress
		 (run_id, device_id, group_id, machine_id, type, purpose, observed_at, snapshot_taken_at,
		  bytes_read, bytes_hashed, bytes_uploaded, bytes_cached, bytes_estimated,
		  files_done, files_estimated, errors, ignored_errors, current_path,
		  s3_sent_raw_bytes, s3_sent_payload_bytes, s3_received_raw_bytes, s3_received_payload_bytes,
		  extra)
		 VALUES ($1, $2, $3, $4, $5, $6,
		         NOW() - make_interval(secs => $7),
		         CASE WHEN $8::float8 IS NULL THEN NULL ELSE NOW() - make_interval(secs => $8) END,
		         $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23)`,
		[
			opts.runId,
			opts.deviceId,
			opts.groupId,
			opts.machineId ?? null,
			opts.type ?? "tamanu-postgres",
			opts.purpose ?? "backup",
			opts.observedAgoSecs ?? 0,
			opts.snapshotTakenAgoSecs ?? null,
			opts.bytesRead ?? null,
			opts.bytesHashed ?? null,
			opts.bytesUploaded ?? null,
			opts.bytesCached ?? null,
			opts.bytesEstimated ?? null,
			opts.filesDone ?? null,
			opts.filesEstimated ?? null,
			opts.errors ?? null,
			opts.ignoredErrors ?? null,
			opts.currentPath ?? null,
			opts.s3SentRawBytes ?? null,
			opts.s3SentPayloadBytes ?? null,
			opts.s3ReceivedRawBytes ?? null,
			opts.s3ReceivedPayloadBytes ?? null,
			JSON.stringify(opts.extra ?? {}),
		],
	);
}

/** Seed the cached `backup_repo_stats` row for a group. */
export async function seedBackupRepoStats(
	sql: Sql,
	opts: {
		groupId: string;
		snapshotCount?: number | null;
		sourceCount?: number | null;
		logicalBytes?: number | null;
		physicalBytes?: number | null;
		bucketBytes?: number | null;
		/** ISO timestamp of the bucket-bytes measurement. */
		bucketBytesObservedAt?: string | null;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO backup_repo_stats
		 (group_id, snapshot_count, source_count, logical_bytes, physical_bytes, bucket_bytes, bucket_bytes_observed_at)
		 VALUES ($1, $2, $3, $4, $5, $6, $7)`,
		[
			opts.groupId,
			opts.snapshotCount ?? null,
			opts.sourceCount ?? null,
			opts.logicalBytes ?? null,
			opts.physicalBytes ?? null,
			opts.bucketBytes ?? null,
			opts.bucketBytesObservedAt ?? null,
		],
	);
}

/** Seed a `machine_backup_capabilities` row (what a box advertises it can back
 * up, plus the operator-set enabled flag). A capability is the machine's. */
export async function seedServerBackupCapability(
	sql: Sql,
	opts: {
		machineId: string;
		type?: string;
		enabled?: boolean;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO machine_backup_capabilities (machine_id, type, enabled)
		 VALUES ($1, $2, $3)`,
		[opts.machineId, opts.type ?? "tamanu-postgres", opts.enabled ?? true],
	);
}

/** Set the WAL archiving switch at one layer: the fleet when neither a group
 * nor a machine is given. */
export async function seedWalArchivingSwitch(
	sql: Sql,
	opts: { groupId?: string; machineId?: string; enabled: boolean },
): Promise<void> {
	await sql.query(
		`INSERT INTO wal_archiving_switch (server_group_id, machine_id, enabled, set_by)
		 VALUES ($1, $2, $3, 'seed@localhost')`,
		[opts.groupId ?? null, opts.machineId ?? null, opts.enabled],
	);
}

export type WalArchiveState =
	| "not-ready"
	| "ready"
	| "waiting-restart"
	| "archiving";

/** A contiguous run of segments an inspection found, on timeline 1. */
export interface SeedWalSpan {
	first: string;
	last: string;
	landedAt: Date;
}

/** A run of segments an inspection found missing, on timeline 1. */
export interface SeedWalGap {
	firstMissing: string;
	lastMissing: string;
	count: number;
	from: Date;
	to: Date;
}

/** Seed one archive a machine reported, with what an inspection found when
 * `spans` is given. */
export async function seedWalArchive(
	sql: Sql,
	opts: {
		groupId: string;
		machineId: string;
		systemIdentifier: string;
		baseType?: string;
		state: WalArchiveState;
		notReadyReason?: string;
		lastArchivedSegment?: string;
		stalledSince?: Date;
		spans?: SeedWalSpan[];
		/** Gaps the inspection found, the newest of them uncovered. */
		gaps?: SeedWalGap[];
		sizeBytes?: number;
	},
): Promise<string> {
	const archiving = opts.state === "archiving";
	const newest = opts.spans?.[opts.spans.length - 1];
	const rows = await sql.query<{ id: string }>(
		`INSERT INTO wal_archives
		 (group_id, machine_id, system_identifier, base_type, major_version, state,
		  not_ready_reason, timeline, written_lsn, last_archived_segment, stalled_since,
		  inspected_at, size_bytes, newest_segment, newest_landed_at, analysis)
		 VALUES ($1, $2, $3, $4, 17, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15::jsonb)
		 RETURNING id`,
		[
			opts.groupId,
			opts.machineId,
			opts.systemIdentifier,
			opts.baseType ?? "tamanu-postgres",
			opts.state,
			opts.notReadyReason ?? null,
			archiving ? 1 : null,
			archiving ? "0/9000000" : null,
			opts.lastArchivedSegment ?? null,
			opts.stalledSince ?? null,
			opts.spans ? new Date() : null,
			opts.spans ? (opts.sizeBytes ?? 16777216 * opts.spans.length) : null,
			newest?.last ?? null,
			newest?.landedAt ?? null,
			opts.spans ? JSON.stringify(walAnalysis(opts.gaps ?? [])) : null,
		],
	);
	const id = rows[0].id;
	for (const span of opts.spans ?? []) {
		await sql.query(
			`INSERT INTO wal_archive_spans
			 (archive_id, timeline, first_segment, last_segment, first_landed_at, last_landed_at)
			 VALUES ($1, 1, $2, $3, $4, $4)`,
			[id, span.first, span.last, span.landedAt],
		);
	}
	return id;
}

/** The analysis an inspection stores, with no base backups. */
function walAnalysis(gaps: SeedWalGap[]) {
	const stored = gaps.map((g) => ({
		timeline: 1,
		first_missing: g.firstMissing,
		last_missing: g.lastMissing,
		count: g.count,
		from: g.from.toISOString(),
		to: g.to.toISOString(),
	}));
	return {
		gaps: stored,
		ranges: [],
		base_backups: [],
		uncovered_gap: stored[stored.length - 1] ?? null,
	};
}

/** Put a machine on a schedule chain for a type, as its archives would. */
export async function seedMachineScheduleChain(
	sql: Sql,
	opts: { machineId: string; type?: string; chain: "ordinary" | "archiving" },
): Promise<void> {
	await sql.query(
		`INSERT INTO machine_schedule_chain (machine_id, type, chain) VALUES ($1, $2, $3)`,
		[opts.machineId, opts.type ?? "tamanu-postgres", opts.chain],
	);
}

/** Seed a pending `backup_requests` row (one-off "backup now"). */
export async function seedBackupRequest(
	sql: Sql,
	opts: {
		machineId: string;
		type?: string;
		requestedBy?: string | null;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO backup_requests (machine_id, type, requested_by)
		 VALUES ($1, $2, $3)`,
		[
			opts.machineId,
			opts.type ?? "tamanu-postgres",
			opts.requestedBy ?? null,
		],
	);
}

/** One advertised intent: a bare name (no semantics/params) or a full
 * descriptor with the Canopy semantics it opts into and its parameter schema. */
export type SeedIntent =
	| string
	| {
			intent: string;
			description?: string | null;
			semantics?: string[];
			params?: Record<string, unknown>;
	  };

/** Register the intents a restore consumer (a `backup-restore` device)
 * advertises, with their descriptions, semantics, and parameter schemas. */
export async function seedRestoreConsumerCapability(
	sql: Sql,
	opts: { deviceId: string; intents: SeedIntent[] },
): Promise<void> {
	for (const raw of opts.intents) {
		const d = typeof raw === "string" ? { intent: raw } : raw;
		await sql.query(
			`INSERT INTO restore_consumer_capabilities
			 (consumer_device_id, intent, description, semantics, params)
			 VALUES ($1, $2, $3, $4::jsonb, $5::jsonb)`,
			[
				opts.deviceId,
				d.intent,
				d.description ?? null,
				JSON.stringify(d.semantics ?? []),
				JSON.stringify(d.params ?? {}),
			],
		);
	}
}

export interface SeededRestoreReplica {
	id: string;
}

/** Seed a declared restore replica. */
export async function seedRestoreReplica(
	sql: Sql,
	opts: {
		consumerDeviceId: string;
		groupId: string;
		/** The machine whose snapshot is restored. Omit for a whole-group declaration. */
		machineId?: string | null;
		type?: string;
		intent?: string;
		name?: string;
		/** Whole seconds; omit for "no overdue bound". */
		overdueAfterSeconds?: number | null;
		/** Operator-supplied parameter values. */
		params?: Record<string, unknown>;
		enabled?: boolean;
		/** Whether the replica is served de-identified. */
		redacts?: boolean;
		/** Whether the operator has made this the group's schema publisher. */
		publishesSchemas?: boolean;
		/** Whether a migrating declaration tests only when asked. */
		migratesOnRequest?: boolean;
	},
): Promise<SeededRestoreReplica> {
	const id = randomUUID();
	const overdue = opts.overdueAfterSeconds ?? null;
	const params = JSON.stringify(opts.params ?? {});
	if (overdue == null) {
		await sql.query(
			`INSERT INTO restore_replicas
			 (id, consumer_device_id, group_id, machine_id, type, intent, name, params, enabled, redacts, publishes_schemas, migrates_on_request)
			 VALUES ($1, $2, $3, $4, $5, $6, $7, $8::jsonb, $9, $10, $11, $12)`,
			[
				id,
				opts.consumerDeviceId,
				opts.groupId,
				opts.machineId ?? null,
				opts.type ?? "tamanu-postgres",
				opts.intent ?? "verify",
				opts.name ?? randomLabel("replica"),
				params,
				opts.enabled ?? true,
				opts.redacts ?? false,
				opts.publishesSchemas ?? false,
				opts.migratesOnRequest ?? false,
			],
		);
	} else {
		await sql.query(
			`INSERT INTO restore_replicas
			 (id, consumer_device_id, group_id, machine_id, type, intent, name, overdue_after, params, enabled, redacts, publishes_schemas, migrates_on_request)
			 VALUES ($1, $2, $3, $4, $5, $6, $7, make_interval(secs => $8), $9::jsonb, $10, $11, $12, $13)`,
			[
				id,
				opts.consumerDeviceId,
				opts.groupId,
				opts.machineId ?? null,
				opts.type ?? "tamanu-postgres",
				opts.intent ?? "verify",
				opts.name ?? randomLabel("replica"),
				overdue,
				params,
				opts.enabled ?? true,
				opts.redacts ?? false,
				opts.publishesSchemas ?? false,
				opts.migratesOnRequest ?? false,
			],
		);
	}
	return { id };
}

/** Seed a restore-health report row. */
export async function seedRestoreCheck(
	sql: Sql,
	opts: {
		consumerDeviceId: string;
		groupId: string;
		machineId?: string | null;
		replicaId?: string | null;
		type?: string;
		intent?: string;
		snapshotId?: string | null;
		outcome?: "success" | "failure";
		replicaHealthy?: boolean;
		error?: string | null;
		postgresVersion?: string | null;
		/** Arbitrary consumer-sent health data, stored as jsonb. */
		healthDetails?: unknown;
		/** ISO 8601; defaults to NOW(). */
		observedAt?: string;
		/** Optional run correlation id, matching a restore issuance's run_id. */
		runId?: string | null;
		/** What the masking manifest did, for a replica that redacts. */
		redaction?: {
			outcome: "complete" | "partial" | "failed";
			manifestVersion?: string | null;
			columnsMasked?: number | null;
			columnsSkipped?: number | null;
			error?: string | null;
		};
	},
): Promise<void> {
	const redaction = opts.redaction;
	await sql.query(
		`INSERT INTO backup_restore_checks
		 (replica_id, consumer_device_id, group_id, machine_id, type, intent, snapshot_id, outcome, error, replica_healthy, postgres_version, health_details, observed_at, run_id,
		  redaction_outcome, redaction_manifest_version, redaction_columns_masked, redaction_columns_skipped, redaction_error)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::jsonb, COALESCE($13::timestamptz, NOW()), $14, $15, $16, $17, $18, $19)`,
		[
			opts.replicaId ?? null,
			opts.consumerDeviceId,
			opts.groupId,
			opts.machineId ?? null,
			opts.type ?? "tamanu-postgres",
			opts.intent ?? "verify",
			opts.snapshotId ?? null,
			opts.outcome ?? "success",
			opts.error ?? null,
			opts.replicaHealthy ?? true,
			opts.postgresVersion ?? null,
			opts.healthDetails === undefined ? null : JSON.stringify(opts.healthDetails),
			opts.observedAt ?? null,
			opts.runId ?? null,
			redaction?.outcome ?? null,
			redaction?.manifestVersion ?? null,
			redaction?.columnsMasked ?? null,
			redaction?.columnsSkipped ?? null,
			redaction?.error ?? null,
		],
	);
}

/** Seed a migration-test result: the restore-health report that carries the
 * common fields, plus the migration outcome hung off it. A named
 * `failedMigration` is what makes the verdict a failure. */
export async function seedMigrationTest(
	sql: Sql,
	opts: {
		consumerDeviceId: string;
		groupId: string;
		/** The machine whose snapshot was restored. */
		machineId: string;
		/** The application whose candidate version was tried. */
		applicationId: string;
		targetVersionId: string;
		snapshotId?: string;
		failedMigration?: string | null;
		error?: string | null;
		totalElapsedSecs?: number;
		dataBytesBefore?: number;
		dataBytesAfter?: number;
		timings?: Array<{ name: string; elapsedSecs: number }>;
		postMigration?: {
			elapsedSecs: number;
			steps: Array<{ name: string; rows: number | null; elapsedSecs: number }>;
		};
	},
): Promise<void> {
	const rows = await sql.query<{ id: string }>(
		`INSERT INTO backup_restore_checks
		 (consumer_device_id, group_id, machine_id, type, intent, snapshot_id, outcome,
		  replica_healthy, observed_at)
		 VALUES ($1, $2, $3, 'tamanu-postgres', 'migrate', $4, 'success', true, NOW())
		 RETURNING id`,
		[opts.consumerDeviceId, opts.groupId, opts.machineId, opts.snapshotId ?? "snap-1"],
	);
	const checkId = rows[0]!.id;

	await sql.query(
		`INSERT INTO migration_tests
		 (check_id, application_id, target_version_id, total_elapsed, failed_migration, error,
		  data_bytes_before, data_bytes_after, post_migration_elapsed)
		 VALUES ($1, $2, $3, make_interval(secs => $4), $5, $6, $7, $8,
		  CASE WHEN $9::float8 IS NULL THEN NULL ELSE make_interval(secs => $9) END)`,
		[
			checkId,
			opts.applicationId,
			opts.targetVersionId,
			opts.totalElapsedSecs ?? 60,
			opts.failedMigration ?? null,
			opts.error ?? null,
			opts.dataBytesBefore ?? 0,
			opts.dataBytesAfter ?? 0,
			opts.postMigration?.elapsedSecs ?? null,
		],
	);

	for (const [ordinal, step] of (opts.postMigration?.steps ?? []).entries()) {
		await sql.query(
			`INSERT INTO post_migration_timings (check_id, ordinal, name, rows, elapsed)
			 VALUES ($1, $2, $3, $4, make_interval(secs => $5))`,
			[checkId, ordinal, step.name, step.rows, step.elapsedSecs],
		);
	}

	for (const [ordinal, timing] of (opts.timings ?? []).entries()) {
		await sql.query(
			`INSERT INTO migration_timings (check_id, ordinal, name, elapsed)
			 VALUES ($1, $2, $3, make_interval(secs => $4))`,
			[checkId, ordinal, timing.name, timing.elapsedSecs],
		);
	}
}

/** Seed a reporting-schema build: the restore-health report that carries the
 * common fields, plus the build outcome hung off it. `built: false` with an
 * `error` is what makes the pair read as failed; a build settles the pair
 * either way. */
export async function seedReportingSchemaBuild(
	sql: Sql,
	opts: {
		consumerDeviceId: string;
		groupId: string;
		/** The machine whose snapshot the schema was built from. */
		machineId: string;
		/** The environment's central, which the build is held against. */
		applicationId?: string | null;
		/** The environment the schema was built for. A pair is one
		 * environment's, so a build naming none matches no pair. */
		rank?: string;
		versionId: string;
		snapshotId?: string;
		built?: boolean;
		error?: string | null;
		/** Artifact ids the build registered, of which the schema is one. */
		artifactIds?: string[];
	},
): Promise<void> {
	const built = opts.built ?? true;
	const rows = await sql.query<{ id: string }>(
		`INSERT INTO backup_restore_checks
		 (consumer_device_id, group_id, machine_id, type, intent, snapshot_id, outcome,
		  replica_healthy, observed_at)
		 VALUES ($1, $2, $3, 'tamanu-postgres', 'reporting-schema', $4, 'success', true, NOW())
		 RETURNING id`,
		[opts.consumerDeviceId, opts.groupId, opts.machineId, opts.snapshotId ?? "snap-1"],
	);
	const checkId = rows[0]!.id;

	await sql.query(
		`INSERT INTO reporting_schema_builds
		 (check_id, group_id, rank, version_id, application_id, built, error, artifact_ids)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8::uuid[])`,
		[
			checkId,
			opts.groupId,
			opts.rank ?? "production",
			opts.versionId,
			opts.applicationId ?? null,
			built,
			built ? null : (opts.error ?? "the build failed"),
			opts.artifactIds ?? [],
		],
	);
}

/** Record where a group is going. `plannedFor` is `YYYY-MM-DD`; omit for a plan
 * with no date. */
export interface SeededMaintenanceWindow {
	id: string;
}

/** A maintenance window over a machine or a group. `endsInHours` places the
 * expected end, so a negative value seeds one the sweep will end. */
export async function seedMaintenanceWindow(
	sql: Sql,
	opts: {
		applicationId?: string;
		machineId?: string;
		serverGroupId?: string;
		/** With `serverGroupId`, covers only that group's applications at this
		 * rank rather than the whole group. */
		rank?: ServerRank;
		endsInHours?: number;
		/** Seed the window already ended this many minutes ago (still inside
		 * the settle period when under 10). */
		endedMinutesAgo?: number;
		note?: string | null;
		declaredBy?: string | null;
		/** With `serverGroupId` and `rank`, a window over these machines of the
		 * environment rather than all of it. At least two. */
		machineIds?: string[];
	},
): Promise<SeededMaintenanceWindow> {
	const rows = await sql.query<{ id: string }>(
		`INSERT INTO maintenance_windows
		   (application_id, machine_id, server_group_id, rank, expected_end, ended_at, note, declared_by, machine_ids)
		 VALUES ($1, $2, $3, $4, NOW() + make_interval(mins => $5),
		         CASE WHEN $6::int IS NULL THEN NULL ELSE NOW() - make_interval(mins => $6::int) END,
		         $7, $8, $9::uuid[])
		 RETURNING id`,
		[
			opts.applicationId ?? null,
			opts.machineId ?? null,
			opts.serverGroupId ?? null,
			opts.rank ?? null,
			opts.endedMinutesAgo != null
				? -opts.endedMinutesAgo
				: Math.round((opts.endsInHours ?? 2) * 60),
			opts.endedMinutesAgo ?? null,
			opts.note ?? null,
			opts.declaredBy ?? "seed@bes.au",
			opts.machineIds ?? [],
		],
	);
	return { id: rows[0]!.id };
}

export async function seedUpgradePlan(
	sql: Sql,
	opts: {
		groupId: string;
		/** The environment the plan is for. Defaults to production. */
		rank?: ServerRank;
		targetVersionId: string;
		plannedFor?: string | null;
		plannedTime?: string | null;
		plannedEndTime?: string | null;
		plannedZone?: string | null;
		note?: string | null;
		createdBy?: string;
		/** Retire the environment's open plan first, as recording a second one
		 * does. An environment holds one open plan at a time, so a second insert
		 * without this breaks the unique index. */
		supersedes?: boolean;
	},
): Promise<void> {
	const rank = opts.rank ?? "production";
	if (opts.supersedes) {
		await sql.query(
			`UPDATE upgrade_plans SET superseded_at = NOW()
			 WHERE group_id = $1 AND rank = $2
			   AND met_at IS NULL AND superseded_at IS NULL AND withdrawn_at IS NULL`,
			[opts.groupId, rank],
		);
	}
	await sql.query(
		`INSERT INTO upgrade_plans
		   (group_id, rank, target_version_id, planned_for, planned_time, planned_end_time,
		    planned_zone, note, created_by)
		 VALUES ($1, $2, $3, $4::date, $5::time, $6::time, $7, $8, $9)`,
		[
			opts.groupId,
			rank,
			opts.targetVersionId,
			opts.plannedFor ?? null,
			opts.plannedTime ?? null,
			opts.plannedEndTime ?? null,
			opts.plannedZone ?? null,
			opts.note ?? null,
			opts.createdBy ?? "e2e@example.com",
		],
	);
}

/** Seed a `recovery_vault_writes` row. `writtenAgoSecs` backdates the write;
 * omit for NOW(). */
export async function seedRecoveryVaultWrite(
	sql: Sql,
	opts: { bytes?: number; writtenAgoSecs?: number } = {},
): Promise<void> {
	await sql.query(
		`INSERT INTO recovery_vault_writes (written_at, bytes)
		 VALUES (NOW() - make_interval(secs => $1), $2)`,
		[opts.writtenAgoSecs ?? 0, opts.bytes ?? 4096],
	);
}

/** Seed a `server_group_domains` row: a domain the group controls. Claims must
 * not overlap, so give each seeded group its own name. */
export async function seedServerGroupDomain(
	sql: Sql,
	opts: { groupId: string; domain: string; createdBy?: string },
): Promise<{ id: string; domain: string }> {
	const id = randomUUID();
	await sql.query(
		`INSERT INTO server_group_domains (id, group_id, domain, created_by)
		 VALUES ($1, $2, $3, $4)`,
		[id, opts.groupId, opts.domain, opts.createdBy ?? null],
	);
	return { id, domain: opts.domain };
}

/** Seed a `server_names` row: a public name a server registered, with the
 * addresses it asked for and (optionally) the ones Canopy has published. Leave
 * `publishedAddresses` unset for a registration the zone has not caught up with. */
export async function seedServerName(
	sql: Sql,
	opts: {
		serverId: string;
		name: string;
		addresses: string[];
		publishedAddresses?: string[];
		lastError?: string;
	},
): Promise<{ id: string; name: string }> {
	const id = randomUUID();
	const toInet = (addresses: string[]) =>
		`{${addresses.map((a) => `"${a}"`).join(",")}}`;
	await sql.query(
		`INSERT INTO application_names
		   (id, application_id, name, addresses, published_addresses, published_at, last_error)
		 VALUES ($1, $2, $3, $4::inet[], $5::inet[], $6, $7)`,
		[
			id,
			opts.serverId,
			opts.name,
			toInet(opts.addresses),
			toInet(opts.publishedAddresses ?? []),
			opts.publishedAddresses && opts.publishedAddresses.length > 0
				? new Date()
				: null,
			opts.lastError ?? null,
		],
	);
	return { id, name: opts.name };
}

/** Seed an `application_certificate_names` row: a DNS name an application holds
 * for certificates, with no order yet. */
export async function seedCertificateName(
	sql: Sql,
	opts: { serverId: string; name: string },
): Promise<{ id: string; name: string }> {
	const id = randomUUID();
	await sql.query(
		`INSERT INTO application_certificate_names (id, application_id, name)
		 VALUES ($1, $2, $3)
		 ON CONFLICT (name) DO NOTHING`,
		[id, opts.serverId, opts.name],
	);
	return { id, name: opts.name };
}

/** Seed a `server_certificates` row, and the declaration a certificate request
 * makes for its name.
 *
 * `expiresInDays` and `lifetimeDays` place the certificate anywhere in its life,
 * which is what drives the risk grading — that is a fraction of each
 * certificate's own lifetime rather than a fixed duration, so both are needed. */
export async function seedServerCertificate(
	sql: Sql,
	opts: {
		serverId: string;
		name: string;
		state?: "pending" | "issued" | "failed" | "revoked";
		keyFingerprint?: string;
		profile?: string;
		expiresInDays?: number;
		lifetimeDays?: number;
		renewing?: boolean;
		attempts?: number;
		lastError?: string;
		revokedBy?: string;
		revocationReason?: string;
		retired?: boolean;
	},
): Promise<{ id: string; name: string }> {
	await seedCertificateName(sql, { serverId: opts.serverId, name: opts.name });
	const id = randomUUID();
	const state = opts.state ?? "issued";
	const issued = state === "issued" || state === "revoked";
	const lifetimeDays = opts.lifetimeDays ?? 90;
	const expiresInDays = opts.expiresInDays ?? 80;
	const notAfter = issued
		? new Date(Date.now() + expiresInDays * 86400_000)
		: null;
	const issuedAt = issued
		? new Date(Date.now() - (lifetimeDays - expiresInDays) * 86400_000)
		: null;
	await sql.query(
		`INSERT INTO application_certificates
		   (id, application_id, name, key_fingerprint, csr, state, chain, not_after,
		    issued_at, renewing, attempts, last_error, profile, renew_after,
		    revoked_at, revoked_by, revocation_reason, retired_at)
		 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)`,
		[
			id,
			opts.serverId,
			opts.name,
			opts.keyFingerprint ?? randomUUID().replace(/-/g, "").repeat(2).slice(0, 64),
			Buffer.from("csr"),
			state,
			issued ? "-----BEGIN CERTIFICATE-----\n" : null,
			notAfter,
			issuedAt,
			opts.renewing ?? false,
			opts.attempts ?? 0,
			opts.lastError ?? null,
			opts.profile ?? null,
			// A third of the life left is where Canopy would renew, so this is what
			// makes an aged certificate read as overdue rather than merely old.
			issued
				? new Date(
						notAfter!.getTime() - (lifetimeDays / 3) * 86400_000,
					)
				: null,
			state === "revoked" ? new Date() : null,
			opts.revokedBy ?? null,
			opts.revocationReason ?? null,
			opts.retired ? new Date() : null,
		],
	);
	return { id, name: opts.name };
}

/** Seed an `undeclared_dns_names` row: a request a machine made about a DNS name
 * that resolved to none of its applications. `askedMinutesAgo` places the last
 * ask; past a day it no longer counts. */
export async function seedUndeclaredDnsName(
	sql: Sql,
	opts: {
		machineId: string;
		name: string;
		kind?: "addresses" | "certificate";
		askedMinutesAgo?: number;
	},
): Promise<void> {
	const asked = new Date(Date.now() - (opts.askedMinutesAgo ?? 2) * 60_000);
	await sql.query(
		`INSERT INTO undeclared_dns_names (machine_id, dns_name, kind, first_asked_at, last_asked_at)
		 VALUES ($1, $2, $3, $4, $4)`,
		[opts.machineId, opts.name, opts.kind ?? "certificate", asked],
	);
}

/** Seed a `denied_dns_names` row: a DNS name an operator denied to a machine
 * for one kind of request. */
export async function seedDeniedDnsName(
	sql: Sql,
	opts: {
		machineId: string;
		name: string;
		kind?: "addresses" | "certificate";
		deniedBy?: string;
		note?: string;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO denied_dns_names (machine_id, dns_name, kind, denied_by, note)
		 VALUES ($1, $2, $3, $4, $5)`,
		[
			opts.machineId,
			opts.name,
			opts.kind ?? "certificate",
			opts.deniedBy ?? "admin@localhost",
			opts.note ?? null,
		],
	);
}

export interface AuditRecordRef {
	kind: string;
	id: string;
	name: string;
}

/** The week before the current one, which Canopy never provisions since
 * nothing is written into the past. Seeding an entry hours old reaches into it
 * when run early in a week. */
async function provisionPreviousAuditWeek(sql: Sql): Promise<void> {
	await sql.query(`DO $$
		DECLARE week_start date := date_trunc('week', current_date)::date - 7;
		BEGIN
			EXECUTE format(
				'CREATE TABLE IF NOT EXISTS audit_entries_previous_week PARTITION OF audit_entries
				 FOR VALUES FROM (%L) TO (%L) PARTITION BY LIST (retention)',
				week_start, week_start + 7);
			CREATE TABLE IF NOT EXISTS audit_entries_previous_week_standard
				PARTITION OF audit_entries_previous_week FOR VALUES IN ('standard');
			CREATE TABLE IF NOT EXISTS audit_entries_previous_week_year
				PARTITION OF audit_entries_previous_week FOR VALUES IN ('year');
		END $$`);
}

/** An audit log entry. `minutesAgo` places it: the table is partitioned by
 * week, so entries are seeded minutes old, never days. `outcome` is null for an
 * entry written with its action; a `pending` one under an hour old is hidden by
 * the API and an older one reads as unconfirmed. */
export async function seedAuditEntry(
	sql: Sql,
	opts: {
		action: string;
		minutesAgo?: number;
		/** An exact time, in place of `minutesAgo`, for entries that share one
		 * as the entries of one action do. */
		recordedAt?: string;
		actor?:
			| { kind: "operator"; login: string; name?: string }
			| { kind: "device"; id: string; name?: string; role?: string }
			| { kind: "token"; id: string; name: string }
			| { kind: "canopy"; job: string };
		records?: AuditRecordRef[];
		detail?: Record<string, unknown>;
		outcome?: "pending" | "done" | "failed" | null;
		retention?: "standard" | "year";
	},
): Promise<{ id: string }> {
	const actor = opts.actor ?? { kind: "operator", login: "seed@bes.au" };
	const actorId =
		actor.kind === "operator"
			? actor.login
			: actor.kind === "canopy"
				? actor.job
				: actor.id;
	const outcome = opts.outcome ?? null;
	const settled = outcome === "done" || outcome === "failed";
	await provisionPreviousAuditWeek(sql);
	const rows = await sql.query<{ id: string }>(
		`INSERT INTO audit_entries
		   (recorded_at, retention, actor_kind, actor_id, actor_name, actor_role,
		    action, records, detail, outcome, settled_at)
		 SELECT at, $2, $3, $4, $5, $6, $7, $8, $9, $10,
		        CASE WHEN $11 THEN at + interval '1 second' END
		 FROM (SELECT COALESCE($12::timestamptz, NOW() - make_interval(mins => $1)) AS at) AS t
		 RETURNING id`,
		[
			opts.minutesAgo ?? 1,
			opts.retention ?? "standard",
			actor.kind,
			actorId,
			"name" in actor ? (actor.name ?? null) : null,
			actor.kind === "device" ? (actor.role ?? "machine") : null,
			opts.action,
			JSON.stringify(opts.records ?? []),
			JSON.stringify(opts.detail ?? {}),
			outcome,
			settled,
			opts.recordedAt ?? null,
		],
	);
	return { id: rows[0]!.id };
}

/** Empty the audit log. Handlers the specs drive write entries of their own,
 * so a spec about the log starts from nothing. */
export async function resetAuditLog(sql: Sql): Promise<void> {
	await sql.query("TRUNCATE audit_entries");
}

/** A relying party identity tokens are issued for. */
export async function seedRelyingParty(
	sql: Sql,
	opts: { name?: string; audience?: string; lifetimeMinutes?: number } = {},
): Promise<{ id: string; name: string; audience: string }> {
	const name = opts.name ?? randomLabel("party");
	const audience = opts.audience ?? `https://${randomLabel("aud")}.example`;
	const rows = await sql.query<{ id: string }>(
		`INSERT INTO relying_parties (name, audience, token_lifetime_minutes)
		 VALUES ($1, $2, $3) RETURNING id`,
		[name, audience, opts.lifetimeMinutes ?? 5],
	);
	return { id: rows[0]!.id, name, audience };
}

/** A grant of identity tokens to a machine or an application. */
export async function seedIdentityGrant(
	sql: Sql,
	opts: { relyingPartyId: string; machineId?: string; applicationId?: string },
): Promise<void> {
	await sql.query(
		`INSERT INTO identity_grants (relying_party_id, machine_id, application_id)
		 VALUES ($1, $2, $3)`,
		[opts.relyingPartyId, opts.machineId ?? null, opts.applicationId ?? null],
	);
}

/** What Canopy has observed of a configured signing key. */
export async function seedIdentityKey(
	sql: Sql,
	opts: {
		kid: string;
		keyRef: string;
		servedMinutesAgo?: number;
		signedMinutesAgo?: number;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO identity_keys (kid, key_ref, first_served_at, first_signed_at)
		 VALUES ($1, $2,
		         NOW() - make_interval(mins => $3::int),
		         NOW() - make_interval(mins => $4::int))`,
		[opts.kid, opts.keyRef, opts.servedMinutesAgo ?? null, opts.signedMinutesAgo ?? null],
	);
}

/** A catalogue Canopy has read, naming the playbooks a run can start. */
export async function seedAnsibleCatalogue(sql: Sql): Promise<void> {
	const document = {
		$schema: "https://json-schema.org/draft/2020-12/schema",
		type: "object",
		properties: {
			salt: { type: "string", "x-canopy": { secret: true } },
			elastic_agent_enabled: {
				type: "boolean",
				description: "Whether the endpoint security agent is installed.",
			},
			ansible_host: {
				type: "string",
				description: "Address a run connects to.",
				"x-canopy": { scope: ["machine"] },
			},
			tamanu_caddy_extra_hostnames: {
				type: "array",
				description: "Additional hostnames the proxy serves.",
				items: { type: "string" },
			},
			podman_network_subnets_v4: {
				type: "array",
				items: {
					type: "object",
					required: ["subnet", "gateway"],
					properties: {
						subnet: { type: "string" },
						gateway: { type: "string" },
					},
				},
			},
			tamanu_caddy_tls_dns_iam: {
				type: "object",
				description: "Route 53 credentials.",
				required: ["access_key_id", "secret_access_key"],
				properties: {
					access_key_id: { type: "string" },
					secret_access_key: { type: "string", minLength: 8 },
				},
				"x-canopy": { secret: true, scope: ["machine"] },
			},
		},
		"x-canopy": {
			playbooks: {
				"tamanu-install.yml": {
					description: "Every arrangement a Tamanu server requires.",
					intent: "configure",
					preset: "install",
					applications: ["tamanu-central", "tamanu-facility"],
					tags: ["app", "base"],
				},
				"tamanu-upgrade.yml": {
					description: "The upgrade of the Tamanu version.",
					intent: "upgrade",
					preset: "upgrade",
					applications: ["tamanu-central", "tamanu-facility"],
					tags: [],
				},
				"base-install.yml": {
					description: "The host arrangement.",
					intent: "configure",
					tags: [],
				},
			},
		},
	};
	await sql.query(
		`INSERT INTO ansible_catalogue (document, digest, read_at, first_checked_at, checked_at)
		 VALUES ($1::jsonb, 'seed', NOW(), NOW(), NOW())
		 ON CONFLICT (id) DO UPDATE SET document = EXCLUDED.document, digest = 'seed', read_at = NOW()`,
		[JSON.stringify(document)],
	);
}

/** An Ansible variable at one machine, or at an environment. */
export async function seedAnsibleVariable(
	sql: Sql,
	opts: {
		machineId?: string;
		serverGroupId?: string;
		rank?: ServerRank;
		name: string;
		value: unknown;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO ansible_variables (machine_id, server_group_id, rank, name, value)
		 VALUES ($1, $2, $3, $4, $5::jsonb)`,
		[
			opts.machineId ?? null,
			opts.serverGroupId ?? null,
			opts.rank ?? null,
			opts.name,
			JSON.stringify(opts.value),
		],
	);
}

// ── Vulnerabilities ─────────────────────────────────────────────────────────

export type VulnerabilitySeverity =
	| "critical"
	| "high"
	| "medium"
	| "low"
	| "unrated";
/** A tracked repository's name, or `linux`. */
export type VulnerabilitySource = string;
export type VulnerabilityOutcome = "not_affected" | "accepted_risk" | "will_fix";
export type VulnerabilityScope =
	| "runtime"
	| "build"
	| "development"
	| "test"
	| "design"
	| "other";

export interface SeededEntry {
	/** Absent for the catch-all. */
	workspacePackages?: string[];
	outcome: VulnerabilityOutcome;
	reason?: string;
	issueUrl?: string;
}

/** What a repository's default branch carries: the read, the packages, and how
 * each workspace package reaches them. */
export async function seedRepositoryPackages(
	sql: Sql,
	opts: {
		repository: string;
		commit?: string;
		ecosystem?: string;
		packages: Array<{
			name: string;
			version: string;
			paths: Array<{
				workspace: string;
				scope?: VulnerabilityScope;
				optional?: boolean;
				direct?: boolean;
				chain?: string[];
			}>;
		}>;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO repository_reads (repository, commit_sha, read_at)
		 VALUES ($1, $2, NOW())
		 ON CONFLICT (repository) DO UPDATE SET commit_sha = EXCLUDED.commit_sha, read_at = NOW()`,
		[opts.repository, opts.commit ?? "3f9c2abcdef0123456789"],
	);
	const ecosystem = opts.ecosystem ?? "npm";
	for (const p of opts.packages) {
		await sql.query(
			`INSERT INTO repository_packages (repository, ecosystem, name, version)
			 VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING`,
			[opts.repository, ecosystem, p.name, p.version],
		);
		for (const path of p.paths) {
			await sql.query(
				`INSERT INTO repository_package_paths
					(repository, ecosystem, name, version, workspace_package, scope, optional, direct, chain)
				 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)`,
				[
					opts.repository,
					ecosystem,
					p.name,
					p.version,
					path.workspace,
					path.scope ?? "runtime",
					path.optional ?? false,
					path.direct ?? false,
					path.chain ?? [p.name],
				],
			);
		}
	}
}

/** One advisory: the cached OSV record, the matches that tie it to the package
 * versions it hits, and an item for each source that carries one.
 *
 * Exposure is worked out from the repositories and machines seeded beside it
 * (see {@link seedRepositoryPackages} and {@link seedMachinePackages}), so an
 * item whose source carries none of its versions is closed. */
export async function seedVulnerability(
	sql: Sql,
	opts: {
		id: string;
		/** The sources that have an item for it. Defaults to `source`. */
		sources?: VulnerabilitySource[];
		source?: VulnerabilitySource;
		summary?: string;
		details?: string;
		aliases?: string[];
		severity?: VulnerabilitySeverity;
		/** The ecosystem the matches are in. Defaults to `npm` for a repository
		 * and `Ubuntu:22.04:LTS` for Linux. */
		ecosystem?: string;
		/** The package versions the advisory hits. */
		matches: Array<{ package: string; version: string }>;
		/** The package's affected ranges, by its introduced and fixed versions. */
		fixed?: string;
	},
): Promise<void> {
	const sources = opts.sources ?? [opts.source ?? "tamanu"];
	const linux = sources.includes("linux");
	const ecosystem = opts.ecosystem ?? (linux ? "Ubuntu:22.04:LTS" : "npm");
	const affected = opts.matches
		.map((m) => m.package)
		.filter((name, index, all) => all.indexOf(name) === index)
		.map((name) => ({
			package: { ecosystem, name },
			ranges: [
				{
					type: linux ? "ECOSYSTEM" : "SEMVER",
					events: [
						{ introduced: "0" },
						...(opts.fixed ? [{ fixed: opts.fixed }] : []),
					],
				},
			],
		}));
	await sql.query(
		`INSERT INTO vulnerabilities (id, aliases, summary, details, severity, affected, modified_at, published_at)
		 VALUES ($1, $2, $3, $4, $5, $6::jsonb, NOW(), NOW())`,
		[
			opts.id,
			opts.aliases ?? [],
			opts.summary ?? `Advisory ${opts.id}`,
			opts.details ?? "",
			opts.severity ?? "high",
			JSON.stringify(affected),
		],
	);
	for (const match of opts.matches) {
		await sql.query(
			`INSERT INTO vulnerability_matches (vulnerability_id, ecosystem, package, package_version)
			 VALUES ($1, $2, $3, $4)`,
			[opts.id, ecosystem, match.package, match.version],
		);
	}
	for (const source of sources) {
		await sql.query(
			`INSERT INTO vulnerability_items (vulnerability_id, source, search_text)
			 VALUES ($1, $2, concat_ws(' ', $1::text, array_to_string($3::text[], ' '), $4::text, $2::text, $5::text, (
			   SELECT string_agg(DISTINCT p.workspace_package, ' ')
			   FROM repository_package_paths p
			   WHERE p.repository = $2 AND p.name = ANY($6::text[])
			 )))`,
			[
				opts.id,
				source,
				opts.aliases ?? [],
				opts.summary ?? `Advisory ${opts.id}`,
				opts.matches.map((m) => m.package).join(" "),
				opts.matches.map((m) => m.package),
			],
		);
	}
}

/** The model's suggestion for an item, which leaves it open. */
export async function seedVulnerabilitySuggestion(
	sql: Sql,
	opts: {
		id: string;
		source?: VulnerabilitySource;
		entries: SeededEntry[];
		basis?:
			| "dependency_path_only"
			| "advisory_text_only"
			| "dependency_path_and_advisory_text"
			| "insufficient_information";
		model?: string;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO vulnerability_suggestions (vulnerability_id, source, entries, basis, model)
		 VALUES ($1, $2, $3::jsonb, $4, $5)`,
		[
			opts.id,
			opts.source ?? "tamanu",
			JSON.stringify(entryJson(opts.entries)),
			opts.basis ?? "dependency_path_only",
			opts.model ?? "e2e-model",
		],
	);
}

function entryJson(entries: SeededEntry[]) {
	return entries.map((e) => ({
		workspace_packages: e.workspacePackages ?? null,
		outcome: e.outcome,
		reason: e.reason ?? null,
		issue_url: e.issueUrl ?? null,
	}));
}

/** A decision already taken on an item. Returns its identifier. */
export async function seedVulnerabilityDecision(
	sql: Sql,
	opts: {
		id: string;
		source?: VulnerabilitySource;
		/** A whole decision of this outcome, when `entries` is not given. */
		outcome?: VulnerabilityOutcome;
		entries?: SeededEntry[];
		reason?: string;
		via?: "ui" | "model" | "mcp";
		actor?: Record<string, unknown>;
		/** The workspace packages it covered when made. */
		coveredHeld?: string[];
	},
): Promise<string> {
	const entries = opts.entries ?? [
		{
			outcome: opts.outcome ?? "will_fix",
			reason:
				opts.reason ?? (opts.outcome === "will_fix" ? undefined : "e2e reason"),
		},
	];
	const rows = await sql.query<{ id: string }>(
		`INSERT INTO vulnerability_decisions
			(vulnerability_id, source, actor, via, severity_held, affected_held, covered_held)
		 VALUES ($1, $2, $3::jsonb, $4,
		         (SELECT severity FROM vulnerabilities WHERE id = $1),
		         (SELECT affected FROM vulnerabilities WHERE id = $1), $5)
		 RETURNING id`,
		[
			opts.id,
			opts.source ?? "tamanu",
			JSON.stringify(opts.actor ?? { kind: "operator", login: "seed@example.com" }),
			opts.via ?? "ui",
			opts.coveredHeld ?? [],
		],
	);
	const decisionId = rows[0]!.id;
	let position = 0;
	for (const entry of entryJson(entries)) {
		await sql.query(
			`INSERT INTO vulnerability_decision_entries
				(decision_id, position, workspace_packages, outcome, reason, issue_url)
			 VALUES ($1, $2, $3, $4, $5, $6)`,
			[
				decisionId,
				position++,
				entry.workspace_packages,
				entry.outcome,
				entry.reason,
				entry.issue_url,
			],
		);
	}
	return decisionId;
}

/** The newest decision of an item stopped standing. */
export async function seedVulnerabilityLapse(
	sql: Sql,
	opts: {
		id: string;
		source?: VulnerabilitySource;
		reason?: Record<string, unknown>;
	},
): Promise<void> {
	await sql.query(
		`INSERT INTO vulnerability_lapses (vulnerability_id, source, decision_id, reason)
		 SELECT vulnerability_id, source, id, $3::jsonb FROM vulnerability_decisions
		 WHERE vulnerability_id = $1 AND source = $2 ORDER BY created_at DESC LIMIT 1`,
		[
			opts.id,
			opts.source ?? "tamanu",
			JSON.stringify(
				opts.reason ?? { kind: "severity_rose", from: "medium", to: "critical" },
			),
		],
	);
}

/** A machine's last package report. An `ecosystem` of `null` is a report
 * Canopy could not place. */
export async function seedMachinePackages(
	sql: Sql,
	opts: {
		machineId: string;
		distribution?: string;
		release?: string;
		ecosystem?: string | null;
		packages?: Array<{ name: string; version: string }>;
		/** Defaults to the number of packages. */
		packageCount?: number;
	},
): Promise<void> {
	const packages = opts.packages ?? [];
	await sql.query(
		`INSERT INTO machine_package_reports
			(machine_id, distribution, release, ecosystem, digest, package_count)
		 VALUES ($1, $2, $3, $4, $5, $6)`,
		[
			opts.machineId,
			opts.distribution ?? "ubuntu",
			opts.release ?? "22.04",
			opts.ecosystem === undefined ? "Ubuntu:22.04:LTS" : opts.ecosystem,
			randomUUID(),
			opts.packageCount ?? packages.length,
		],
	);
	for (const p of packages) {
		await sql.query(
			`INSERT INTO machine_packages (machine_id, name, version) VALUES ($1, $2, $3)`,
			[opts.machineId, p.name, p.version],
		);
	}
}

/** The login the e2e stack's debug build acts as, an administrator. */
export const DEV_LOGIN = "admin@localhost";

/** Make `login` a person principal holding `role`, as an operator granting it
 * does. The login is its tailnet login credential, which is what the caller is
 * matched by. */
export async function seedAccessListEntry(
	sql: Sql,
	role: "admin" | "pm",
	login: string,
): Promise<void> {
	const rows = await sql.query<{ id: string }>(
		`INSERT INTO principals (kind, name) VALUES ('person', lower($1)) RETURNING id`,
		[login],
	);
	const id = rows[0]!.id;
	await sql.query(
		`INSERT INTO credentials (principal_id, kind, login) VALUES ($1, 'tailnet_login', lower($2))`,
		[id, login],
	);
	await sql.query(
		`INSERT INTO holdings (principal_id, role_id, reason, given_by)
		 SELECT $1, id, 'seed', 'seed' FROM roles WHERE name = $2`,
		[id, role],
	);
}

/** Remove every person principal, and with them the roles they held. */
export async function resetAccessLists(sql: Sql): Promise<void> {
	await sql.query("DELETE FROM principals WHERE kind = 'person'");
}

/** Choose `path` as `login`'s homepage. */
export async function seedHomepage(
	sql: Sql,
	path: string,
	login: string = DEV_LOGIN,
): Promise<void> {
	await sql.query(
		"INSERT INTO operator_homepages (login, path) VALUES (lower($1), $2) ON CONFLICT (login) DO UPDATE SET path = EXCLUDED.path",
		[login, path],
	);
}

/** The homepage `login` has chosen, or `null`. */
export async function chosenHomepage(
	sql: Sql,
	login: string = DEV_LOGIN,
): Promise<string | null> {
	const rows = await sql.query<{ path: string }>(
		"SELECT path FROM operator_homepages WHERE login = lower($1)",
		[login],
	);
	return rows[0]?.path ?? null;
}

/** Clear every operator's homepage choice. */
export async function resetHomepages(sql: Sql): Promise<void> {
	await sql.query("TRUNCATE operator_homepages");
}
