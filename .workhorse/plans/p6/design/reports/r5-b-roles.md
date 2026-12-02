# Round 5, critic B: roles list and role page

Screens: `shots/r5/h-roles.png` (from `h-roles.html`) and `shots/r5/h-role.png` (from `h-role.html`, role `restore-consumer`).
Lens: does the list say what each role lets someone do and who holds it, and can someone read, edit and build a role with the verb-on-noun matrix?

## Findings

### 1. Major, h-role: the matrix shows 22 nouns by 10 verbs to say five things
`restore-consumer` grants five permissions: read backups; read, consume and report restore replicas; request identity tokens.
The page draws all 22 nouns in 6 sections against 10 verb columns, so the five ticks sit in a field of about 60 empty boxes and 150 blank cells.
At blur the grid is the page, the members table starts below 1,190 px, and the three rows that matter are only found by hunting for orange.
Fix: show only the rows the role grants, then an "Add permission" row that picks a noun and offers that noun's verbs.
Keep the full grid behind "Show all nouns" for whoever wants to audit by column.

### 2. Major, h-role: global verb columns make most cells meaningless, and "doesn't apply" and "not granted" look alike
Publish, Consume, Connect, Sign in, Triage and Request each apply to one or two nouns, yet each takes a column the full height of the table.
A cell is either blank (the verb doesn't apply) or an empty box at 38% black (it applies, not granted).
At reading distance, and in greyscale, a column of blanks with a few faint boxes reads as one pattern; the reader cannot tell what the role could be given from what it was not given.
Fix: drop the shared verb columns; each row lists its own verbs as labelled checkboxes ("Read  Consume  Report"), so a missing verb is not a cell at all.
If the columns must stay, group them by how many nouns use them and keep inapplicable cells truly empty (no box, no dash), with the applicable empty box at full outline weight.

### 3. Moderate, h-role: a granted permission is drawn in warning orange
Checked boxes fill with `#ed6c02`, the colour of the write-mode band and of warning chips, while the theme's primary (the contained button, the brand) is green.
A tick means "granted", not "be careful", and on a page reached in write mode the ticks blend into the band.
Fix: checked boxes in the primary colour, as MUI does by default.

### 4. Moderate, h-role: one scope per row means some roles cannot be built
Scope is a select at the end of the row, shared by every verb ticked on it.
"Read restore replicas in all groups, consume them only in harbour" needs two scopes on one noun, and the matrix has nowhere to put the second.
The roles list already shows roles of this shape would be natural (`restore-consumer` and `restore-drill` differ only in scope).
Fix: let a noun take more than one row, each with its own verbs and scope ("Add another scope" under the row), or move scope onto each verb.

### 5. Moderate, h-role: "Given to new: No one" is a read-only fact, and the label is clipped
The direction brief makes "given to new people / new machines" an editable choice on the role page; here it is a caption-over-value fact with no control, beside facts that are genuinely read-only.
"Given to new" also reads as a truncated sentence.
Fix: a small select labelled "Given automatically to" with "No one", "New people", "New machines", placed with the role's settings rather than among the counts.

### 6. Moderate, h-role: Suspend and Delete are two red outlined buttons in the header
They sit beside Query permissions at full button weight and in error red, so the header's loudest elements are the two actions taken least often.
The design system makes row and page actions ActionButtons, icon-only until hovered, and keeps red for state.
Fix: Query permissions stays an outlined button; Suspend and Delete become ActionButtons (pause and delete icons) with Delete behind its confirmation.

### 7. Moderate, h-roles: scope is written two ways
Most rows put the scope on a caption line under the summary (`bestool`, `syd-1`, `own group`, `harbour`).
`restore-consumer` puts it in the sentence ("request identity tokens for backup-sts"), because the caption form cannot say which of three permissions it belongs to.
Fix: write scope into the sentence everywhere ("Read and publish versions and artifacts for bestool", "Write maintenance windows in harbour"), and drop the caption line; rows then settle to one or two lines.

### 8. Moderate, h-roles: the summary uses a verb the matrix does not have
`pm` reads "Edit project details", and its Last matched reads "edit project details"; the matrix's verbs are Read, Write, Manage and the rest, with no Edit.
Every other summary uses the matrix's verbs, so this one row breaks the rule that the list summarises the matrix in its own words.
Fix: "Write project details", or rename the verb in the matrix if Edit is the better word, but use one word in both places.

### 9. Moderate, h-roles: the Members column carries principals' credential state
"including 1 suspended" (admin) and "including 1 with its token revoked" (triage) describe the people holding the role, not the role.
A revoked token is a credential fact that belongs on the principal; it adds a third line to the triage row and a third text tier to the column.
Fix: count holders who can use the role, with the rest in one muted clause: "2 direct (1 suspended), 2 through tailnet grant admin".
Drop the revoked-token clause; the principal page and Query permissions carry it.

### 10. Moderate, h-roles: "Show 37" and "Show 412" are buttons with nothing to show
On the principals list "Show 28" and "Show 406" reveal held-back rows in place.
On the roles list there are no member rows to reveal, so the same button either goes nowhere or duplicates the role link, and it adds a button row to the two biggest roles.
The wording also drifts from the held-back rows elsewhere ("28 people holding only everyone", "406 fleet machines in 14 groups" against "37 direct", "412 direct in 14 groups").
Fix: drop both buttons; the role name already opens the members table.

### 11. Moderate, h-roles: the suspended role does not read as suspended
`deploy-automation` gets a default grey outlined chip "suspended", then two more lines (who and when, the reason) in the Role cell; the rest of the row is styled like a live role.
At blur and in greyscale it is just the tallest row.
The design system uses a filled chip for a state.
Fix: a filled warning chip "Suspended" after the name, the row's other text in `text.secondary`, and who, when and why moved to the role page.

### 12. Minor, h-roles: the Last matched column spends a second line on the action
Most rows add the matched action under the time ("consume replica, harbour", "edit Ansible variable"), repeating scope and summary words.
The list's question is what and who; when it last mattered is a single time.
Fix: show the time alone; the role page's facts already give the action.

### 13. Minor, h-roles: the Role column is 300 px for names under 20 characters
The widest name, `maintenance-planner`, needs about 150 px; the spare width is taken from Permissions, which is why the `restore-consumer` summary wraps.
Fix: size Role to its content (about 180 px) and give the rest to Permissions.

### 14. Minor, h-role: section header rows cost a sixth of the matrix's height
Six tinted overline rows (Fleet, Names and certificates, Backups, Releases, Monitoring, Access) separate 22 rows, a second surface inside the Paper for groups of two to nine.
With finding 1 applied most sections hold nothing and should not draw.
Fix: show a section header only when it has a granted row, and drop the tint.

## Tests

- Blur: the roles list blurs to an even text block with a green button at the foot; the hierarchy holds.
  The role page blurs to a grid; nothing points at the role's five permissions (findings 1, 2).
- Greyscale: the roles list loses nothing except the suspended row, which was never marked by colour or weight (finding 11).
  On the role page the ticks survive as filled boxes, but empty boxes and blanks merge (finding 2).
- Subtraction: removable without loss are the Show buttons (10), the Last matched second line (12), the credential clauses (9), the reason line in the suspended row (11), five-sixths of the matrix (1) and the empty section headers (14).
- Alignment by element bounds: matrix cells are a fixed 68 px and centred under their verb headers; facts align on one baseline; the member table aligns with the matrix Paper.
  On the list, row heights vary from one to three lines because of captions in three different columns (7, 9, 11, 12).
- Type sizes and weights: content uses h4 (title), body2 (0.875 rem), caption and overline (0.75 rem), and 0.8125 rem for small buttons, chips and the scope select (MUI's small size); weights 400 and 500 only.
  Passes.
- Colour inventory: primary green (Add role, brand), link blue, error red (Suspend, Delete), warning orange (write band, ticks), neutrals.
  The list passes; the role page spends red on two routine actions (6) and orange on a non-warning (3).
- Shipped reference at 1440: Settings › Permissions and MCP access are short outlined-Paper tables under an h4, read in one screen.
  The roles list matches them in density and chrome.
  The role page is 1,498 px tall with the content that differs from the default below the fold; nothing shipped is this tall for this little.
- Counts: `restore-consumer` reads "1 direct" on the list and has one direct member (`restore-operators`) on its page; Last matched agrees ("1 hour ago, consume replica, harbour").
- Five seconds: the roles list says "seventeen roles, here is what each does and who has it"; it answers its question.
  The role page says "a big form"; the five permissions and the one member are not what the eye takes away.
- Would the design lead ship it?
  The roles list, after a tidy.
  The role page, no.
  First three changes: show granted rows only with an "Add permission" row (1); give each row its own verbs instead of shared columns (2); move Suspend and Delete to ActionButtons and make "Given automatically to" a control (5, 6).

## Backlog

- A read-only matrix view of all roles at once (roles as columns, noun-verb as rows) for audit, separate from the editor.
- On the role page, a one-line diff against the role it was started from or last changed from, beside "Changed 10 Nov 2026 by sofia.alvarez".
