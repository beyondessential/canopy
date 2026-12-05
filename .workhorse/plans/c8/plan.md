# Query section and MCP page

A Query section in the operator interface's sidebar, after Settings, gathering an overview of every interface Canopy can be queried through, the SQL playground, a page for browsing and calling the fleet query interface, and links to the private and public API documentation. The SQL playground gets a permission of its own.

Specs: Query section (QRY), the fleet query interface's "In the operator interface" section (MCP), the MCP tool grades in SAFE, and the SQL playground noun in the access catalogue (ACCROL).

## Notes

- P6 (access unification) has merged: access tokens are fleet query agent bearer tokens under Principals, and the Query overview names credential kinds as ACC does.
- The SQL playground is held to its own catalogue noun, Read on SQL playground, which the seeded `everyone` role leaves out. Its handlers need `CanopySettings: Write` today, so the migration gives the new noun to every role holding that, which keeps the playground with exactly those who have it now.
- Writes from the MCP page are graded on the page's controls only; the fleet query interface holds no sessions, so the operator path admits writes by the caller's permissions alone.
- The page talks to `/api/mcp` as a fleet query client would: JSON-RPC over Streamable HTTP, stateless with JSON responses (`canopy_mcp::service` sets `json_response`), so `initialize`, `tools/list`, `tools/call`, `prompts/list` and `prompts/get` are each one POST. No new private API handler is needed for listing or calling.
- What a tool needs already lives in one table, `canopy_mcp::permissions::needs`. The page learns it from the listing rather than from a second copy: each tool's `_meta` carries its needs (rmcp's `Tool::meta`), and the page decides the call control with `useCan`.
- A tool's grade on the page comes from its `readOnlyHint`: write where false, read-only otherwise. `GradedAction` grades by private API endpoint today, so it takes a grade directly for this.

## SQL playground permission

- [x] Add `SqlPlayground = "sql_playground", "SQL playground", Access, ReadOnly` to the catalogue in `crates/database/src/access/catalogue.rs`
- [x] Migration (`just migration sql_playground_permission`): give Read on `sql_playground` to every role holding Write on `canopy_settings`; down removes those rows
- [x] `crates/private-server/src/fns/sql.rs`: the four routes need `SqlPlayground: Read` instead of `CanopySettings: Write`
- [x] Test in `crates/private-server/tests/it/` (pattern: `access_requests.rs`): a caller holding `everyone` is refused `execute_query` and `get_query_history`; one holding a role with Read on SQL playground is admitted
- [x] `just gen-openapi` so the SPA's `Noun` type and permission table carry the new noun

## Fleet query interface listing

- [x] `crates/canopy-mcp/src/lib.rs`: stamp each tool's `_meta` with its needs from `permissions::needs` (`{"canopy/needs": [{"noun", "verb"}]}`), once, where the router is built
- [x] Test beside `every_tool_declares_what_it_needs`: each tool's `readOnlyHint` is false exactly where its needs include a write (spec: MCP#reads-and-writes)
- [x] Test: the listing's `_meta` names the same needs as the table for every tool

## Query section shell

- [x] `private-web/src/components/AppSidebar.tsx`: replace the `SQL` section with a `Query` section after Settings, holding Overview, SQL (needs SQL playground: Read and `is_sql_available`), MCP, and two external links: API (`/api/docs`) and Public API (`{public_url}/api/docs`, only where `commons/public_url` is set), both opening in a new tab with the open-in-new icon the sidebar already uses
- [x] Give `NavPage` an optional `href` for an external page, rendered with the open-in-new icon and skipped by `firstPage`, so the section lands on its overview
- [x] `private-web/src/App.tsx`: routes `/query` (overview), `/query/sql` (the existing `Sql` route), `/query/mcp`; `/sql` redirects to `/query/sql`
- [x] `private-web/src/routes/QueryOverview.tsx`: the table of interfaces as the mockup shows: operator API, SQL playground (only where the section holds it), fleet query interface, device API; each with purpose, addresses, credential kinds named as ACC names them, and its page or docs link; internet-facing addresses and the Public API docs link only where `public_url` is set; "In this interface" and "On the tailnet" in place of addresses

## MCP page

- [x] `private-web/src/lib/mcp.ts`: a small client for `/api/mcp` (POST with `Accept: application/json, text/event-stream`), with `initialize`, `listTools`, `callTool`, `listPrompts`, `getPrompt`, and the JSON-RPC error and `isError` result both surfaced as a refusal
- [x] `private-web/src/routes/Mcp.tsx`: the Tools and Connect tabs; the tool and prompt list with write chips; the selected tool's description and instructions as the mockup shows
- [x] `private-web/src/components/SchemaForm.tsx`: a form generated from a JSON Schema object: strings, numbers, booleans, enums as selects, optional fields, and lists and objects of further inputs as nested sub-forms; field descriptions as helper text; produces the arguments object
- [x] The arguments as the tool receives them, read-only, with a copy button
- [x] Call control: left out where `useCan` does not meet the tool's `_meta` needs; graded write where `readOnlyHint` is false
- [x] `private-web/src/components/GradedAction.tsx`: accept a grade directly beside `calls`/`opens`, sharing `useModeGrade`, for a control whose grade does not come from a private API endpoint
- [x] Result view: foldable JSON, the copy button and the call's duration; a refusal shows its reason and whatever it returned (a stale-revision refusal's current notes)
- [x] Id links in results: a field `<kind>_id`, or a field `id` inside an object or list named for a kind, links to that kind's page where one exists (application/server, machine, group, incident, Kubernetes cluster); every other id stays plain text
- [x] Address: `?tool=<name>&args=<json>` or `?prompt=<name>&args=<json>`, written as the form changes; opening it selects and fills without calling; an unknown tool or prompt says so; arguments the form cannot hold are named and left out
- [ ] Prompt view: a form from the prompt's arguments and a Render control (read-only, ungraded) showing the returned messages
- [ ] Connect tab: the operator path's address and, where `public_url` is set, `{public_url}/mcp`, each with a client configuration to copy; the internet-facing one carries the `Authorization: Bearer` header with a placeholder; a line linking to Principals for where tokens are minted, left as text where the operator cannot read principals

## Browser tests

- [ ] `private-web/e2e/query.spec.ts`: the sidebar holds the Query section after Settings; the overview lists the interfaces, with and without a public URL; `/sql` redirects
- [ ] `private-web/e2e/mcp-page.spec.ts`: browse a tool, call a read tool and see the result with an id link that opens the record; call a write tool after raising to write; the call control is absent for a caller without the tool's permission (`trust_headers` pattern via `e2e/access.ts`); opening an address fills the form without calling; an unknown tool in the address is reported; a prompt renders
- [ ] SQL playground e2e: a caller without Read on SQL playground sees no SQL entry and is refused at `/query/sql`
