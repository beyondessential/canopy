# Design loop — P6, auth control plane

Rigour: Standard. Round cap 6. Stop rule: two clean rounds, the second by fresh eyes, no criticals and few suggestions.

## Where the run is

Step 2, direction H. Design loop 4 rebuilt H for principals, roles and tailnet grants, and its round 1 of fresh eyes is fixed, including where scope lives (on a role's rows only). Round 1 was not clean, so round 2 runs next. The card has no specs and no build, so Step 3 waits on an implementation.

## Step 0 — does the card need design

Yes. The card's third goal is a control plane over human and machine identity with least-privilege permissions, and its first is choosing at runtime which tagged devices may call which parts of the Canopy API. Neither has a pattern in the app: Settings › Access is five separate pages (Admins, MCP access, Certificate authority, Identity provider, Audit log), each covering one credential kind, and none of them grants a scoped permission to a principal. A new surface, a new layout and controls with no precedent — design.

## The method as run here

The Workhorse version in this repo ships `card-context`, `spec-format`, `test-quality` and `working-doc-format` under `.agents/docs/`, but not the `design-judgement`, `running-loops` or `browser-rig` documents the skill cites. The method is therefore taken from the skill body itself, and the rig built from what the repo has.

## The rig

The Playwright e2e fixture is the rig: it spawns a private-server and Vite pair against a throwaway Postgres, so a capture needs no running dev server. The capture harness lives at `capture/` beside this log rather than in `private-web/e2e/`, so it is never mistaken for a test, and writes to `shots/current/`.

    cd private-web && env -u PORT npx playwright test \
      --config ../.workhorse/plans/p6/design/capture/playwright.config.ts

`env -u PORT` is required under a Workhorse local agent: the fixture's clap parsing conflicts with an inherited `PORT`.

## Step 1 — references

The app's own shipped surfaces are the consistency reference, captured in `shots/current/`: the five Access pages, restore consumers, the device listing, search and detail. There is no `.workhorse/design/` in this repository, so there is no design system document or snapshot to start from; the MUI composition in `private-web/src/routes/` is the baseline.

The user named the references (2026-11-10), for their models rather than their screens unless noted:

- Tailscale's grants, as a data model. Its UI is not the reference.
- Tamanu's permission system: verb on noun with an optional object id, attached to roles, allow-only, edited as a matrix.
- Firewall rule tables, for expressiveness that stays human-parseable. iptables syntax is the cautionary tale.
- Tailscale's and crates.io's trust credentials UIs. These are UI references as well as model references.
- AWS IAM for the API and model. Its UI is the cautionary tale.

They are written into `direction-brief.md`, with what each is taken for.

## Step 2 — three directions

### Scope decided by the user

Design for the full unified control plane (rung 3), then judge what is realistic and useful from there. The first round's spread across the scope ladder is withdrawn. Of the old directions:

- A's rung-1 rule table is in git history only.
- B left nothing.
- C's partial principals screen is handed to its successor.

### Fleet noise decided by the user

Default views and filters leave out the authentication of fleet machines, which are the boxes enrolled in groups. That traffic would drown everything else. It stays fully in the model, appears in any "who can do this" answer, and is one step away as a count or a filter. A fleet machine behaving unlike the fleet still surfaces by default. This is written into the brief as a rule binding every direction.

### The round as re-run

Three structurally different shapes of the same rung-3 control plane, each organised around a different primary entity:

- **P, principals first.** One list of every principal, and a detail page with its credentials and effective permissions. The model comes from IAM, the credential shapes from trust credentials.
- **G, grants first.** One ordered table of grants, each readable as a sentence, with hit counts and last match. The model comes from Tailscale grants and firewall tables, the evaluation from IAM. Principals are secondary.
- **R, roles first.** Named roles as bundles of verb-on-noun permissions, edited as a matrix. Principals are members of roles, or are trusted into them by class. The model comes from Tamanu and IAM assumption. The fleet is one built-in role, collapsed.

There are ten hard cases. The first six are carried over:

1. A policy-granted admin Canopy cannot edit.
2. A principal with no permissions.
3. A list long enough to test density.
4. A secret shown once.
5. Something revoked beside live entries.
6. A scoped permission.

The four new ones:

7. The fleet held back, with its drill-down.
8. A trust credential for a releaser.
9. Taking access away in a hurry, by deny or otherwise.
10. A "who can do this" answer that names each principal and its source.

## In flight

All three directions were built, five mockups each with a write-up and renders. All of it has since been removed and is in git history only. None of the three agents could view images, so each checked its own work by DOM geometry only.

The fresh-eyes critic could not run: every spawn (Opus, Opus inherited, Fable) failed at start with "prompt too long", even with downscaled renders, so the cause is the subagent's starting context in this session, not the images. The user accepted the main session's read as round 1's critique (2026-11-11).

The brief is wrong about the chrome: at 1440px the app has a permanent left sidebar with the safety-mode band at its foot, not a top bar. G and R followed the React source. The brief should say so before any later round.

## Round 2 — the hybrid

Direction H, seven mockups in `h-*.html`, built by the main session with `build/build_h.py` after the build agent again failed to start. Write-up in `direction-h.md`, renders in `shots/r2/`.

The main session's critique found 2 criticals, 7 suggestions and 4 nits, filed on the card:

- Credential names drifted between screens ("Client certificate", "enrolled key", "Tailnet tag"). Now "Enrolled key" throughout, with the tag as the key's qualifier; only the refused unknown caller reads "Tailnet node".
- The Suspend dialog listed fewer permissions than the roles grant. It now lists all of them.
- Principal kinds that echoed role names (Releaser, Restore consumer, Relay) are now CI workflow and Service.
- Rows needing attention sort first, the new principal appears behind the minted-token dialog, both principal pages share one Credentials table, scope chips omit "all groups" everywhere, and the data mismatches (a nine-machine "exception", a suspended role with an unlisted member, the releaser's read scope) are reconciled.

Twelve fixed in one pass. The Restore consumers sidebar entry was skipped: it is the operational roster of registered intents, and how it points at the restore-consumer role is for the specs.

Round 2 is not clean, so it does not count towards the stop rule.

## Round 3 — fresh eyes

Five critics, none of which had seen the conversation, ran in parallel: four took one or two screens each with the renders in `shots/r3/`, and one took all seven as text to check that the screens describe one world. They started, where round 1's could not, because each was handed text extracts of the mockups rather than the CSS-heavy HTML.

They found 6 criticals, 16 suggestions and 6 nits, filed on the card with the trust decision below as 28 issues, plus one reopened from round 2:

- Suspended state does not show: the strike applies only to a chip's scope, so `admin` and `deploy-automation` look live. And suspending `deploy-automation` cuts nothing, since its only member holds `admin` directly.
- About twenty role members appear on no principal screen, while the fleet row claims the rest hold only `fleet-machine`.
- Role summaries use verbs, nouns and scopes the matrix cannot express (triage, identity tokens, status; software, cluster, application).
- A role held through a trust offers removal on the principal page, and who-can gives no reason for a suspension.
- The rest is drift: Last matched holding refusals and suspensions, column names, the fleet row reading three ways, sort order, members counting, the token form, date formats.

The critics' view on the open questions: nothing drawn needs two scopes on one noun, since a second role covers it as `operator` and `maintenance-planner` already do; and no one objected to a suspended policy admin reading Suspended first.

Round 3 is not clean, so it does not count towards the stop rule.

## Design loop 4, round 1 — fresh eyes on the rebuild

Five critics, as in round 3, against `shots/r4/` and text extracts. Filed as 32 issues: 1 critical, 15 suggestions, 10 nits fixed or left open, and 6 skipped as wrong.

- Critical: the unauthorised kiosk was a caller the model had no place for. It is now a pending enrolled machine holding no role, its requests refused.
- The world drifted: role end dates counted from the real date rather than the mockups' 11 Nov 2026, and several last-matched times were newer than any holder's.
- Principals list: held roles now each say which grant gives them or when they end; the add form sits below the list, empty; the fleet is counted once and its warning machine sorts with the warnings.
- Grants: a contains example among uncovered values, keys Canopy reads for itself (`home`) kept out of them, Delete beside Suspend, and a suspended grant says how many it would reach if resumed.
- Roles: seeded holdings read as direct, the matrix can write Tamanu sign-in, and the self-reduction check is titled by what is lost.
- Skipped as wrong: findings that read today as 2 Dec, two that would revert round 3 fixes, a placement already decided, and a caret already present.
- Where scope lives went to the user, who put it on a role's rows only (see the taste ledger); the grant modal lost its Scope field.

Round 1 is not clean and does not count towards the stop rule.

## Next

- What follows from trusts moving onto principals (see the taste ledger):
  - A tailnet tag credential makes every node carrying the tag that one principal, with the node named in the audit record. Canopy makes no principal per node.
  - Every enrolled machine is its own principal and holds `fleet-machine` by default. That's a default role, not a trust.
  - A tailnet-policy admin is a person principal holding `admin` through the tailnet policy, a role source Canopy cannot edit, not a trust.
  - A trust by tailnet group has nowhere to live and drops out, and with it the question of whether Canopy can resolve groups.
  - A caller whose credentials match two principals is refused, and the refusal names both. A node doing two jobs gets one tag, and that tag's principal holds both roles (user decision, 2026-12-02).
  - Main's access levels become three built-in roles: `admin`, `pm` and an everyone role every person principal holds by default, as `fleet-machine` is for machines. A level's list becomes direct membership. Its `bes.au/cap/canopy` grant becomes the tailnet policy as a role source.
  - A tailnet capability grant is matched by shape, as a GitHub claim is: a value under a capability, with the grant's destination. Canopy matches a caller to a principal or mints one, so making a new grant count needs no code. The `admin` and `pm` keys become two shipped matches, so the policy already written keeps working (user decision, 2026-12-02). Settled 2026-12-02 as option a's model under option b's table: see the taste ledger.
  - A tailnet login is a person principal Canopy makes just in time: on first request, or when the policy names it. Those holding only the everyone role are held back like the fleet (user decision, 2026-12-02).
- Rebuild H for that model in `build/build_h.py`: roles lose their Trusts section, a principal's Credentials table adds and edits every kind, and who-can, renamed Query permissions, names a principal's credential rather than a role's trust. Re-render into `shots/r4/`.
- Round 4: fresh eyes on the rebuilt set, run as round 3 was. The three issues the round 3 fix pass filed are judged against the rebuild.
- Then the open questions below, what to build first, and specs.

## Open questions

- Carried from `direction-h.md`: whether a suspended policy admin reads Suspended or Policy first; whether list rows say what last matched; how a role says Read everywhere and Consume in its own group on the same noun.

- What is realistic to build. This is judged after the direction is refined, not before.

## Taste ledger

| Call | Reason | Before / after | Verdict |
|---|---|---|---|
| Withdraw the scope-ladder spread (A rung 1, B rung 2, C rung 3) | The user fixed scope at rung 3, so the spread no longer answers a live question | `superseded/a-*.html` / `p-`, `g-`, `r-` | Withdrawn by user decision |
| Organise the three directions by primary entity (principal, grant, role) | Each reference implies a different home entity, and that choice drives every screen | n/a | Adopted for round 1 |
| Fleet machines out of default views, one step away | User decision: they would add most of the noise | n/a | Binding on all directions |
| Take P and R forward as a hybrid: principals list as home, roles as the permission unit, borrowing G's last-matched column and checker | P is strongest at "what can this principal do" and at replacing the five Access pages; R keeps permissions auditable as a few named shapes; G's table drifts towards precedence puzzles ("overrides g16") | `p-*`, `r-*`, `g-*` / round 2 | User decision, 2026-11-11 |
| Suspend, not an explicit deny | Allow-only keeps "who can" a lookup with no precedence to show | G's deny rows / Suspend on principal or role | User decision, 2026-11-11 |
| A Canopy Suspend overrides a tailnet-policy admin | An emergency cut-off must not wait on a policy-file edit | P and R as drawn | User decision, 2026-11-11 |
| restore-consumer and backup-verifier are trusted by tailnet tag | Restore operators are tailnet nodes with no key of their own; round 2's "Enrolled key throughout" had overreached onto them | Enrolled key tagged `tag:restore-consumer` / Tailnet tag trust | User decision, 2026-11-11 |
| A fourth scope: one named record of the noun | Tamanu's optional object id; keeps the releaser to publishing one piece of software, and makes a cluster or an application a scope | All groups, own group, a named group or environment / plus a named record | User decision, 2026-11-11 |
| A role holds permissions and members only; every trust is a credential on one principal | Trusts on both roles and principals gave two places a caller's access comes from, and made Suspend on a principal miss whatever a role's trust let in. AWS role assumption and Tailscale's ephemeral nodes solve problems Canopy does not have | Trusts section on the role, "matched through the role" on the principal / credentials on the principal only | User decision, 2026-12-02 |
| Who can is titled Query permissions | "Who can" reads well as the question's prompt but not as a page name or sidebar entry | Who can / Query permissions | User decision, 2026-12-02 |
| Tailnet grants: Canopy holds what each key means, shown as a clear table | The user liked a's model (Canopy names the roles and scopes; the policy carries a key) and b's read-only table. The capability and destination are fixed, a grant always acts on the caller's own principal, and a credential matches a principal while a grant provisions one | `h-matches-a`, `h-matches-b` / `h-grants`, `h-grant-edit` | User decision, 2026-12-02 |
| Nothing about permissions is hardcoded | The point of the card is to stop hardcoding permissions: shipped roles and grants are seeded defaults, editable like any other, and the roles new people and machines receive are a setting. The one guard is refusing a change that leaves no live principal able to edit roles and principals | "built-in" roles and grants / seeded, editable | User decision, 2026-12-02 |
| Nobody drops their own access by accident | Generic, not per role: any change that would shrink the acting person's own effective permissions shows what they would lose and asks them to confirm. The lockout refusal stays for the case where no live principal could edit access at all | n/a / confirm on self-reduction | User decision, 2026-12-02 |
| A tailnet grant has a condition on the capability value, not a bare key | A key alone hid that main requires it set true, and read as if presence were enough. One condition per grant: equals, or contains for a list; more can be added when a policy needs them | key `oncall` / `oncall` = `true`, `roles` contains `triage` | User decision, 2026-12-02 |
| No exceptions: a directly held role can carry an end date and a reason | A one-member role collapsed under Exceptions was a second way to express "this principal holds this, for a while", and the row read as noise. The end date and reason sit on the holding; the role is listed like any other, and a holding about to end shows as state on the principal | one-member exception roles under an Exceptions row / "until" on a direct holding | User decision, 2026-12-02 |
| Scope lives only on a role's rows | A grant setting its own scope on a role that already carries scopes left undefined which wins, and a direct holding had none. A grant or a holding gives a role whole; a different scope is a different role, as `operator` and `maintenance-planner` already are | per-grant Scope field / role chips only | User decision, 2026-12-02 |

## Differences from the reference

_None recorded yet. The app's own surfaces are the reference and the directions are briefed to match them._

## Feature backlog set aside by the loop

_Empty._
