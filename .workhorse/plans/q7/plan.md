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
