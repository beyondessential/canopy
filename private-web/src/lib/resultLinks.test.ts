import { describe, expect, it } from "vitest";
import { kindAt, recordLink } from "./resultLinks";

const ID = "0d6c2f1e-8a4b-4f3e-9c71-2b5e6a1d9f40";

describe("kindAt", () => {
	it("reads a `<kind>_id` field by its last word", () => {
		expect(kindAt(["application_id"])).toBe("application");
		expect(kindAt(["server_id"])).toBe("application");
		expect(kindAt(["runs", 0, "machine_id"])).toBe("machine");
		expect(kindAt(["schedules", 2, "server_group_id"])).toBe("group");
		expect(kindAt(["kubernetes_cluster_id"])).toBe("cluster");
		expect(kindAt(["incidents", 0, "incident_id"])).toBe("incident");
	});

	it("reads an `id` field by the object or list holding it", () => {
		expect(kindAt(["applications", 3, "id"])).toBe("application");
		expect(kindAt(["applications", 3, "group", "id"])).toBe("group");
		expect(kindAt(["adopting_servers", 0, "id"])).toBe("application");
		expect(kindAt(["machine", "id"])).toBe("machine");
		expect(kindAt(["groups", 1, "id"])).toBe("group");
	});

	it("reads an item of a `<kind>_ids` list", () => {
		expect(kindAt(["machine_ids", 0])).toBe("machine");
	});

	it("leaves a field whose name says no kind with a page", () => {
		expect(kindAt(["id"])).toBeNull();
		expect(kindAt(["members", 0, "id"])).toBeNull();
		expect(kindAt(["issues", 0, "id"])).toBeNull();
		expect(kindAt(["issue_id"])).toBeNull();
		expect(kindAt(["consumer_device_id"])).toBeNull();
		expect(kindAt(["link", "id"])).toBeNull();
		expect(kindAt(["applications", 0, "name"])).toBeNull();
		expect(kindAt(["applications", 0])).toBeNull();
	});
});

describe("recordLink", () => {
	it("links an identifier to its kind's page", () => {
		expect(recordLink(["applications", 0, "id"], ID)).toEqual({
			kind: "application",
			to: `/fleet/applications/${ID}`,
			title: "Open application",
		});
		expect(recordLink(["cluster_id"], ID)?.title).toBe("Open Kubernetes cluster");
		expect(recordLink(["group_id"], ID)?.to).toBe(`/fleet/groups/${ID}`);
		expect(recordLink(["machine_id"], ID)?.to).toBe(`/fleet/machines/${ID}`);
		expect(recordLink(["incident_id"], ID)?.to).toBe(`/incidents/${ID}`);
		expect(recordLink(["kubernetes_cluster_id"], ID)?.to).toBe(`/fleet/clusters/${ID}`);
	});

	it("links only an identifier", () => {
		expect(recordLink(["group_id"], "Northwind")).toBeNull();
		expect(recordLink(["group_id"], null)).toBeNull();
		expect(recordLink(["group_id"], 7)).toBeNull();
	});
});
