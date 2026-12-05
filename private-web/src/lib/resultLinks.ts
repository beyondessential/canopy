// Which record an identifier in a tool's result names, read from the name of
// the field holding it, never from the identifier itself: an identifier is
// unique only within its own kind, and an application can share its machine's.
// spec: MCP#calling-a-tool

/** A kind of record the operator interface has a page for. */
export type RecordKind = "application" | "machine" | "group" | "incident" | "cluster";

/** A step from a result down to a value: a field's name or a list position. */
export type JsonPath = readonly (string | number)[];

/** The kind each word a field name can end in names. */
const KINDS: Record<string, RecordKind> = {
	application: "application",
	server: "application",
	machine: "machine",
	group: "group",
	incident: "incident",
	cluster: "cluster",
};

/** Each kind's pages, and what a link to one says it opens. */
const PAGES: Record<RecordKind, { path: string; label: string }> = {
	application: { path: "/fleet/applications", label: "application" },
	machine: { path: "/fleet/machines", label: "machine" },
	group: { path: "/fleet/groups", label: "group" },
	incident: { path: "/incidents", label: "incident" },
	cluster: { path: "/fleet/clusters", label: "Kubernetes cluster" },
};

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** The kind a name says, by its last word, one or many: `server_group` and
 * `groups` both say group. */
function kindNamed(name: string): RecordKind | null {
	const word = name.split("_").pop() ?? "";
	return KINDS[word] ?? KINDS[word.replace(/s$/, "")] ?? null;
}

/** The name of the field holding the value at `path`, through any lists: the
 * nearest field name above it. */
function holder(path: JsonPath, end: number): string | null {
	for (let i = end - 1; i >= 0; i--) {
		const step = path[i];
		if (typeof step === "string") return step;
	}
	return null;
}

/**
 * The kind of record the identifier at `path` names: a `<kind>_id` field, an
 * item of a `<kind>_ids` list, or an `id` field of an object held, directly or
 * in a list, under a field named for a kind. `null` for any other field.
 */
export function kindAt(path: JsonPath): RecordKind | null {
	const last = path[path.length - 1];
	if (last === "id") {
		const name = holder(path, path.length - 1);
		return name === null ? null : kindNamed(name);
	}
	if (typeof last === "string") {
		return last.endsWith("_id") ? kindNamed(last.slice(0, -"_id".length)) : null;
	}
	const list = path[path.length - 2];
	return typeof list === "string" && list.endsWith("_ids")
		? kindNamed(list.slice(0, -"_ids".length))
		: null;
}

/** Where the value at `path` links to, where it is an identifier of a kind of
 * record the operator interface has a page for. */
export function recordLink(
	path: JsonPath,
	value: unknown,
): { kind: RecordKind; to: string; title: string } | null {
	if (typeof value !== "string" || !UUID.test(value)) return null;
	const kind = kindAt(path);
	if (!kind) return null;
	const { path: page, label } = PAGES[kind];
	return { kind, to: `${page}/${value}`, title: `Open ${label}` };
}
