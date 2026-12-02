# Round 5 critique D: Query permissions, token minted, Suspend

Lens: operator trust. Renders `shots/r5/h-query-permissions.png`, `h-token-minted.png`, `h-suspend.png` at 1440px, checked against `shots/current/` and `design-system.md`.

## Findings

### 1. Major, Query permissions: the answer counts 5 but lists 8, and two of the 8 cannot do it
The line above the table says "5 principals can consume restore replicas in group harbour", then the table under it has eight rows. Two are the held-back groups (28 people holding only `everyone`, 38 fleet machines), each with Held "Direct" and a Scope cell saying their role does not hold `consume`. The suspended tomas.wiremu is a third row that cannot. A table under "who can" that lists who cannot, with "Direct" in the held column, reads as eight answers to the operator who scans the table rather than the sentence.
Change: keep the table to principals that can (the five), give the suspended principal its own struck row under a thin "Would, but suspended" divider or as the last row with Scope empty, and replace the two held-back rows with one muted line at the foot: "None of the 28 people holding only `everyone` or the 38 fleet machines in harbour." With a Show beside each count if the operator wants to check.

### 2. Moderate, Query permissions: the held-back rows offer the same action twice
Each held-back row has the count as a link ("28 people") and a "Show 28" outlined button beside it. Two controls doing one thing in one cell.
Change: keep the outlined Show button, render the count as plain text. Same on Principals, so the rows read the same everywhere.

### 3. Moderate, Query permissions: the column is "Last did this", and "never" fills it
The brief's vocabulary is "Last matched"; this page alone says "Last did this". Five of six principal rows read "never", which is the expected value for admins who never consumed a replica and turns the column into noise.
Change: head it "Last matched", and leave the cell empty (or an en-width dash) when there is no match, so the one real value (restore-operators, 1 hour ago) stands out.

### 4. Moderate, Query permissions: the page title is smaller than the question
The title "Query permissions" is set as h6 (1.25rem/500) while the question sentence below it renders at about 1.5rem with bold selects. The question outranks the page's own name. The design system puts h4 on list pages and h5 on form or config pages.
Change: title at h5, question at body1 (1rem) with the selects at the same size, or drop the separate title and make the question the h5 heading.

### 5. Moderate, Query permissions: the suspended row contradicts itself
tomas.wiremu's Role chip is struck, its Held reads "Through tailnet grant admin" unstruck, its Scope reads "none", and three caption lines stack under the name (suspended chip, "by mei.tanaka, 3 Nov 2026", "Laptop reported stolen"). The row both claims a live holding and denies a scope.
Change: strike the whole row's text (name, role, held), keep the grey "suspended" chip, and put "Laptop reported stolen, mei.tanaka 3 Nov 2026" on one caption line. Scope cell empty.

### 6. Minor, Query permissions: Scope repeats "all groups" for four rows
Role chips omit "all groups" by the brief's rule; the Scope column then says it four times. The only informative value is harbour (jonas.keller's `restore-drill`).
Change: show the scope that matched as the group or record when narrower than all groups, empty otherwise; or keep "all groups" but in text.secondary so harbour reads as the exception.

### 7. Minor, Query permissions: narration in the held-back Scope cells
"everyone does not hold consume" and "fleet-machine does not hold consume" narrate the evaluation. Moot if finding 1 lands; if the rows stay, the cell should be empty.
