# Spec voice rewrite and full review

Rewrite every spec under `.workhorse/specs/` in the standards voice (BCP 14 keywords, one requirement per sentence, notes set apart, terms glossaried), following the house style settled in bliti and carried by seedling, and review the corpus for gaps, contradictions and cross-spec drift as it goes.
Canopy's `.workhorse/rules.md` is rewritten to that style; the Workhorse default (keyword-free plain bullets) does not apply.

## Inventory

52 specs, 5,769 lines, no RFC 2119 keywords anywhere: every spec is prose to be reclassified sentence by sentence, not a keyword sweep.
No root spec exists.

Code carries 1,928 `spec:` citations over 250 distinct targets, most of them `ID#section-slug`.
Six distinct targets (13 uses) already resolve to no heading: `FIG#figures`, `UPG#the-fleet-view`, `VTR#lapse`, `CHK#state-handling`, `RST#what-a-restore-reports`, `RPT#presentation`.
52 headings are questions ("What a group holds", "Why it exists", "When issuance fails") and become noun phrases, each rename sweeping its citations.
There is no link, anchor or citation check in CI.

## Rollout

- [x] Settle the forks below
- [x] Rewrite `.workhorse/rules.md` to the seedling shape
- [x] Add the root spec: notation, external documents, terminology
- [x] Add CI: offline link and anchor check over specs, and a code citation check; fix the six broken citations
- [x] Add the spec style check (ids, duplicate anchors, question headings, checkboxes, em-dashes, keywords in notes) once the rewrite has cleared the corpus
- [x] Pilot one spec and iterate on the voice until signed off; record each convention below (FLT, signed off)
- [x] Voice rewrite by family, one spec per commit, carrying the terminology with it (each remaining "box", bare "agent", "reporter", "relay", "cluster" and "source", and each "identity" that means a device)
- [x] Sweep code citations and links to the headings the rewrite renamed
- [ ] Reorganise the areas by subject and rename ids, as one sweep across specs, code citations and AGENTS.md files (layout to propose)
- [x] PGRO in prose in `crates/pgro/AGENTS.md`
- [ ] Final check per the spec voice checklist; report gaps resolved and open

## Decisions

1. Root spec at `.workhorse/specs/overview.md`, id `CNP`: notation, external documents, terminology.
2. MUST for data-model invariants, access and security, audit, alert grading and escalation, the public API contract, and information an operator needs in order to act; SHOULD for page layout, ordering and grouping; MAY for options.
3. Family prefixes stay (bliti's `provisioning/` precedent); `INV` becomes `ANS`. No hyphens in ids.
4. "Machine", never "box"; "operator" is a person and the restore operator is PGRO. Device and identity are two concepts (a device has an identity), and the device API is a section of the Canopy API beside the backup and healthchecks APIs; both names stay. The software on a machine is the machine agent; a named reporter of checks is a check source; the others are the Kubernetes cluster relay, the triage agent and the fleet query client.
5. The public (device) API's request and response shapes go in tables in the specs; the private API is described by behaviour.
6. Folder overviews only where the rewrite finds a claim no sibling owns.
7. Where spec and code disagree and the code decided, the spec follows the code; plain bugs are fixed on this card, one commit each; questions of intent go to the user.
8. Pilot: "Machines, applications, and devices" (FLT).
9. Areas are reorganised by subject, as one sweep with the id renames; a family moved into a folder of its own takes a shared prefix, proposed with the layout.

## Conventions settled

- Ids may carry a family prefix shared by the specs of one folder (`ANS`, `ANSIMP`, `ANSRUN`, `ANSVAR`), letters and digits only.
- "Machine", never "box".
- "Operator" means a person. The restore operator is named PGRO in prose, in specs and in `crates/pgro/AGENTS.md`; the crate, binary and paths keep `pgro`, being identifiers.
- Section references are anchor links, `[FLT](../servers/overview.md#naming)`, never a quoted heading.
- The scope sentence opens "These requirements apply to …".
- A requirement binds Canopy, never a person's choices: "Canopy MUST offer …", not "The operator MAY …"; a write names the access level it needs.
- A creation rule is a prohibition on the creator: "Canopy MUST NOT create a machine other than at an operator's request".
- A justification inline on a requirement ("…, since enrolment binds it") is cut, or moved to a note where it constrains a re-implementer.
- A claim another spec owns is linked, not restated: ranks and environments in GRP, DNS name exclusivity in DNS, type tags in APP, roles in DTR.
- History notes (how something used to be shown) are cut.
- "Operator interface", never "operator surface" or "operator UI".
- The "admin" role is kept apart from an administrator, who is an operator.
- A term is as many words as it takes to be specific, and a generic word never carries a specific meaning: "Kubernetes cluster", "Kubernetes cluster relay", "check source", never "cluster", "relay" or "source" alone.
- Device and identity are two concepts, and a device has an identity; neither word stands in for the other.
- "Machine agent" (root glossary), "Kubernetes cluster relay" (K8S), "check source" (CHK), "triage agent" (TRI), "fleet query client" (MCP); never a bare "agent", "reporter", "relay" or "source". bestool is named only where the product is meant (its version figure, the tracked repository).

## Gaps

- FLT said every machine sits in a group; the code and GRP let a machine belong to none. Resolved against the code.
- FLT said a machine without a name stays editable; the database requires a non-blank name on every machine. Resolved against the code.
- FLT said an enrolment ticket is issued on creation; the code issues one on an administrator's request, each invalidating the last, and lets creation attach a tailnet node. Resolved against the code.
- Issue notes have no spec home: MCP cites a "Notes" section of CHK that does not exist, and the issue-note audit action cited a heading that never existed (re-pointed to INC "Resolution"). Open.
- The pilot, the root glossary and DTR gave identity the role the data model puts on the device. A device holds a role and belongs to at most one machine; its identity is its active keys and tailnet identity; DTR defines both. Resolved with the user.
- Device roles other than machine (releaser, backup-restore, relay, admin) correspond to no machine, which is how device and identity came to be conflated. Noted for the DTR rewrite.

## Rewrite findings

Each family's rewrite resolved its spec-against-code disagreements in the code's favour where the code had decided, and recorded the rest here.

### Questions of intent (decided)

Félix took the recommendation on each, except where noted.

- MCP tool outputs the old spec promised and the code lacks: kept as the code has them.
- Kubernetes namespace rank sharing: dropped; an application on a Kubernetes cluster is ranked on its own and arrives pending.
- CHK's policy to a check source: CHK states the projection STA and the code send.
- A ranked machine that has never reported: its reachability check is not graded, and a failure already open is closed (code changed).
- The admin device role: DTR owns the rule that it is admitted wherever a role is, except on the relay connection; RST corrected.
- Tailnet attachment on a machine revokes the machine's previous device, as enrolment does (code changed).
- DPK covers only credentials at a role the administrator chooses; K8S states that re-issuing a relay credential, for a draft or a registered Kubernetes cluster, deactivates its keys.
- SELF keeps the rules every self-alert shares; each owning spec states its own condition, grading and recovery.
- Specified and unbuilt (audit archive; relay sleep and wake, version naming, harvest ingest and the relay version self-alert): taken out of the specs and carried on cards B5, R7, S7, N1 and P1. Félix chose this over keeping them specified.
- VUL's Windows package source: left as it is. Linux is not built either; naming OS package sources keeps the feature from being read as dependency-only. Rewriting it to "OS packages", with the code generalised, is open.
- The queued one-off restore: dropped from the spec, its storage removed (code changed).
- Upgrade plan reads: open to every operator (code changed).
- Several `tamanu-central` at one rank: APP follows the code (lowest identifier, falling back to a pending one for the headline).
- STA's headings: "Unified pushes" and "Application pushes", the term "Application push".
- The `/restore-*` endpoints belong to the backup API.
- DID retitled "Device self-query".
- Device handlers and the enrolment endpoints: specified in DTR from the code.

### Suspected code bugs (to fix, one commit each)

- Billing labels: a machine's effective tags carry no derived labels (`public-server/src/tags.rs`); the application and machine pages each ignore a different layer.
- A tailnet attachment binds a device of any role to a machine, and a bound device's role can be changed (`fns/machines.rs` `resolve_tailnet_device`, `fns/devices.rs` `update_role`).
- A memory entry's check link compares the bare check name (`database/src/memory.rs`).
- `AnyNote::find` probes two tables with one id (`canopy-mcp/src/notes.rs`).
- A DNS name's holder is named by its identifier (`database/src/dns_names.rs` `held_elsewhere`).
- Publishing address records replaces the whole record set at the name (`jobs/src/domains.rs`).
- Two certificate alert queries skip filters: `lapsing_under_pause`, `stuck_first_issuances` (`database/src/application_certificates.rs`).
- Creating an external backup configuration never probes the bucket (`fns/backups.rs` `create`).
- Decommissioning skips deleting the passphrase when no secret store is configured (`fns/backups.rs`).
- A restore-verification instance is graded for an intent without `check` (`database/src/restore.rs`).
- A migration-test entry is dispatched with no snapshot (`public-server/src/restore.rs`).
- The device API's document omits responses the handlers return (503 on backup credentials and target, 400 on name registration, 202 on certificate requests) and marks a report's optional `detail` required.
- An artifact read scopes by the raw machine rank (`public-server/src/artifacts.rs`).
- Stale comments: PGRO replica types and intent, `restore_replicas.rs` gaps, `kubernetes_clusters.rs` relay device removal, `commons-types/src/safety.rs` danger gating, device "identity" wording in code comments.
- The Slack delivery-failure self-alert's documentation says it recovers on a later delivery, but nothing recovers it; INC says it stays until an operator resolves it (`database/src/self_alerts.rs` `SLACK_DELIVERY_FAILURE_DOC`).
- A device merge and a role change can leave a device of a role other than machine bound to a machine, which FLT forbids and DTR now refuses (`database/src/devices.rs` `merge_into`, `trust`).
