# Take out the Kubernetes cluster relay

The relay architecture, and the cryptography of its transport, are being re-evaluated.
The relay and everything only it feeds come out.
A Kubernetes cluster stays as a host and a check target, so a successor can report on one without rebuilding the model.
No Kubernetes cluster is registered in production, so nothing needs migrating beyond dropping what is removed.

The specs, code and tests removed here are the record for reinstating the relay: rebuild from this card's merge in git history if the re-evaluation keeps the design.

## Decisions

- Remove the relay, not switch it off (option b of the interview): the hub, the in-cluster relay, the protocol and its key pinning all go.
- Keep the `kubernetes_clusters` table, `Scope::Cluster` and its columns, and the applications host column (`kubernetes_cluster_id` and the one-host CHECK).
- Remove the registry (register, confirm, reissue, remove) and the cluster page (detail, update) with their SPA routes, and the Kubernetes clusters and cluster relay connection access nouns and the `relay` role.
- Remove the substrate checks and the reserved `kubernetes` check source; the relay was their only filer.
- Strip the relay's columns from `kubernetes_clusters`: `relay_identity_id`, `last_answered_at` and `registered_at` (drafts go with registration). Keep `name` and the down threshold (`alert_when_down_for`), which reachability grades against.
- Leave #N1, #R7, #S7 and #P1 where they are for the re-evaluation to rework.

## Checklist

### Relay and hub

- [ ] Delete `crates/relay` and `crates/relay-protocol`, and drop them from the workspace `Cargo.toml` and `Cargo.lock`
- [ ] Delete `crates/jobs/src/relay/` and `crates/jobs/src/bin/relayhub.rs`; drop the module from `crates/jobs/src/lib.rs` and any `quinn` or relay-only dependencies from `crates/jobs/Cargo.toml`
- [ ] Delete `crates/jobs/tests/it/relay.rs`, `relay_ingest.rs`, `relay_end_to_end.rs` and their `mod` lines
- [ ] Remove `relay` and `relayhub` from the binary groups in `.github/workflows/cd.yml`, and any `justfile` recipes or release config naming them
- [ ] Note in the PR that infra's deployment of the hub and of each cluster's relay must be removed in step (the ops repository, not this one)

### Model

- [ ] Migration (`just migration`) dropping `relay_identity_id`, `last_answered_at` and `registered_at` from `kubernetes_clusters`, and the relay devices it leaves orphaned
- [ ] Same migration: delete the `relay` role and its holdings, and the `kubernetes_clusters` and `cluster_relay_connection` nouns with their role permissions
- [ ] `crates/database/src/kubernetes_clusters.rs`: drop drafts, registration, relay-identity lookups and `stamp_answered`; keep `get_by_id`, `applications`, `last_reported_at`, `reachability`, `names_by_ids` and the threshold
- [ ] Remove the relay references in `devices.rs` (re-keying a relay identity) and `access/principals.rs` (the "Kubernetes clusters it relays for" guard)
- [ ] Access catalogue: remove `KubernetesClusters` and `ClusterRelayConnection`; fix every `needs(…)` naming them
- [ ] Remove the `kubernetes` check source from `commons-types/src/source.rs` and its reservation, and any catalogue seeding of the substrate checks
- [ ] Check `issues.rs`, `statuses.rs`, `check_policies.rs`, `silenced_refs.rs`, `self_alerts.rs`, `audit.rs` and `seed.rs` for relay-only paths, keeping the cluster scope itself
- [ ] Update `// spec: K8S` citations and doc comments that cite removed sections ("Cluster registry", "A cluster's page", "Checks determined about the substrate")

### Private server and SPA

- [ ] Delete `fns/kubernetes_clusters.rs` and `fns/clusters.rs` and unmount them; delete `tests/it/kubernetes_clusters.rs` and its `mod` line
- [ ] Delete `KubernetesClusters.tsx`, `ClusterDetail.tsx` and `ClusterEdit.tsx`, their routes and nav entries in `App.tsx`, and their entries in `safety-modes.ts` and `lib/audit.ts`
- [ ] `ChecksTable.tsx` and `SilencedRefsSection.tsx`: stop linking a cluster-scoped check or silence to a cluster page, keeping the cluster's name
- [ ] Keep naming the cluster an application runs on (applications page, MCP `get_server`)
- [ ] Delete `e2e/kubernetes-clusters.spec.ts` and `e2e/clusters.spec.ts`; trim `e2e/seed.ts` and the cluster parts of `projects.spec.ts` and `server-figures.spec.ts` to what still exists
- [ ] `just gen-openapi`, committing `openapi.json` and `api-types.ts`; confirm the public API is untouched (`just check-generated`)

### Verify

- [ ] `just check`, no warnings, `cargo fmt`
- [ ] `just test -p database`, `-p jobs`, `-p private-server`, `just typecheck`, and the e2e specs touched
- [ ] `grep -rni relay` over `crates`, `private-web/src`, `private-web/e2e` and `.workhorse/specs` turns up only unrelated senses (PGRO's progress relaying, Tamanu sign-in)
