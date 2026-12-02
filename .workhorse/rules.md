# Spec and plan rules

Specs live in `.workhorse/specs/<area>/<name>.md`, the area naming the subject the spec covers; plans live in `.workhorse/plans/`.

For the fold/create/split decision and when a change warrants a spec update, follow `.agents/docs/spec-format.md` and the Workhorse skills.
This file records the house conventions that sit on top of that, and wins wherever the two disagree.

A spec is the durable description of **what** the system requires.
It is read by someone deciding whether the implementation is correct, or re-implementing the feature from scratch, not as a narrative of how the code works or how it came to be.

## House style

Specs are written in the standards voice, with requirement keywords as defined in BCP 14 and stated once in `.workhorse/specs/overview.md`.
This replaces the plain-bullet, keyword-free criteria shown in `spec-format.md`.

- Markdown prose, each sentence on its own line, no hard wrapping; related sentences form a paragraph.
- One requirement per sentence, with a named actor: "Canopy MUST …", "An agent SHOULD …".
- MUST for data-model invariants, access and security, audit, alert grading and escalation, the public API contract, product commitments, and information an operator needs in order to act; SHOULD for page layout, ordering and grouping; MAY for options.
- Write a prohibition as MUST NOT or SHOULD NOT, not as a positive keyword with a negated object ("MUST NOT page", not "MUST page nobody").
- Under the H1, one sentence on what the requirements apply to.
- Headings are noun phrases, never questions. A heading is also the anchor code cites, so reword one only with its citations.
- Field and message shapes go in tables, followed by the sentences the table cannot carry.
- Non-normative material goes in `> [!NOTE]` blocks, which never contain a requirement keyword. A note survives only where cutting it would let someone build a plausible incompatible or unsafe variant.
- Terms used across specs are defined in the root spec's `## Terminology`; terms one spec owns are defined in its own `## Terminology`; terms from an external standard go in a `## Borrowed terms` table.
- No em-dashes, and no "what" standing in for a noun: name the thing.
- Australian/NZ English.

## Ids and cross-references

A spec's frontmatter `id` is 2 to 6 uppercase letters and digits.
The specs of one folder may share a family prefix (`ANS`, `ANSIMP`, `ANSRUN`, `ANSVAR`).

Specs reference each other with a markdown link under the target's id, `[GRP](../servers/groups.md)`, deep-linking a heading anchor where one section is meant.
A cross-reference names the subject of its target and does not restate it.
Code cites the spec it implements with an inline `// spec: ID` or `// spec: ID#section-slug` comment.
CI fails on a link or anchor that resolves to nothing, and on a code citation naming no spec or no heading.

## What, not how

- Describe **what** the system requires, not **how** the code achieves it.
  Keep out of spec text: tool and command names, crate and library names, syscall names, internal API details, data-structure choices, and environment variable names used only by the implementation.
- Acceptable, because external actors or other components depend on them: interface contracts such as config file paths and formats, on-disk and on-the-wire shapes, endpoint shapes, stable names stored or read outside Canopy, credential scopes.
- The test: would someone re-implementing the feature from scratch be constrained to the same choice?
  If not, it is an implementation detail and does not belong in the spec.
  Wherever a contract exists, the spec carries enough for someone to write a compatible implementation from scratch.

## Present, not past

- State what the system does, not how it got there.
  No "this supersedes X", "formerly Y", "transitionally", changelog entries, or migration narration.
- When something is removed or replaced, edit the spec to describe the new reality and delete the old text.
  Version control is the record of change; the spec is the record of the present.

## Own behaviour, not a dependency's internals

- Describe the system's own behaviour and contracts, not a dependency's decision logic or version-specific quirks beyond the minimum needed to justify a requirement.
- No plan scaffolding in spec prose: no "Strategy A/B", "Phase N", or card tags.
- No motivation for why a feature exists, and no sections introducing or indexing the spec.

## Check the thing being replaced

- A spec that replaces an existing artefact (an inventory file, a config, a hand-kept list) is written against that artefact's actual contents, read first.
  Any claim about what the artefact holds ("carries no secret", "is only these fields", "nothing depends on it") is checked against every instance of it, not the one that was open.
- Secrets specifically: grep the artefact for credentials, tokens, salts, and keys before asserting that what replaces it needs none.
  A single file carrying one is the whole design, and finding it in review costs the design, not a sentence.

## Plans

Plans in `.workhorse/plans/` are working documents, not specs: use `- [ ]` checkboxes there to track build steps, and tick them off (`- [x]`) as they complete.
