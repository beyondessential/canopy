# r5 critique: tailnet grants (h-grants, h-grant-edit, h-self-confirm)

Fresh critic, round 5.
Screens read at 1440px: `shots/r5/h-grants.png`, `h-grant-edit.png`, `h-self-confirm.png`, against `shots/current/permissions.png` and `mcp-access.png`.
Mockup date is 11 November 2026; no date is judged against the real date.

## Findings

### 1. Major — h-self-confirm: two dialogs stacked on two backdrops
The confirmation opens over the still-open edit dialog, with a second backdrop (0.3) laid over the first (0.5).
The edit dialog shows through at a muddy grey, the page behind is nearly black, and the result reads as an accident rather than a deliberate step.
Change: replace the edit dialog's content with the confirmation in the same dialog (title, list, "Back" and "Save and lose access"), so there is one surface and one backdrop.
If two layers are kept on purpose, hide the edit dialog while the confirmation shows, so only one dialog is ever visible.

### 2. Major — h-self-confirm: the confirmation never names what is changing
The title "Lose these permissions?" and the line "Saving takes these away from you, in all groups:" do not say which grant or which role.
The design system's destructive pattern names the record in bold; here the reader has to remember they removed `admin` from grant `admin`.
Change: body opens "Removing **admin** from grant **admin** takes these away from you in every group:", and adds one line that the grant's other principal loses them too.

### 3. Major — h-grants: the grant name, its key and its role all render as the same monospace token
The admin row reads `admin` | `admin` = `true` | [`admin`]; pm repeats it.
Three identical mono tokens in a row hide which column is the grant, which is the policy key and which is the role it gives, which is the one thing this page must make plain.
Change: render the grant name in body2 weight 500 (it is a Canopy-side label, not an identifier from policy), keep monospace for the capability key and value only, and keep role chips as chips.

### 4. Moderate — h-grants: the tables and facts float on the page with no Paper
Both tables and the Capability / Destination / Policy-read facts sit directly on the page background.
Every shipped admin page (Permissions, MCP access) puts each section on `Paper variant="outlined"` with the table inside; next to them this page looks unfinished.
Change: one outlined Paper for the grants table with the facts as its header row, and a second for the uncovered values.

### 5. Moderate — h-grants: a column of outlined EDIT buttons competes with the data
Each of five rows ends in an outlined, uppercase EDIT button; with the contained ADD GRANT above, the eye's first stops in the five-second test are the buttons, not the grants.
Change: make the row (or the grant name) open the edit dialog, with the row's hover state as the affordance, and drop the per-row button; or keep a small icon button that shows on hover.

### 6. Moderate — h-grants and h-grant-edit: the operator is a symbol in one place and a word in another
The table writes `team` = `"harbour"` but `roles` contains `"triage"`; the edit dialog's Operator select shows "=".
A non-policy-writer has to learn that "=" means equals and that a list key takes a word instead.
Change: use words in both places and in the select: "is" and "includes" (or "equals" and "contains"), so a condition reads as a sentence: `team` is `harbour`, `roles` includes `triage`.

### 7. Moderate — h-grants and h-grant-edit: JSON quotes on string values
`"triage"`, `"harbour"`, `"notes"` carry policy-file quotes in the table, the uncovered list and the edit dialog's Value field.
They add noise for anyone who does not write the policy and invite typing the quotes into the field.
Change: show and accept the bare value; mark booleans by the operator text (for example "`admin` is set") or a distinct chip, not by the absence of quotes.

### 8. Moderate — h-grants: "Uncovered values" names the problem in the builder's terms
A reader does not know what a value is uncovered by.
Its column header "Value" also differs from "Condition" in the table above, though the rows have the same shape and Add grant prefills one from the other.
Change: heading "Policy values no grant uses" (or "Not yet granted"), and header the column "Condition" to match the grants table.

### 9. Moderate — h-grant-edit: Delete and Suspend sit side by side in the same red outline
Two destructive actions of different weight (one reversible, one not) look identical and adjacent at the dialog's left.
Change: keep Suspend as the outlined action, demote Delete to a text button in error colour (or move it behind a confirmation reached from a "More" menu), and separate the two.

### 10. Moderate — h-grant-edit: the dialog shows nothing of the grant's reach
The dialog lists the condition and roles but not the sources or principal count shown in the table, so a reader changing the condition cannot see what it will match.
This is the lens's main question ("what does a save change") and the edit surface answers it nowhere.
Change: a caption under the condition fields restating the current match, such as "group:harbour-ops, 1 principal", from the same data the table shows.

### 11. Minor — h-grants: the suspended row says "suspended" four times
The incident-watch row has a grey filled "suspended" chip, a muted row, a struck-through role chip, and "none" with "37 people if resumed".
Change: keep the chip and the muted row; drop the strike-through on the role chip, and write the principals cell as "37 when resumed".

### 12. Minor — h-grants: "people" where the page says "principals"
"37 people if resumed" uses a word the rest of the page does not.
Change: "37 principals when resumed".

### 13. Minor — h-grants: times are spelt out instead of compact
"1 hour ago", "3 hours ago", "Policy read 40 seconds ago" do not follow the TimeAgo form used across Canopy ("1h ago", "40s ago").
"Policy read" also reads as an imperative.
Change: TimeAgo throughout, and label the fact "Policy last read".

### 14. Minor — h-grants: "Edit in Tailscale" lacks the external-link icon, "Add grant" lacks the ellipsis
The design system marks external links with OpenInNew and labels that open a form with an ellipsis.
Change: "Edit in Tailscale" with the OpenInNew icon; "Add grant…".

### 15. Minor — h-self-confirm: the confirm button colour is a hex literal
"Save and lose access" is painted `#d32f2f` inline rather than through the palette.
Change: `color="error"` on the contained button.

### 16. Minor — h-self-confirm: eight comma-run bullets are hard to scan
Each bullet packs three or four permissions into one run-on line ("Write and manage groups, write projects, sign in to Tamanu").
The reader needs the gist (they lose administration), not an audit.
Change: lead with one line, "You keep what **everyone** gives; you lose the rest of **admin**:", and list areas one per bullet (Groups, Machines, DNS and TLS, Backups, Incidents, …), with the detailed permissions behind a "Show all" disclosure.

### 17. Minor — h-self-confirm (edit dialog underneath): an empty Roles section says nothing
With the role removed, the section shows only "Add role".
Change: a caption "Gives no roles" in its place, so the state being saved is visible.

## Tests

- **Blur**: at heavy blur h-grants resolves into the green ADD GRANT, a green column of EDIT buttons and grey bands; the grants themselves do not separate (findings 4, 5). h-self-confirm blurs to a dark field with a small white card and a red button, which is right for a stop, but the half-visible edit dialog behind is a second grey block (finding 1).
- **Greyscale**: suspension survives (muted row plus chip). The red Delete and Suspend lose their warning and become two identical outlines (finding 9). The confirm button stays the darkest element, which holds.
- **Subtraction**: per-row EDIT buttons, the strike-through on the suspended role, the quotes on values and the second backdrop can all go without losing information (findings 1, 5, 7, 11).
- **Alignment by bounds**: table columns align on their left edges; the facts row and both table headers share the page's left edge. In h-grant-edit the Role select and its trash icon align with the Key/Operator/Value row. No alignment fault found beyond the bare-table framing.
- **Type sizes and weights**: about six sizes (h6 1.25rem/500 headings, body2 0.875, caption 0.75, chip 0.8125, mono chip 0.75, uppercase buttons 0.875/0.8125). Within the system's range; the fault is three tokens sharing one style, not too many styles (finding 3).
- **Colour inventory**: green primary (ADD GRANT, EDIT, Save), blue links, red outlines (Delete, Suspend), red fill (confirm), grey state chip, orange write-mode band. Red is used for two actions of different weight (finding 9); green is spent on five repeated EDIT buttons (finding 5). One hex literal (finding 15).
- **Beside the shipped reference**: Permissions and MCP access put each section on an outlined Paper and keep row actions quiet; this page diverges on both (findings 4, 5).
- **Five-second impression**: h-grants says "a list of things to edit", not "who gets which roles"; the eye lands on ADD GRANT and the EDIT column. h-self-confirm says "something bad, long list" without saying what was changed.
- **Would the design lead ship it**: no. The three changes they would make first are one dialog for the self-confirm (finding 1), distinct styling for grant name, key and role (finding 3), and outlined Paper with quiet row actions (findings 4, 5).

## Backlog

- A live reach preview in the edit dialog as the condition is typed ("would match 3 principals"), beyond restating the current one.
- Resolved member counts per source in the Sources column (group:oncall · 3).
- A filter for suspended grants once the list grows.
