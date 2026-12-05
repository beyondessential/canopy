# Query section and MCP page

The scenarios that show the Query section, its overview, the SQL playground's own permission and the MCP page are done.
A ticked case names the automated test that covers it: Rust tests by function name, vitest tests as `file › name`, and browser tests as `e2e/<spec> › name`.

## Query section placement

- [x] On any page, the sidebar lists Query directly after Settings; following it lands on `/query`, the overview, with the Query heading marked current. Covered by `e2e/query.spec.ts › sits after Settings and lands on its overview, and holds SQL, MCP and both API docs` (verifies spec: QRY#placement)
- [x] With the Query section open, its entries are SQL, MCP, API and Public API, in that order; API points at `/api/docs` and Public API at `{public_url}/api/docs`, each opening in a new tab. Covered by `e2e/query.spec.ts › sits after Settings and lands on its overview, and holds SQL, MCP and both API docs` (verifies spec: QRY#placement)
- [x] With no internet-facing address configured, the Public API entry is absent and the other entries remain. Covered by `e2e/query.spec.ts › leaves the public API docs out without an internet-facing address` (verifies spec: QRY#placement)
- [x] With no read-only database connection, the SQL entry is absent from the section and the SQL row from the overview. Covered by `e2e/query.spec.ts › leaves SQL out where Canopy has no read-only database connection` (verifies spec: QRY#placement)
- [x] As an operator holding only what `everyone` holds, the Query section is still listed with MCP, but there is no SQL entry and no SQL row on the overview. Covered by `e2e/sql.spec.ts › is kept from a caller without Read on the SQL playground` (verifies spec: QRY#placement)
- [x] Opening `/sql` lands on `/query/sql` with the SQL playground. Covered by `e2e/query.spec.ts › the old SQL address opens the playground in its new place`

## Query overview

- [x] The overview lists the operator API, SQL, MCP and the device API, each with its purpose, its addresses and the credential kinds it takes; the operator API links to its docs, SQL to `/query/sql`, MCP to `/query/mcp` and the device API to the public API docs. Covered by `e2e/query.spec.ts › lists each interface with its addresses, credentials and page` (verifies spec: QRY#overview-page)
- [x] SQL shows "In this interface" and the device API "On the tailnet" in place of an address. Covered by `e2e/query.spec.ts › lists each interface with its addresses, credentials and page` (verifies spec: QRY#overview-page)
- [x] With no internet-facing address configured, MCP shows only its tailnet address, and the device API shows "On the tailnet" with no address and no docs link. Covered by `e2e/query.spec.ts › gives only the tailnet addresses without an internet-facing address` (verifies spec: QRY#overview-page)
- [x] The internet-facing address is joined to `/mcp` and `/api/docs` with one slash whether or not it ends in one. Covered by `queryAddresses.test.ts › publicAddress` (verifies spec: QRY#overview-page)
- [ ] Read the credential kinds on the overview against the credentials table in ACC: each is named as ACC names it (tailnet login, bearer token, enrolled key, GitHub Actions claim, tailnet node, tailnet tag) (verifies spec: QRY#overview-page)

## SQL playground permission

- [x] A caller holding only `everyone` is refused running a query and reading the history with a 403 naming SQL playground; once given Read on SQL playground, the same calls succeed. Covered by `the_playground_admits_only_a_caller_holding_read_on_it` in `crates/private-server/tests/it/sql.rs` (verifies spec: QRY#sql-playground, ACCROL#the-catalogue, ACCROL#seeded-roles)
- [x] As an operator without Read on SQL playground, opening `/query/sql` shows the page-not-found notice with no editor, and the page asks the server for no query, last query or history. Covered by `e2e/sql.spec.ts › is kept from a caller without Read on the SQL playground` (verifies spec: QRY#sql-playground)
- [x] After migrating an instance where a custom role holds Write on Canopy settings, that role holds Read on SQL playground, and a role holding only Read on Canopy settings, and `everyone`, do not. Covered by `gives_the_playground_to_roles_that_write_canopy_settings` in `crates/database/tests/it/sql_playground_permission_migration.rs` (verifies spec: QRY#sql-playground, ACCROL#the-catalogue)

## Fleet query interface listing

- [x] Every listed tool's read-only hint is false exactly where what it needs includes a write. Covered by `a_tool_is_listed_as_only_reading_exactly_where_it_writes_nothing` in `crates/canopy-mcp/src/lib.rs` (verifies spec: MCP#reads-and-writes)
- [x] Every listed tool's `_meta` names the same needs, in the same order, as the permissions table the interface holds callers to. Covered by `the_listing_names_what_each_tool_needs` in `crates/canopy-mcp/src/lib.rs` (verifies spec: MCP#reads-and-writes)

## MCP page: browsing

- [x] Opening `/query/mcp` shows the interface's instructions; the list holds every tool and prompt, with a write chip beside each tool that writes (record_memory_entry) and none beside a read (find_machines). Covered by `e2e/mcp-page.spec.ts › opens on the instructions and browses each tool, marking those that write` (verifies spec: MCP#in-the-operator-interface)
- [x] Choosing a tool shows its name, its description and a form with its inputs. Covered by `e2e/mcp-page.spec.ts › opens on the instructions and browses each tool, marking those that write` (verifies spec: MCP#in-the-operator-interface)
- [x] Choosing a prompt shows its description and a form with its arguments. Covered by `e2e/mcp-page.spec.ts › renders a prompt from its arguments` (verifies spec: MCP#in-the-operator-interface)

## MCP page: the form

- [x] An optional input is left out of the arguments until filled, and left out again once emptied; an optional string can be marked to be sent empty. Covered by `SchemaForm.test.tsx › leaves an optional input out until it is filled, and again once emptied` and `› sends an optional string empty once marked, and leaves it out again` (verifies spec: MCP#calling-a-tool)
- [x] A list of objects holding lists of their own is built item by item as nested sub-forms. Covered by `SchemaForm.test.tsx › builds lists of objects holding lists of their own` (verifies spec: MCP#calling-a-tool)
- [x] A tagged union asks for the chosen variant's inputs and fills its tag; an enum is a select; a whole number refuses a fraction. Covered by `SchemaForm.test.tsx › fills a union's tag from the variant chosen and asks for that variant's inputs`, `› offers an enum behind a reference as a select` and `› refuses a fraction in a whole-number input and leaves it out` (verifies spec: MCP#calling-a-tool)
- [x] The Call control stays disabled while a required input is empty, however deep. Covered by `jsonSchema.test.ts › names the required inputs left out, however deep` and `e2e/mcp-page.spec.ts › renders a prompt from its arguments` (verifies spec: MCP#calling-a-tool)
- [x] Opening Arguments shows the arguments the form makes, as JSON, with a button copying them. Covered by `e2e/mcp-page.spec.ts › names the arguments in the address the form cannot hold, and leaves them out` (verifies spec: MCP#calling-a-tool)

## MCP page: calling a tool

- [x] With the session read-only, calling find_machines for a seeded machine asks for no raise and shows the result, with the machine's id as a link titled "Open machine". Covered by `e2e/mcp-page.spec.ts › calls a read tool, and an id in its result opens its record` (verifies spec: MCP#calling-a-tool, SAFE#handler-grades)
- [x] Following that id link opens the machine's page. Covered by `e2e/mcp-page.spec.ts › calls a read tool, and an id in its result opens its record` (verifies spec: MCP#calling-a-tool)
- [x] Folding the `machines` list in the result hides its items, and unfolding shows them again. Covered by `e2e/mcp-page.spec.ts › calls a read tool, and an id in its result opens its record` (verifies spec: MCP#calling-a-tool)
- [x] An id links by the name of the field holding it: `<kind>_id`, an item of `<kind>_ids`, or `id` within an object or list named for a kind, for applications (and servers), machines, groups, incidents and Kubernetes clusters; an id under any other name, or a value that is not an id, stays plain. Covered by `resultLinks.test.ts › kindAt` and `› recordLink` (verifies spec: MCP#calling-a-tool)
- [x] With the session read-only, calling record_memory_entry offers the raise to write; continuing raises the session, makes the call and records the entry. Covered by `e2e/mcp-page.spec.ts › calls a write tool once raised to write` (verifies spec: MCP#calling-a-tool, SAFE#handler-grades, SAFE#presenting-graded-controls)
- [x] Calling replace_notes on a group with a stale revision shows Refused, the reason, and what the refusal returned (the current state), with a button copying it. Covered by `e2e/mcp-page.spec.ts › shows why a call was refused, with what the refusal returned` (verifies spec: MCP#calling-a-tool)
- [x] As an operator holding only what `everyone` holds, find_audit_entries and record_memory_entry show no Call control, while find_machines does. Covered by `e2e/mcp-page.spec.ts › leaves out the call for a tool the caller may not call` (verifies spec: MCP#calling-a-tool, ACC#reporting-permissions-to-a-caller)

## MCP page: the address

- [x] Filling a tool's form writes the tool and its arguments into the page's address. Covered by `e2e/mcp-page.spec.ts › calls a read tool, and an id in its result opens its record` and `mcpAddress.test.ts › writes the choice and its arguments, and reads back to them` (verifies spec: MCP#calling-a-tool)
- [x] Opening `?tool=find_machines&args=…` chooses the tool and fills its form, and calls nothing. Covered by `e2e/mcp-page.spec.ts › opening an address chooses the tool and fills its form without calling it` (verifies spec: MCP#calling-a-tool)
- [x] Opening `?prompt=triage_vulnerabilities&args=…` chooses the prompt and fills its form, and renders nothing. Covered by `e2e/mcp-page.spec.ts › opening an address chooses the prompt and fills its form without rendering it` (verifies spec: MCP#calling-a-tool)
- [x] Opening an address naming a tool the interface does not offer says no tool by that name is offered, and offers no call. Covered by `e2e/mcp-page.spec.ts › says so when the address names a tool not offered` and `mcpAddress.test.ts › names a tool or prompt the interface does not offer` (verifies spec: MCP#calling-a-tool)
- [x] Opening an address with an argument the tool does not take names it as left out, fills the rest, and leaves it out of the arguments made. Covered by `e2e/mcp-page.spec.ts › names the arguments in the address the form cannot hold, and leaves them out` (verifies spec: MCP#calling-a-tool)
- [x] An argument of the wrong kind, or deep inside a nested input, is named by its path and left out; arguments that are not a JSON object are reported as such. Covered by `mcpAddress.test.ts › names and leaves out arguments of the wrong kind or that the tool does not take`, `› names what it leaves out of nested inputs by their paths` and `› says where the arguments are not a JSON object` (verifies spec: MCP#calling-a-tool)

## MCP page: prompts

- [x] Rendering triage_vulnerabilities for `canopy` shows its messages, each with its role. Covered by `e2e/mcp-page.spec.ts › renders a prompt from its arguments` (verifies spec: MCP#rendering-a-prompt)

## MCP page: connecting a client

- [x] The Connect tab gives the tailnet address and the internet-facing `{public_url}/mcp`, each with a Claude Code command; the internet-facing one carries `Authorization: Bearer <token>`. Covered by `e2e/mcp-page.spec.ts › gives each address with a client configuration, the internet-facing one with a token` (verifies spec: MCP#connecting-a-client)
- [x] The Connect tab says tokens are minted for fleet query agents in Principals, and the Principals link opens that page. Covered by `e2e/mcp-page.spec.ts › gives each address with a client configuration, the internet-facing one with a token` (verifies spec: MCP#connecting-a-client)
- [x] With no internet-facing address configured, the Connect tab gives only the tailnet address and no Authorization header. Covered by `e2e/mcp-page.spec.ts › gives only the tailnet address without an internet-facing address` (verifies spec: MCP#connecting-a-client)
- [x] As an operator without Read on principals, the Connect tab names Principals as plain text, not a link. Covered by `e2e/mcp-page.spec.ts › names Principals without linking it for a caller who cannot read principals` (verifies spec: MCP#connecting-a-client)
- [ ] Paste the Claude Code command for the tailnet address into Claude Code on a tailnet machine, and the "Other clients" configuration into another MCP client: each lists Canopy's tools and calls one
