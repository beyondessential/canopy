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

## Open decisions

1. Root spec id and whether canopy wants the root at `.workhorse/specs/overview.md`.
2. Keyword calibration for a product with one implementation: which UI and presentation requirements are MUST.
3. ~~Id renames~~ Settled: family prefixes stay (bliti's `provisioning/` precedent: `PBL`, `PWEB`, `PCON`); `INV` becomes `ANS` to join its family and drop "inventory". No hyphens in ids.
4. Terminology: settled for "box" (cut; say machine) and "operator" (always a person; the restore operator is PGRO, capitalised). Still to bring after the pilot: "device" against machine, agent against reporter against source.
5. Public API shapes: tables in specs, or the OpenAPI document cited as the shape contract.
6. Folder overviews: `monitoring/` (6 specs) and `private-server/` (17) have none; `servers/overview.md` is a spec about the fleet model, not an overview.
7. Full-review findings where spec and code disagree: resolve against code, or file.
8. Pilot spec.
9. Areas named after servers (`public-server/`, `private-server/`, `jobs/`) split one subject across folders (backup lives in three); reorganise by subject or keep.

## Conventions settled

- Ids may carry a family prefix shared by the specs of one folder (`ANS`, `ANSIMP`, `ANSRUN`, `ANSVAR`), letters and digits only.
- "Machine", never "box".
- "Operator" means a person. The restore operator is named PGRO in prose, in specs and in `crates/pgro/AGENTS.md`; the crate, binary and paths keep `pgro`, being identifiers.

## Gaps

(Running list as the rewrite exposes them.)
