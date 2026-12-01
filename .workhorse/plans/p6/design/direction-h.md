# Direction H: principals and roles

A principal holds any number of credentials, roles carry permissions and members, and Suspend is the cut-off. Nine files are in `.workhorse/design/mockups/p6/h-*.html`, built by `build/build_h.py`, with renders in `shots/r4/`.

## Hard cases, by file

| File | Shows |
|---|---|
| `h-principals` | 1 (admins held by Tailnet policy), 2 (an unknown tailnet node, refused), 3 (over twenty rows), 5 (a revoked token, a suspended admin), 7 (six fleet machines surfaced above the fleet row; people holding only `everyone` held back the same way) |
| `h-principal` | 5 (a revoked enrolled key beside the live claim), 6 (`releaser` scoped to `bestool`), 8 (GitHub Actions claim) |
| `h-suspend` | 9 |
| `h-roles` | 3, 5 (`deploy-automation` suspended), 7 (`fleet-machine` with its count and Show) |
| `h-role` | 6 (`restore-consumer`, scoped to `backup-sts` identity tokens) |
| `h-query-permissions` | 1, 7 (harbour's 38 fleet machines as a count), 9 (the suspended admin struck through), 10 |
| `h-token-minted` | 4 |
| `h-matches-a`, `h-matches-b` | 1, as the two places a policy role could come from |

## Restore operators

Every restore operator node carries one tag, so `restore-operators` is one Service principal with one Tailnet tag credential and the role `restore-consumer`. The audit record names the node. One Suspend cuts every node off.

## Departures from the brief

- Option a's custom matches all mint a principal per login. The "One principal" outcome shows in the open add form, so no row invents a principal the other files lack.
- `ci-deploy-runner` holds only the suspended `deploy-automation`, so its status reads "role suspended" rather than staying empty.

## Unsure

- Option b lists each group's logins, which needs the policy's groups resolved; autogroups would not resolve.
- In option a, whether a turned-off match keeps its last-matched date or clears it. It keeps it here.
- Whether `fleet-machine` belongs in a Query permissions answer for consuming restores. It shows as a non-matching count, which may read as noise.
