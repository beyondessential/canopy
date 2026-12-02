# Round 5 critique A: Principals list and principal page

Screens: `shots/r5/h-principals.png` (source `h-principals.html`) and `shots/r5/h-principal.png` (source `h-principal.html`).
References: `shots/current/permissions.png`, `devices-all.png` and `device-detail.png` at 1440 wide, plus `design-system.md`.
The mockup world's today is 11 November 2026.

## Findings

### 1. Major · Principals list: rows grow to three and four lines because the roles cell repeats itself

The roles cell holds the chips and then one caption per non-plain holding: "triage through tailnet grant oncall", "maintenance-planner through tailnet grant harbour-maintenance", "restore-drill until 25 Nov 2026", "admin through tailnet grant admin".
The lock icon already says "through a tailnet grant", and the role name is already on the chip beside it, so each caption restates two of its three facts.
The jonas.keller row also states the 25 Nov end twice: once in the roles caption and again as the status chip with "restore-drill" under it.
The result is a list whose row height swings from one line (relay-syd-1) to four (aroha.ngata), which breaks the dense scanning rhythm of `devices-all` and `permissions`, and pushes the page to 2,100px for 25 rows.
Instead: cut each grant caption to the grant name alone ("via oncall", "via harbour-maintenance"), one line per row at most, joined if there are two ("via oncall, harbour-maintenance").
Drop the "until" caption wherever the status column already carries the end; keep it only on rows whose end is not the reason for their status (backup-runner-syd).

### 2. Major · Principal page: the three tables do not share column edges, so the page reads as three cards

Credentials, Roles and Effective permissions each sit in their own outlined Paper with their own column widths.
"Last matched" appears in all three, but at three different x positions: 200px in from the right in Credentials (the actions column follows it), 60px in from the right in Roles (the remove icon follows it), and flush right in Effective permissions.
"2 hours ago" therefore zig-zags down the page, and the eye cannot read a column straight down to answer "when did any of this last get used".
Instead: give the three tables a common right-hand grid: Last matched at the same width and the same right edge in all three, with actions in a fixed trailing column of one width (or none) in every table.
With the same first-column width across the three (210 / 280 / flex today), the sections stack as one document under one header.

### 3. Moderate · Principals list: the Status header is right-aligned over left-aligned values

`th.r` right-aligns "Status", but the data cells carry no `r` class, so every chip and caption starts at the column's left edge, about 150px left of its own header.
Only the two held rows set `td.r`, and those cells are empty.
Instead: left-align the header to match its values (the house default for text columns), or right-align every cell; left is better, since the captions under the chips are prose.

### 4. Moderate · Both screens: dates mix relative and absolute forms, and the relative form is not the house one

The Last matched column on the list reads "3 minutes ago", "yesterday", "3 days ago", then "2 Nov 2026", "1 Aug 2026", "11 Oct 2026", "6 Oct 2026".
The status column has "expires in 9 days" beside "role ends 25 Nov 2026" for the same kind of fact (a deadline two weeks out).
The principal page has "2 hours ago" beside "Since 12 Mar 2026", "Added 12 Mar 2026" and "30 Sep 2026".
`design-system.md` (Time) says relative and compact, "5m ago", "in 2h", through `TimeAgo`, with the absolute time in a tooltip.
Instead: render every time through the one relative form ("3m ago", "9d ago", "in 14d", "8mo ago") with the absolute date on hover, so the column can be scanned by length; "role ends in 14d" then sorts beside "token expires in 9d".

### 5. Moderate · Principals list: below the attention rows the order has no rule a reader can see

The attention rows lead, as the brief asks.
After them the order is mei.tanaka, rahul.verma, sofia.alvarez, priya.nair, hana.sato, aroha.ngata, lena.okafor, incident-triage-bot, release-publisher, restore-operators, backup-verify-syd, relay-syd-1: grouped loosely by kind, but neither alphabetical nor by last matched within a kind.
No column header shows a sort direction or looks sortable.
Instead: sort the rest by kind then name (people, agents, workflows, services), state it with a sort indicator on the Principal header, and make the other headers sortable in the shipped table style.

### 6. Moderate · Principals list: the `everyone` chip on every person row is noise

Nine person rows carry an `everyone` chip, and the held row says the 28 others hold "only everyone", so every person visibly holds it.
A chip that is on every row of a kind tells the reader nothing and pushes the meaningful role (admin, pm, triage) one chip to the right.
Instead: omit `everyone` from a person's roles cell and let "Person" imply it; show it only where it is struck through (tomas.wiremu, suspended) or where it is the only role.
The principal page keeps listing it in Roles, where it is the record.

### 7. Moderate · Principals list: ci-deploy-runner is not dimmed though it can do nothing

tomas.wiremu (suspended) and vuln-review-2025 (token revoked) carry `tr.off` and render in secondary text.
ci-deploy-runner's only role is suspended, so it is equally unable to act, but its row stays at full contrast and reads as live.
Instead: dim any row whose principal holds no live role or no live credential, so the dimmed block below the warnings is exactly "cannot act right now".

### 8. Moderate · Principal page: Effective permissions repeats one chip four times and hides the scope

Every row's Role cell holds the same `releaser bestool` chip, so the column carries one fact four times.
Meanwhile the permission text ("Publish versions", "Read artifacts") says nothing about bestool: the scope lives only in the grey secondary text of the repeated chip, so at a glance the principal appears able to publish any version.
That is the one question this table exists to answer.
Instead: put the scope in the permission line ("Publish versions of bestool"), and drop the Role column when every permission comes from one role, or group the rows under a role subheading when there are several.
Order the rows by noun then verb (Artifacts: read, publish; Versions: read, publish) to match the role editor's matrix.

### 9. Moderate · Principal page: the header departs from the house detail header

The header is a back crumb ("← Principals") on its own line, then the title in monospace at a custom 1.75rem, then the kind chip after the title, then a text "Suspend" button at the far right.
`design-system.md` (Detail page) gives chips first, then the h4 title as a trail ("Principals · release-publisher", ancestors muted, joined by ` · `), then a wrapping row of `ActionButton`s below, icon-only until hovered.
`device-detail.png` follows that pattern; h-role uses the same crumb shape as this page, so the drift is shared.
Instead: chip `CI workflow` first, trail `Principals · release-publisher` at the h4 size (monospace only on the name segment), and Suspend as an `ActionButton` in the row beneath.

### 10. Moderate · Principal page: removing access has two treatments

A credential is removed with an outlined red "Revoke" text button; a role is removed with a bare grey icon button with no label.
Both end a way for this principal to act, and the stronger one (losing a role) is the quieter control.
Instead: use one treatment for both: the outlined small text button, labelled "Revoke" on credentials and "Remove" on roles (or an icon `ActionButton` for both, with the label on hover).

### 11. Moderate · Principals list: the primary action is below the fold

"Add principal" is the page's one contained button and sits in an inline form under the 25-row table, at about y=2,050 on a 1,440-wide screen.
On load the operator sees no way to add a principal; the header holds only "Query permissions".
`permissions.png` puts its add row under a short list, where it is visible; here the list is long by design.
Instead: put the add form directly under the filter row, above the table, or move "Add principal" into the header beside "Query permissions" and open the form in a dialog.

### 12. Minor · Principals list: held rows offer the same action twice and word their counts differently

Each held row has "28 people" as a link and a "Show 28" button under it, which do the same thing.
The two rows also read differently: "28 people / holding only everyone" against "406 fleet machines / in 14 groups", and it is not clear whether the 406 includes the four fleet machines shown above it.
Instead: keep only the button (or only the link); word both as "{n} more {kind} holding only {role}", and say "more" so the count plainly excludes the rows already shown.

### 13. Minor · Principals list: the filter selects read "All kinds" and "All"

Instead: "All kinds" and "All statuses", or "All" in both.

### 14. Minor · Principals list: "expires in 9 days" does not say what expires

Its neighbour says "token revoked", and the principal page talks in credentials.
Instead: "token expires in 9d", so the status names the credential the way "token revoked" does.

### 15. Minor · Principal page: the facts row repeats the first table

"Authenticates by: GitHub Actions claim" is the first row of Credentials directly below it, and "Last matched: 2 hours ago, publish version 3.4.1" repeats the Last matched cells.
Instead: keep "Added" (relative, with mei.tanaka) and "Last matched" with its action, and drop "Authenticates by"; the Credentials table answers it a few pixels lower and also shows the revoked key.

### 16. Minor · Principal page: the revoked credential's status sits in the actions column

The live claim's fourth cell holds Edit and Revoke; the revoked key's fourth cell holds a "revoked" chip and "by mei.tanaka, 1 Oct 2026".
A header-less column that holds buttons on one row and a state on the next is hard to read down.
Instead: show the revoked state in the Credential cell (chip after "Enrolled key", caption beneath), and leave the actions cell empty on that row.

### 17. Minor · Principal page: the "issuer" claim is the same for every GitHub Actions claim

`token.actions.githubusercontent.com` is the GitHub Actions issuer; it takes the widest line in the claim list and says nothing that "GitHub Actions claim" has not.
Instead: hide it unless it differs from the default (GitHub Enterprise), and lead with repository, workflow and environment.

### 18. Minor · Principal page: the Roles table's "Held" column reads oddly

"Held: Direct" makes the header a verb and the value an adverb.
Instead: head the column "Through" with "direct" or the grant name in lower case, matching the list's "via oncall" caption from finding 1, and name the section "Roles held" as the brief does.

### 19. Minor · Both screens: two more type sizes than the system needs

The principal title is monospace at 1.75rem, a size outside the scale (h4 is 2.125rem).
Role chips render at 0.75rem monospace while every other chip is 0.8125rem, so a role chip and a status chip side by side differ in size.
The claim values add 0.8125rem monospace.
Instead: use the h4 size for the title, and the chip size for role chips (monospace kept).
That leaves h4, h6, body2, caption and the chip size.
