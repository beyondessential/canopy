import {
	Button,
	Chip,
	Dialog,
	DialogActions,
	DialogContent,
	DialogTitle,
	List,
	ListItem,
	ListItemText,
	Typography,
} from "@mui/material";
import { type ReactNode, useState } from "react";
import { ApiError, callApi, useApi } from "../../api";
import type { ApiResponse } from "../../types";

export type Catalogue = ApiResponse<"roles", "catalogue">;
export type Permission = { noun: string; verb: string };

/** The catalogue of nouns, once it has arrived. */
export function useCatalogue(): Catalogue | undefined {
	const read = useApi("roles", "catalogue");
	return read.status === "ok" ? read.data : undefined;
}

export const mono = { fontFamily: "monospace" } as const;

/** How a role is held, as a chip: directly, or through a named grant. */
export function HowChip({
	how,
}: {
	how:
		| { how: "direct"; ends_at?: string | null }
		| { how: "grant"; name?: string | null; origin: string };
}) {
	if (how.how === "direct") {
		return <Chip size="small" variant="outlined" label="direct" />;
	}
	return (
		<Chip
			size="small"
			variant="outlined"
			label={how.name ? `grant: ${how.name}` : `default ${how.origin} grant`}
		/>
	);
}

/** What each permission is called: `Write on Maintenance windows`. */
export function permissionLabel(
	catalogue: Catalogue | undefined,
	permission: Permission,
): string {
	const label =
		catalogue?.find((noun) => noun.noun === permission.noun)?.label ??
		permission.noun;
	return `${permission.verb === "write" ? "Write" : "Read"} ${label}`;
}

interface Comparison {
	caller: Permission[];
	others: Array<{
		principal_id: string;
		principal_name: string;
		lost: Permission[];
	}>;
}

function comparisonOf(error: unknown): Comparison | undefined {
	if (!(error instanceof ApiError) || error.status !== 409) return undefined;
	const body = error.detail as { type?: string; detail?: string } | null;
	if (!body?.type?.endsWith("access-reduction-unconfirmed")) return undefined;
	try {
		return JSON.parse(body.detail ?? "") as Comparison;
	} catch {
		return undefined;
	}
}

/**
 * A change to access that asks first where it would take permissions from the
 * caller: it is made as asked, and where the server answers that it needs
 * confirming, the permissions it would take are listed by section and the
 * caller is asked, then it is made again with the confirmation.
 * spec: ACC#self-reduction
 */
export function useAccessChange<T = unknown>(
	module: string,
	fn: string,
	onDone: (result: T) => void,
) {
	const catalogue = useCatalogue();
	const [asking, setAsking] = useState<{
		params: Record<string, unknown>;
		comparison: Comparison;
	} | null>(null);
	const [pending, setPending] = useState(false);
	const [error, setError] = useState<Error | null>(null);

	const send = async (params: Record<string, unknown>) => {
		setPending(true);
		setError(null);
		try {
			const result = (await callApi(
				module as never,
				fn as never,
				params as never,
			)) as T;
			setAsking(null);
			onDone(result);
		} catch (err) {
			const comparison = comparisonOf(err);
			if (comparison && !params.confirmed) {
				setAsking({ params, comparison });
			} else {
				setAsking(null);
				setError(err as Error);
			}
		} finally {
			setPending(false);
		}
	};

	const sections = (permissions: Permission[]): ReactNode => {
		const groups = new Map<string, string[]>();
		for (const permission of permissions) {
			const info = catalogue?.find((noun) => noun.noun === permission.noun);
			const section = info?.section_label ?? "Other";
			groups.set(section, [
				...(groups.get(section) ?? []),
				permissionLabel(catalogue, permission),
			]);
		}
		return [...groups.entries()].map(([section, labels]) => (
			<ListItem key={section} disableGutters>
				<ListItemText primary={section} secondary={labels.join(", ")} />
			</ListItem>
		));
	};

	const dialog = (
		<Dialog open={asking !== null} onClose={() => setAsking(null)}>
			<DialogTitle>This takes permissions from you</DialogTitle>
			<DialogContent>
				{asking && (
					<>
						<Typography variant="body2">You would lose:</Typography>
						<List dense>{sections(asking.comparison.caller)}</List>
						{asking.comparison.others.length > 0 && (
							<>
								<Typography variant="body2">
									Others who would lose a permission:
								</Typography>
								<List dense>
									{asking.comparison.others.map((other) => (
										<ListItem key={other.principal_id} disableGutters>
											<ListItemText
												primary={other.principal_name}
												secondary={other.lost
													.map((permission) =>
														permissionLabel(catalogue, permission),
													)
													.join(", ")}
											/>
										</ListItem>
									))}
								</List>
							</>
						)}
					</>
				)}
			</DialogContent>
			<DialogActions>
				<Button onClick={() => setAsking(null)}>Cancel</Button>
				<Button
					color="error"
					variant="contained"
					disabled={pending}
					onClick={() =>
						asking && send({ ...asking.params, confirmed: true })
					}
				>
					Make the change
				</Button>
			</DialogActions>
		</Dialog>
	);

	return { run: send, pending, error, dialog };
}
