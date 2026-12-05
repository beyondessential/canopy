import type { Page } from "@playwright/test";

/** The route the interface asks what the caller may do on. */
export const PROBE = "**/api/commons/current_principal";

/** The nouns an `everyone` caller does not read: what is kept to people who
 * manage access, secrets, the audit log and the SQL playground.
 * spec: ACCROL#seeded-roles */
const KEPT_BACK = new Set([
	"secret_ansible_values",
	"reporting_schemas",
	"principals",
	"roles",
	"grants",
	"relying_parties",
	"audit_log",
	"sql_playground",
]);

type Level = "admin" | "pm" | "all";

/**
 * Answer the question of what the caller may do as a caller of a level would be
 * answered: an administrator holds everything, a PM holds what everyone does and
 * Write on projects and Tamanu sign-in tokens, and everyone else holds Read on
 * everything not kept back. The real answer is fetched and narrowed, so the
 * catalogue is the server's own.
 */
export async function asLevel(
	page: Page,
	level: Level,
	onAnswer?: () => void,
): Promise<void> {
	await page.route(PROBE, async (route) => {
		onAnswer?.();
		const response = await route.fetch();
		const answer = await response.json();
		if (answer === null || level === "admin") {
			return route.fulfill({ response, json: answer });
		}
		const everyone = new Set<string>();
		const held: Array<{ noun: string; verb: string }> = [];
		for (const role of answer.effective.roles) {
			for (const permission of role.permissions) {
				if (permission.verb === "read" && !KEPT_BACK.has(permission.noun)) {
					if (!everyone.has(permission.noun)) {
						everyone.add(permission.noun);
						held.push(permission);
					}
				}
			}
		}
		if (level === "pm") {
			held.push(
				{ noun: "projects", verb: "write" },
				{ noun: "tamanu_sign_in_tokens", verb: "write" },
			);
		}
		answer.effective.roles = [
			{
				role_id: "00000000-0000-0000-0000-000000000000",
				role_name: level,
				how: "direct",
				holding_id: "00000000-0000-0000-0000-000000000000",
				permissions: held,
			},
		];
		return route.fulfill({ response, json: answer });
	});
}
