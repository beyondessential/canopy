# Inventory and unify device authentication methods

Canopy's three fixed access levels, five compiled-in device roles and two fleet query token grants are replaced by one model. A **principal** holds **credentials** of any kind and **roles**, directly or through **tailnet grants** and **machine grants**, and a role is a global set of Read and Write on a catalogue of nouns. The specs are under `.workhorse/specs/private-server/access/` (ACC, ACCROL, ACCGRT), with the dependent specs edited to name permissions. The mockups are in `.workhorse/design/mockups/p6/h-*.html`.

## Open

- **Identity grants and DNS/TLS application grants.** Both are held per subject today: an identity grant names a machine or one application, and `may_manage_dns` / `may_manage_tls` are per application. Folding them into roles (the mockups' `sso-grafana` and `dns-and-tls`) lets a machine's principal act for every application on it, which the identity provider spec rules out ("no workload on a machine stands in for another"). Until this is settled, IDP's grants section, DOM's grants, and the endpoints of IDT, DNS (`/names/register`, `/names/entitlements`), ADR and CRT still name the `machine` and `admin` roles, and the catalogue's "Identity tokens for a relying party" nouns are provisional.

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

### Deciding a request

- One extractor per path resolves the request to a principal (ACC#requests) and loads its effective permissions once per request: the union of live roles over live holdings, direct ones not past their end date, and grant ones whose grant is live and covers the principal now. Machine grants are evaluated against the machine's current fields, tailnet grants against the last policy read.
- A handler declares the permission it needs, the way `routes!` declares a grade and an audit clause, so a route without one fails to compile. `TailscaleAdmin` / `TailscalePm` / `TailscaleUser` become a `Requires<Noun, Verb>`-style extractor; the device API's role structs become the same extractor on the device path.
- The debug-build shortcut keeps acting as a fixed principal holding `admin`, so existing tests stay admin for free; `CANOPY_TRUST_TAILSCALE_HEADERS=1` keeps exercising the real path.
- Audit actors become a principal reference. `audit_entries` keeps its stored actor kinds for history; new entries name the principal and, for a tag match, the node.

### Upgrade mapping

The migration gives every existing identity the access it had:

- Each login on the admin list holds `admin` directly, each on the PM list `pm` directly, with the reason "access list". The lists are then dropped.
- Each device becomes a principal of the machine kind (bound to its machine) or service kind (otherwise), keeping its id, keys and tailnet node. Its role maps to a direct holding: `admin` to `admin`, `releaser` to `releaser`, `backup-restore` to `restore-consumer`, `relay` to `relay`. `machine` devices hold `fleet-machine` through the default machine grant and need no direct holding.
- Each fleet query token becomes a fleet query agent principal holding its token as a bearer token credential, holding `everyone` directly (its client could read everything) and `triage` / `notes` for its grants.
- The tag gate in `TAILSCALE_REQUIRED_TAG` goes with the environment variable: a tailnet node or tag now has to be named by a credential to authenticate at all.

## Build

- [ ] Point the ADM code citations at their new homes (ACC, ACCROL, ACCGRT), so `just check-specs` passes again.
- [ ] Settle the open question, then finish IDP, IDT, DOM, DNS, ADR and CRT and the catalogue's identity-token nouns.
- [ ] Schema: principals (kind, name, bound machine), credentials (kind, the kind's fields, revoked), roles and role permissions, holdings (direct, with end date and reason), grants (as noted above), suspensions on principals, roles and grants, last-matched times.
- [ ] Migration per the upgrade mapping, with tests seeding each old shape and checking the access after.
- [ ] Permission catalogue as a Rust enum of nouns with the verbs each accepts, plus one noun per relying party.
- [ ] Request resolution: credential to principal on each path (mTLS key, tailnet node, tailnet tag, tailnet login, GitHub Actions claim, bearer token), refusal on no match, two matches (naming both) and suspension; effective permissions.
- [ ] GitHub Actions claim verification: GitHub's JWKS, issuer, configured audience, expiry, `repository`, `workflow_ref` path and `environment`.
- [ ] Per-route permission declarations replacing the Tailscale and device-role extractors, with a test that every route declares one.
- [ ] Tailnet grants: conditions over the capability value, the default case, uncovered values, provisioning person principals from the policy.
- [ ] Machine grants: conditions on group, rank, cloud-hosted and managed by Ansible, evaluated live, and the default case.
- [ ] Lockout guard and the generic self-reduction check, with the confirmation's loss list.
- [ ] Audit: principal actors, and the actions for every change to principals, credentials, holdings, roles and grants.
- [ ] Safety grades for the new handlers: widening is issues, narrowing invalidates.
- [ ] Private API endpoints for principals, roles, grants and Query permissions; `just gen-openapi`.
- [ ] Public API: device endpoints admit by permission; `just gen-openapi && just gen-api`; confirm `cargo-semver-checks` passes.
- [ ] SPA: Principals, principal page, Roles, role page with the matrix, Tailnet grants, Machine grants, Query permissions, bearer token shown once, self-reduction confirmation; controls from the caller's effective permissions. Playwright coverage for each.
- [ ] Remove the Permissions page and MCP access page, `access_list_entries`, `DeviceRole` and the token grant catalogue.

## Explicitly rejected

- **Scopes on roles or holdings.** Canopy releases one product and runs one restore operator for everything it does, so no principal needs a role narrowed to a group, environment or record. A later product gets permissions of its own rather than a scope on a shared one.
- **A starting role in the access model.** People get `everyone` through the default tailnet grant and machines get `fleet-machine` through the default machine grant, so neither needs a setting or a protected role. People reach Canopy through the tailnet, so an identity incident is handled there (tailnet lock and Tailscale's own controls); changing a starting role in Canopy would not contain one and would only confuse.
- **Verbs other than Read and Write.** Publishing, consuming, reporting, connecting, requesting tokens and signing in are each Write on a noun of their own.
