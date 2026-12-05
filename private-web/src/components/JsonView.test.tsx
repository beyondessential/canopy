import { fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";
import { recordLink } from "../lib/resultLinks";
import JsonView from "./JsonView";

const FIRST = "0d6c2f1e-8a4b-4f3e-9c71-2b5e6a1d9f40";
const SECOND = "a93f4d02-17c6-4be9-8d35-60f2e1b8c4aa";

function show(value: unknown) {
	return render(
		<MemoryRouter>
			<JsonView value={value} linkOf={recordLink} />
		</MemoryRouter>,
	);
}

describe("JsonView", () => {
	it("folds each record after a list's first to a preview of its leading fields", () => {
		const { container } = show({
			applications: [
				{ id: FIRST, name: "First", host: "first.example", rank: "production" },
				{ id: SECOND, name: "Second", host: "second.example", rank: "production" },
			],
		});

		expect(container.textContent).toContain('"host": "first.example"');
		expect(container.textContent).not.toContain("second.example");
		expect(container.textContent).toContain(`{ "id": "${SECOND}", "name": "Second", … 2 more }`);
		// The previewed id still opens its record.
		expect(screen.getByRole("link", { name: `"${SECOND}"` }).getAttribute("href")).toBe(
			`/fleet/applications/${SECOND}`,
		);

		fireEvent.click(screen.getAllByRole("button", { name: "Unfold" })[0]);
		expect(container.textContent).toContain('"host": "second.example"');
	});

	it("previews a folded record whole where its fields fit, and counts one with none to preview", () => {
		const { container } = show({ items: [{ a: 1 }, { a: 2, b: 3 }, { nested: { a: 1 } }] });

		expect(container.textContent).toContain('{ "a": 2, "b": 3 }');
		expect(container.textContent).toContain("{ … 1 key }");
	});
});
