import { type ReactNode, createContext, useContext, useMemo } from "react";
import { useApi } from "../api";
import type { CurrentPrincipal, Noun, Verb } from "../types";
import { useReloadInterval } from "./useReloadInterval";
import { useRetriedAnswer } from "./useRetriedAnswer";

/** How often to ask again once we have an answer. */
const REASK_MS = 5 * 60_000;

export interface PermissionsStatus {
	/** The principal and effective permissions the request was matched to:
	 * `null` for a caller bearing no tailnet identity, `undefined` while no
	 * answer has ever arrived. */
	current: CurrentPrincipal | null | undefined;
	/** The question has been answered at least once this session. While this is
	 * false every control beyond reading is withheld. */
	resolved: boolean;
	/** The most recent attempt failed. Only interesting when `resolved` is false:
	 * once we have an answer we keep it and ride out transient failures. */
	error: Error | null;
	/** Ask again now. Wired to the retry button in the unresolved banner. */
	reload: () => void;
	/** Whether the caller holds the permission, `false` until it is known. */
	can: (noun: Noun, verb: Verb) => boolean;
}

// `null` (not `undefined`) so the hooks can tell "no provider mounted" apart
// from "provider mounted, status not yet known" and shout about the former
// instead of silently reporting no permissions.
const PermissionsContext = createContext<PermissionsStatus | null>(null);

/** The single source of truth for what the caller may do. Mounted once near the
 * router root; every consumer reads the same answer through {@link useCan}, so
 * the whole page agrees. Never ask `commons.current_principal` directly from a
 * component: per-component questions have their own lifecycle and their own
 * failure modes, which is how one half of a page ends up offering a control
 * the other half withholds.
 * spec: ACC#reporting-permissions-to-a-caller */
export function PermissionsProvider({ children }: { children: ReactNode }) {
	// Ask again periodically and when the tab regains focus. The provider mounts
	// once and lives for the whole SPA session, so without this a single failed
	// answer at initial load would hide every control until a hard reload.
	const tick = useReloadInterval(REASK_MS);
	const probe = useApi("commons", "current_principal", {}, [tick]);
	const { reload } = probe;
	// A transient blip (the tailnet control plane momentarily unreachable, say)
	// never yanks controls out from under an operator mid-session: only the
	// first-ever load has no answer. `null` is an answer (no tailnet identity),
	// so "no answer" is `undefined`.
	const { answer, error } = useRetriedAnswer(probe);
	const current: CurrentPrincipal | null | undefined = answer?.value;

	const held = useMemo(() => {
		const set = new Set<string>();
		for (const role of current?.effective.roles ?? []) {
			for (const permission of role.permissions) {
				set.add(`${permission.noun}:${permission.verb}`);
			}
		}
		return set;
	}, [current]);

	const value = useMemo<PermissionsStatus>(
		() => ({
			current,
			resolved: current !== undefined,
			error,
			reload,
			can: (noun, verb) => held.has(`${noun}:${verb}`),
		}),
		[current, error, reload, held],
	);

	return (
		<PermissionsContext.Provider value={value}>
			{children}
		</PermissionsContext.Provider>
	);
}

/** Full status, including whether the answer has arrived and why not. Most
 * callers want {@link useCan}; this is for UI that needs to explain the unknown
 * state rather than just hide behind it. */
export function usePermissionsStatus(): PermissionsStatus {
	const ctx = useContext(PermissionsContext);
	if (!ctx) {
		throw new Error(
			"usePermissionsStatus must be used inside <PermissionsProvider>",
		);
	}
	return ctx;
}

/** Whether the caller holds a permission: `true` only once the answer has
 * arrived and holds it, so a control is briefly withheld from someone who may
 * use it rather than briefly offered to someone who may not. When the answer is
 * unknown because asking is failing, `PermissionsBanner` tells the user why the
 * controls aren't there. */
export function useCan(noun: Noun, verb: Verb): boolean {
	return usePermissionsStatus().can(noun, verb);
}
