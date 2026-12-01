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

- [ ] Settle the forks below
- [ ] Rewrite `.workhorse/rules.md` to the seedling shape
- [ ] Add the root spec: notation, external documents, terminology
- [ ] Add CI: offline link and anchor check over specs, and a code citation check; fix the six broken citations
- [ ] Pilot one spec and iterate on the voice until signed off; record each convention below
- [ ] Terminology sweep across all specs
- [ ] Id and heading renames as one sweep across specs, code citations, AGENTS.md files
- [ ] Voice rewrite, one spec per commit
- [ ] Final check per the spec voice checklist; report gaps resolved and open

## Decisions

1. Root spec at `.workhorse/specs/overview.md`, id `CNP`: notation, external documents, terminology.
2. MUST for data-model invariants, access and security, audit, alert grading and escalation, the public API contract, and information an operator needs in order to act; SHOULD for page layout, ordering and grouping; MAY for options.
3. Family prefixes stay (bliti's `provisioning/` precedent); `INV` becomes `ANS`. No hyphens in ids.
4. "Machine", never "box"; "operator" is a person and the restore operator is PGRO. "Device" against machine, and agent against reporter against source, come back after the pilot.
5. The public (device) API's request and response shapes go in tables in the specs; the private API is described by behaviour.
6. Folder overviews only where the rewrite finds a claim no sibling owns.
7. Where spec and code disagree and the code decided, the spec follows the code; plain bugs are fixed on this card, one commit each; questions of intent go to the user.
8. Pilot: "Machines, applications, and identities" (FLT).
9. Areas are reorganised by subject, as one sweep with the id renames; a family moved into a folder of its own takes a shared prefix, proposed with the layout.

## Conventions settled

- Ids may carry a family prefix shared by the specs of one folder (`ANS`, `ANSIMP`, `ANSRUN`, `ANSVAR`), letters and digits only.
- "Machine", never "box".
- "Operator" means a person. The restore operator is named PGRO in prose, in specs and in `crates/pgro/AGENTS.md`; the crate, binary and paths keep `pgro`, being identifiers.

## Gaps

(Running list as the rewrite exposes them.)
