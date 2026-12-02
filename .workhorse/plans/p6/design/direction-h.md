# Direction H: principals and roles

A principal holds any number of credentials, roles carry permissions and members, and Suspend is the cut-off. Files: `.workhorse/design/mockups/p6/h-*.html`, built by `build/build_h.py`, rendered in `shots/r4/`.

## Hard cases, by file

| File | Shows |
|---|---|
| `h-principals` | 1 (admins held through tailnet grant `admin`), 2 (an unknown tailnet node, refused), 3 (over twenty rows), 5 (a revoked token, a suspended admin), 7 (six fleet machines surfaced above the fleet row; `everyone`-only people held back the same way) |
| `h-principal` | 5 (a revoked enrolled key beside the live claim), 6 (`releaser` scoped to `bestool`), 8 (GitHub Actions claim) |
| `h-suspend` | 9 |
| `h-roles` | 3, 5 (`deploy-automation` suspended), 7 (`fleet-machine` with its count and Show) |
| `h-role` | 6 (`restore-consumer`, scoped to `backup-sts` identity tokens) |
| `h-query-permissions` | 1, 7 (harbour's 38 fleet machines as a count), 9 (the suspended admin struck through), 10 |
| `h-token-minted` | 4 |
| `h-grants`, `h-grant-edit` | 1, from the grant's side: each grant's name, condition and roles |
| `h-self-confirm` | 11 (rahul.verma removes `admin` from grant `admin`, his only source of it; the list leaves out what `everyone` still gives) |

## Restore operators

Every restore operator node carries one tag, so `restore-operators` is one Service principal with one Tailnet tag credential and the role `restore-consumer`. Audit names the node; one Suspend cuts every node off.

## Departures from the brief

- Conditions: `oncall` is `roles` contains `"triage"`, `harbour-maintenance` is `team` = `"harbour"`, the rest `<name>` = `true`. `incident-watch` is turned off, on `autogroup:member`; `ops-desk` = `true` is uncovered. Neither gives roles, so people they alone reach sit in the held-back 28.
- Grant rows show sources unresolved; the principals count says who holds roles through each.
- `ci-deploy-runner` holds only the suspended `deploy-automation`, so its status reads "role suspended".

## Unsure

- Whether a turned-off grant keeps its last-used date. It keeps it here.
- Whether `fleet-machine` belongs in a Query permissions answer for consuming restores. Its count holding none may read as noise.
