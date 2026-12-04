# Inventory and unify device authentication methods

Canopy's three fixed access levels, five compiled-in device roles and two fleet query token grants are replaced by one model. A **principal** holds **credentials** of any kind and **roles**, directly or through **tailnet grants** and **machine grants**, and a role is a global set of Read and Write on a catalogue of nouns. The specs are under `.workhorse/specs/private-server/access/` (ACC, ACCROL, ACCGRT), with the dependent specs edited to name permissions. The mockups are in `.workhorse/design/mockups/p6/h-*.html`.

## Today's authentication, for reference

- **Device key.** An mTLS client certificate the ingress forwards in a header (`mtls` or `xfcc`, chosen by `CANOPY_DEVICE_AUTH_CERT_HEADER`), matched to `device_keys.key_data` where active; a tailnet node id, on the private server's `/public` mount only, matched to `devices.tailscale_node_id`, with one optional tag gate from `TAILSCALE_REQUIRED_TAG`; and QUIC mTLS for the cluster relay. The extractor is in `crates/commons-servers/src/device_auth/mod.rs`, and every authenticated request writes `device_connections`.
- **Device roles.** `DeviceRole` is `Admin`, `Releaser`, `Machine`, `BackupRestore`, `Relay`; admin passes every role check but the relay connection. Finer checks are rows: `may_manage_dns` / `may_manage_tls`, enabled `restore_replicas` declarations, `identity_grants`.
- **People.** `Tailscale-User-Login` / `-Name` headers from the ingress, trusted as-is. `TailscaleUser` (about 130 handlers), `TailscalePm` (6), `TailscaleAdmin` (221). Admin and PM come from `access_list_entries` or the `bes.au/cap/canopy` capability with `admin` / `pm` true and `tag:server-canopy` as destination, read from the Tailscale API every 60 seconds. Debug builds shortcut to `admin@localhost` unless `CANOPY_TRUST_TAILSCALE_HEADERS` is set.
- **Fleet query tokens.** `canopy_mcp_` bearer tokens stored by hash, one-year expiry, `grants` held to `triage` and `notes` by a CHECK constraint, fixed at mint.
- **Other secrets.** The server-versions page and upgrades calendar share one static environment secret; the identity-token issuer takes its issuer and keys from the environment. Neither is a principal credential, and neither changes here.
- **Tables.** `access_list_entries`, `tailscale_users`, `operator_sessions`, `devices`, `device_keys`, `device_connections`, `machine_enrollment_tokens` and `_challenges`, `mcp_tokens`, `relying_parties`, `identity_grants`, `restore_replicas`, `restore_consumer_capabilities`, `kubernetes_clusters.relay_identity_id`, `audit_entries`.
- **Code to retire.** `DeviceRole` (Admin 14 uses, BackupRestore 6, Machine 37, Relay 16, Releaser 6), the `TailscaleUser` / `TailscalePm` / `TailscaleAdmin` extractors, `access_list_entries`, and the `mcp_tokens.grants` catalogue.

## Notes

### Grant storage

Tailnet grants and machine grants share one `grants` table with an `origin` column (`tailnet`, `machine`).

- Everything but the condition is common to both kinds: name, the roles given (one grant-roles join table), suspension (who, when, why), last used, and whether the grant is its origin's default case. Holdings "through grant X" reference one table, and Query permissions, the self-reduction confirmation and suspension read both kinds without a union.
- The condition is stored as one nullable column set per origin, in the shape `database::issues::Scope` uses: capability key, operator and value for a tailnet grant; field and a typed value for a machine grant, with `group_id` a real foreign key so a group condition follows the group's lifecycle. A `CHECK` holds each column set to its origin, and allows all of them null only on the default case. A partial unique index allows one default per origin.
- In Rust the condition is one `GrantCondition` enum mapped to and from the columns (`from_columns` / `to_columns`), never matched over the columns by hand.
- Separate tables would only pay off if the two kinds diverged, for example tailnet grants carrying policy-sync state machine grants never need. Revisit then.

### Principal and credential storage

- `devices` is renamed `principals` and gains `kind` and `name`, so every device id survives as its principal's id and the thirteen tables with a `device_id` foreign key (`machines`, `backup_runs`, `statuses`, `artifacts`, `restore_replicas`, `kubernetes_clusters.relay_identity_id`, …) keep pointing at the same rows without a data migration. Their column names stay `device_id`: each still names a principal acting on the device API.
- The binding to a machine stays `machines.device_id`; a bound principal is one a live machine points at. No second binding column.
- Credentials are one `credentials` table with a `kind` column and one nullable column set per kind, held to its kind by a `CHECK`, in the shape the grants table uses: the enrolled key's `key_data` (moved from `device_keys`, keeping each key's id, name and last authenticated time), the tailnet node's id, name and tailnet (moved off `devices`), the tailnet tag, the tailnet login, the GitHub Actions repository, workflow file and environment, and the bearer token's digest and expiry (moved from `mcp_tokens`). Revocation (who, when) and last matched are common columns. A partial unique index per kind over live rows refuses a credential identical to a live one another principal holds.
- In Rust a credential is one `CredentialKind` enum mapped to and from the columns, never matched over the columns by hand.
- `tailscale_users` stays as the cache of Tailscale's user list (names and pictures for logins that may never have called Canopy); a person principal is joined to it by login. `operator_sessions.login` becomes `principal_id`.
- "Managed by Ansible" is the machine's own `managed_by_ansible` Ansible variable, so a machine grant on it reads `ansible_variables` at the machine scope.

### Deciding a request

- One extractor per path resolves the request to a principal (ACC#requests) and loads its effective permissions once per request: the union of live roles over live holdings, direct ones not past their end date, and grant ones whose grant is live and covers the principal now. Machine grants are evaluated against the machine's current fields, tailnet grants against the last policy read.
- A handler declares the permission it needs as a third clause of its `routes!` entry, beside the grade and the audit clause: `routes!(write, audit(MaintenanceDeclared), needs(MaintenanceWindows: Write): declare)`, with `needs(open)` for an unauthenticated route (enrolment, the open reads) and `bound` / `unbound` qualifiers for device API routes that act for the calling machine or must not. The macro grammar makes the clause mandatory, so a route without one fails to compile. The declaration is recorded as an `x-canopy-permission` OpenAPI extension, read back at startup into an `AccessMap` the way `AuditMap` and the safety grades are, and enforced by one layer that resolves the principal, checks the permission and leaves a `Caller` in the request's extensions. `TailscaleAdmin` / `TailscalePm` / `TailscaleUser` and the device API's role structs are replaced by a `Caller` extractor that carries the principal and its effective permissions, for handlers that need the identity or a second check (artifacts' group-scoped registration, MCP tools). The extension also tells the SPA which permission each operation needs.
- The debug-build shortcut keeps acting as a fixed principal holding `admin`, so existing tests stay admin for free; `CANOPY_TRUST_TAILSCALE_HEADERS=1` keeps exercising the real path.
- Audit actors become a principal reference. `audit_entries` keeps its stored actor kinds for history; new entries name the principal and, for a tag match, the node.

### Per-subject grants stay

Identity grants (machine or application to relying party) and the per-application DNS and TLS grants stay as they are. Roles gate the endpoints (Write on identity tokens, DNS names, TLS certificates, all in `fleet-machine`); the grant decides which subject a request may act for. Folding them into roles would let a machine's principal act for every application on it, which IDP rules out.

### Upgrade mapping

The migration gives every existing identity the access it had:

- Each login on the admin list holds `admin` directly, each on the PM list `pm` directly, with the reason "access list". The lists are then dropped.
- Each device becomes a principal of the machine kind (bound to its machine) or service kind (otherwise), keeping its id, keys and tailnet node. Its role maps to a direct holding: `admin` to `admin`, `releaser` to `releaser`, `backup-restore` to `restore-consumer`, `relay` to `relay`. `machine` devices hold `fleet-machine` through the default machine grant and need no direct holding.
- Each fleet query token becomes a fleet query agent principal holding its token as a bearer token credential, holding `everyone` directly (its client could read everything) and `triage` / `notes` for its grants.
- The tag gate in `TAILSCALE_REQUIRED_TAG` goes with the environment variable: a tailnet node or tag now has to be named by a credential to authenticate at all.

## Build

Each phase leaves `just check` and the targeted tests passing. The old access lists, device roles and token grants keep working until the cutover phase, and are dropped in the last.

### Spec citations

- [x] Point the 30 `spec: ADM…` citations (`fns/access.rs`, `fns/commons.rs`, `tailscale_auth.rs`, `tailnet_directory.rs`, `database/src/audit.rs`, `access_lists.rs`, `Permissions.tsx`, `TamanuSignIn.tsx` and their tests) at ACC, ACCROL or ACCGRT, or drop them where the code goes later, so `just check-specs` passes.

### Schema and upgrade

- [x] `just migration access_model`: rename `devices` to `principals`, add `kind`, `name` (unique ignoring case), suspension columns and `last_matched_at`. `principals.role` becomes nullable (only device principals hold one) and stays, with `device_keys`, the tailnet node columns, `mcp_tokens` and `access_list_entries`, until the code stops reading them; the migration copies them into the new tables.
- [x] Same migration: `credentials` per the storage note; move `device_keys`, the tailnet node columns and `mcp_tokens` into it, keeping ids.
- [x] Same migration: `roles`, `role_permissions` (role, noun, verb), `holdings` (principal, role, end date, reason, given by), `grants`, `grant_roles`, with suspension columns on roles and grants and `last_used_at` on grants and holdings.
- [x] Same migration: seed the roles of ACCROL#seeded-roles and the grants of ACCGRT#seeded-grants.
- [x] Same migration, per the upgrade mapping: a person principal and direct `admin` / `pm` holding per access list login (reason "access list"); device roles to direct holdings; each fleet query token to a fleet query agent principal holding `everyone` plus `triage` / `notes`.
- [x] Diesel models in `crates/database/src/access/` (`principals.rs`, `credentials.rs`, `roles.rs`, `holdings.rs`, `grants.rs`) with `CredentialKind` and `GrantCondition` mapped through `from_columns` / `to_columns`. The `Device` model stays on the `principals` table, selecting device principals only, until the cutover replaces it.
- [x] `database/tests/it/access_upgrade.rs`: seed each old shape (admin and PM list logins, a device of each role, a token with each grant) on the migration before, run the migration, assert each identity's effective permissions.

### Catalogue and effective permissions

- [x] `database::access::catalogue`: `Noun` enum with the verbs each accepts and its section, `Verb`, `Permission`, matching ACCROL#the-catalogue row for row. Test that the seeded roles name only catalogue nouns and that `admin` holds every verb on every noun.
- [x] `EffectivePermissions::of(conn, principal, now, capabilities)`: direct holdings not past their end date (decided at read time, so no sweep ends them), machine grant holdings evaluated in Rust against the bound live machine's group, rank, `cloud` and `managed_by_ansible` (read with the one `is_truthy` the runs use), and tailnet grant holdings evaluated in Rust against the caller's capability values; live roles only; Write implies Read. Tests for each holding route, end dates, suspended role, suspended grant, archived machine.

### Request resolution

- [x] `commons_servers::access::resolve` (`access/resolve.rs`; the layer is `access/layer.rs`): one function per path from request parts to a principal, refusing no match, a revoked-only match, two principals (naming both) and a suspended principal, and stamping `last_matched_at` on principal and credential.
  - [x] Operator path: `Tailscale-User-Login` to the person principal, made just in time with its tailnet login credential. Keep the debug shortcut as a fixed `admin@localhost` principal holding `admin`, and `CANOPY_TRUST_TAILSCALE_HEADERS`.
  - [x] Tailnet device path (`access/resolve.rs`): node id to a tailnet node credential and the node's `DirectoryEntry.tags` to tailnet tag credentials, refusing two principals; record the node on a tag match. Remove `TAILSCALE_REQUIRED_TAG`.
  - [x] Internet device path (`access/resolve.rs`): client certificate to an enrolled key credential; with no certificate, a bearer token verified as a GitHub Actions claim.
  - [x] Fleet query internet path (`public-server/src/mcp.rs`): bearer token digest to a bearer token credential, held to fleet query agents and to expiry.
  - [x] Relay connection (`jobs/src/relay/mod.rs`): enrolled key to its principal, needing Write on cluster relay connection.
- [x] GitHub Actions claim verification: `oidc::github` (done, with a local signing key for each refusal) checks signature, issuer, audience, expiry and names the repository, workflow path and environment; `commons_servers` fetches and caches GitHub's JWKS, takes the configured audience (new setting), and matches the claims to the credential.
- [x] Error variants for each refusal in `commons-errors`, with headings in ERRORS.md.

### Permission declarations

- [x] `vendor/canopy-utoipa-axum`: the mandatory `needs(…)` clause in `routes!` (including `open`, `bound`, `unbound`), recorded as `x-canopy-permission`; macro tests for the accepted and refused forms.
- [x] `commons_servers::access::AccessMap::from_openapi` and the enforcing layer, mounted on the private server, the private server's `/public` mount and the public server; the `Caller` extractor.
- [x] Test that every route in both OpenAPI documents carries a permission extension naming a catalogue noun and a verb it accepts.
- [x] `audit::Actor::Principal { id, name, principal_kind, node, application }` for new entries (a person principal stays `Operator`, named by its login); the stored `Operator`, `Device` and `Token` actors stay readable for history. Device handlers' `audit.acting_as(device_actor(…))` takes the principal.
- [x] Safety mode sessions keyed by principal (`safety.rs`, `operator_sessions`). Decided not to change: a safety-mode session belongs to an operator, and an operator is a person principal named by its login, so keying the session by login is keying it by principal. A machine or service principal raises no mode, since only the operator API is graded. Nothing to rekey.

### Cutover, by catalogue section

Done as one pass: every `TailscaleUser` / `TailscalePm` / `TailscaleAdmin` and device role extractor is gone, each handler takes `Caller` where it needs the identity, and every `routes!` entry declares its `needs(...)`: Read for a read-only grade and Write for a write or danger one, on the noun the action falls under. Until the admin API replaces the old tables' writers, triggers (`mirror_old_access_tables`) copy each write to a device key, device role, tailnet node, access list entry or fleet query token into the credentials and holdings that authentication reads; they go with the tables in the removal phase. Tests that denied by level (`access_levels.rs`, `access.rs`) are replaced by `access_requests.rs`.

Each item swaps the module's `TailscaleUser` / `TailscalePm` / `TailscaleAdmin` or device role extractor for a `needs(…)` clause and `Caller`, and adjusts its tests.

- [x] Fleet: `server_groups.rs`, `machines.rs`, `applications.rs`, `devices.rs`, `statuses.rs`, `healthchecks.rs`, `issues.rs`, `silenced_refs.rs`, `maintenance.rs`, `upgrade_plans.rs`, `ansible*.rs`, `tamanu_sign_in.rs`, `kubernetes_clusters.rs`; public `statuses.rs`, `machines.rs`, `applications.rs`, `tags.rs`.
- [x] Names and certificates: `domains.rs`, `dns_names.rs`, `certificates.rs`; public `names.rs`, keeping the per-application DNS and TLS grants as the second check.
- [x] Backups and restores: `backups.rs`, `wal_archiving.rs`, `restore_replicas.rs`, `reporting_schemas.rs`, `migration_tests.rs`, `clusters.rs`; public `backup.rs` (bound, Write on backup runs, including the WAL archive credential and target endpoints) and `restore.rs` (unbound, restore replica work or restore-health reports).
- [x] Releases: `versions.rs`; public `versions.rs`, `artifacts.rs` (Write on artifacts, plus Write on reporting schemas for a group-scoped registration).
- [x] Monitoring: `incidents.rs`, `memory.rs`, `vulnerabilities.rs`, `self_alerts.rs`; public `packages.rs`.
- [x] Access and settings: `audit.rs`, `identity.rs` (relying parties), public `identity.rs` (Write on identity tokens, identity grants as the second check), `sql.rs`, `homepage.rs`, `safety.rs`, `bestool.rs`.
- [x] Fleet query interface: `canopy-mcp/src/caller.rs` `Caller` becomes the principal with its effective permissions; each tool checks Read on the nouns it reads and the write permission MCP names; drop `AdminCheck` and the grant constants. Remove `tailnet_guard::reject_tagged_devices` in favour of refusing tailnet node and tag credentials on the operator path.
- [x] `commons.current_user_level` becomes `commons.current_principal`, answering the principal and its effective permissions, and an error (never narrower permissions) when the tailnet policy cannot be read.

### Tailnet and machine grants

- [x] `tailnet_directory/policy.rs`: replace `level_by_policy` / `grantees_by_policy` with the caller's Canopy capability values, resolving sources per ACCGRT#resolving-policy-sources; keep `home` / `priority` for the homepage.
- [x] On each successful policy read (the monitor's loop and the PM suggestions), make a person principal for each covered login without one, and compute the uncovered values (excluding `home` and `priority`). Without a directory, only the default case covers anyone.
- [x] Machine grant conditions on group (deleted with the group), rank, cloud-hosted and managed by Ansible, re-evaluated per request.

### Guards and administration

- [x] Lockout guard (`private-server/src/access_guard.rs`, one comparison with the self-reduction; refuses only a change that leaves nobody where somebody could before, so an instance with no administrator can still be set up): refuse any change leaving no live principal with Write on principals and Write on roles.
- [x] Self-reduction: one before/after comparison of the caller's effective permissions around any access change, returning a confirmation (loss list by section, and for a role or grant change the other principals losing a permission) unless the request carries the confirmation.
- [x] Audit actions in the `actions!` catalogue for creating, deleting, suspending and resuming principals; adding, editing and revoking credentials; giving and ending direct holdings; and creating, editing, suspending, resuming and deleting roles and grants.
- [x] Private API `fns/principals.rs` (done: principals, credentials, holdings, roles, grants, query permissions; open: provisioned enrolled keys (DPK) move off `fns/devices.rs` onto principals), `fns/roles.rs`, `fns/grants.rs` (tailnet and machine) and `fns/query_permissions.rs`, graded so widening is issues and narrowing invalidates; bearer token minted once in the response; provisioned enrolled keys (DPK) moved onto principals; `just gen-openapi`. Provisioning stays at `devices/provision_credential`, now naming the principal it is for (a service, CI workflow or machine) and refusing any other kind; the device page offers it, as DPK asks.
- [x] Public API: `just gen-openapi && just gen-api`, and confirm `cargo-semver-checks` passes against the published client. CI's `generated`, `semver` and `api-crate` jobs pass.

### SPA

- [x] `useIsAdmin.tsx` becomes a `usePermissions` provider over `commons.current_principal` (refreshed, kept on a failed refresh, undetermined banner while the first answer fails); a `useCan(noun, verb)` hook; swap the 36 files reading `useAccessLevel` / `useIsAdmin`.
- [x] Settings › Access: Principals list and principal page, Roles list and role page with the matrix, Tailnet grants, Machine grants, Query permissions, the minted-token dialog, the suspend dialog and the self-reduction confirmation, per the `h-*` mockups.
- [x] Audit log presents principal actors (`AuditLog.tsx`).
- [x] Playwright: `access-principals.spec.ts`, `access-roles.spec.ts`, `access-grants.spec.ts`, `query-permissions.spec.ts`, extending `e2e/seed.ts` for principals, credentials, roles and grants; rework `admin-gating.spec.ts` and `operators.spec.ts` to gate by permission. Written as one `access.spec.ts` over principals, roles, grants and query permissions, with `safety-modes.spec.ts` reworked onto principals; `admin-gating.spec.ts` gates by the one probe the provider answers. `operators.spec.ts` is about the people logged into boxes and has no gating to rework.

### Removal

- [x] `just migration drop_access_levels`: drop `access_list_entries`, the `access_level` type, `principals.role`, `device_keys` and `mcp_tokens`. Also drops the mirror triggers and the tailnet columns; its down restores the old shapes from the new tables.
- [x] Remove `DeviceRole` (`commons-types/src/device.rs`), the device role structs, `tailscale_auth.rs`'s extractors, `database/src/access_lists.rs`, `mcp_tokens.rs`, `fns/access.rs`, `fns/mcp_tokens.rs`, `Permissions.tsx`, `McpTokens.tsx`, their routes and their tests (`access_levels.rs`, `permissions.spec.ts`, `mcp-tokens.spec.ts`), and the seed binary's role handling.
- [x] Update AGENTS.md's admin identity and extractor guidance to the permission model.

## Explicitly rejected

- **Scopes on roles or holdings.** Canopy releases one product and runs one restore operator for everything it does, so no principal needs a role narrowed to a group, environment or record. A later product gets permissions of its own rather than a scope on a shared one.
- **A starting role in the access model.** People get `everyone` through the default tailnet grant and machines get `fleet-machine` through the default machine grant, so neither needs a setting or a protected role. People reach Canopy through the tailnet, so an identity incident is handled there (tailnet lock and Tailscale's own controls); changing a starting role in Canopy would not contain one and would only confuse.
- **Verbs other than Read and Write.** Publishing, consuming, reporting, connecting, requesting tokens and signing in are each Write on a noun of their own.
