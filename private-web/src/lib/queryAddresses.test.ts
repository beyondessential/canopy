import { describe, expect, it } from "vitest";
import { publicAddress } from "./queryAddresses";

describe("publicAddress", () => {
	it("joins a path to the internet-facing address with one slash", () => {
		for (const base of [
			"https://canopy.example.org",
			"https://canopy.example.org/",
			"https://canopy.example.org//",
		]) {
			expect(publicAddress(base, "/api/docs")).toBe(
				"https://canopy.example.org/api/docs",
			);
		}
	});

	it("keeps a path the address already has", () => {
		expect(publicAddress("https://example.org/canopy/", "/mcp")).toBe(
			"https://example.org/canopy/mcp",
		);
	});
});
