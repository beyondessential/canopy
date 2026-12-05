import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import RecoveryVault from "./RecoveryVault";

vi.mock("../hooks/useSafetyMode", () => ({
	useSafetyMode: () => ({ mode: "danger", busy: false }),
}));

const CLASSIC = "age1t7rxyev2z3rw82stdlrrepyc39nvn86l5078zqkf5uasdy86jp6svpy7pa";

function serveStatus(status: Record<string, unknown>) {
	vi.stubGlobal(
		"fetch",
		vi.fn(
			async () =>
				new Response(
					JSON.stringify({
						configured: false,
						problem: null,
						recipients: [],
						post_quantum: false,
						last_verified_at: null,
						last_verified_recipients: [],
						due: true,
						reason: "never verified",
						last_write_at: null,
						last_write_bytes: null,
						...status,
					}),
					{ status: 200, headers: { "content-type": "application/json" } },
				),
		),
	);
}

afterEach(() => {
	vi.unstubAllGlobals();
});

it("shows a classic set as classic, with its keys in full", async () => {
	serveStatus({ configured: true, recipients: [CLASSIC] });
	render(
		<MemoryRouter>
			<RecoveryVault />
		</MemoryRouter>,
	);

	expect(await screen.findByText("Classic")).toBeTruthy();
	expect(screen.getByText(CLASSIC)).toBeTruthy();
	expect(screen.queryByRole("button", { name: "Copy recipient" })).toBeNull();
	expect(screen.queryByRole("alert")).toBeNull();
});

it("says why a configured set could not be read, rather than that it is unset", async () => {
	serveStatus({
		problem: "age recipients mix post-quantum and classic keys; use one kind",
	});
	render(
		<MemoryRouter>
			<RecoveryVault />
		</MemoryRouter>,
	);

	const alert = await screen.findByRole("alert");
	expect(alert.textContent).toContain(
		"could not be read: age recipients mix post-quantum and classic keys",
	);
	expect(screen.queryByText(/is not set/)).toBeNull();
	expect(screen.getByText("Could not be read.")).toBeTruthy();
	expect(screen.queryByText("None configured.")).toBeNull();
});
