import AddIcon from "@mui/icons-material/Add";
import {
	Alert,
	Box,
	Button,
	Checkbox,
	Chip,
	Dialog,
	DialogActions,
	DialogContent,
	DialogTitle,
	FormControlLabel,
	LinearProgress,
	Link,
	MenuItem,
	Paper,
	Stack,
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableRow,
	TextField,
	Typography,
} from "@mui/material";
import { useState } from "react";
import { useApi, useApiAction } from "../../api";
import { GradedAction } from "../../components/GradedAction";
import TimeAgo from "../../components/TimeAgo";
import { useCan } from "../../hooks/usePermissions";
import { usePageTitle } from "../../hooks/usePageTitle";
import type { ApiResponse } from "../../types";
import NotFound from "../NotFound";
import { mono, useAccessChange } from "./shared";

type Grant = ApiResponse<"grants", "list">[number];
type Origin = "tailnet" | "machine";

const RANKS = ["production", "clone", "demo", "test", "dev"];
const MACHINE_FIELDS: Array<[string, string]> = [
	["group", "Group"],
	["rank", "Rank"],
	["cloud", "Cloud-hosted"],
	["managed_by_ansible", "Managed by Ansible"],
];

function describe(grant: Grant, groups: Map<string, string>): string {
	const condition = grant.condition;
	if (condition.kind === "default") return "Every principal of its kind";
	if (condition.kind === "tailnet") {
		return `${condition.key} ${condition.operator} ${JSON.stringify(condition.value)}`;
	}
	const machine = condition.condition;
	if (machine.field === "group") {
		return `group is ${groups.get(machine.value as string) ?? machine.value}`;
	}
	if (machine.field === "rank") return `rank is ${machine.value}`;
	const label = machine.field === "cloud" ? "cloud-hosted" : "managed by Ansible";
	return `${machine.value ? "" : "not "}${label}`;
}

/** The tailnet grants or the machine grants, the default case last.
 * spec: ACCGRT#the-tailnet-grants-page, ACCGRT#the-machine-grants-page */
export function GrantsPage({ origin }: { origin: Origin }) {
	usePageTitle(origin === "tailnet" ? "Tailnet grants" : "Machine grants");
	const canRead = useCan("grants", "read");
	if (!canRead) return <NotFound />;
	return <Page origin={origin} />;
}

function Page({ origin }: { origin: Origin }) {
	const read = useApi("grants", "list", { origin }, [origin]);
	const policy = useApi("grants", "tailnet_policy", {}, [], { skip: origin !== "tailnet" });
	const roles = useApi("roles", "list");
	const groups = useApi("fleet/groups", "list", {}, [], { skip: origin !== "machine" });
	const canWrite = useCan("grants", "write");
	const [editing, setEditing] = useState<{ grant?: Grant; seed?: { key: string; value: unknown } } | null>(null);
	const remove = useAccessChange("grants", "delete", () => read.status === "ok" && read.reload());
	const suspend = useAccessChange("grants", "suspend", () => read.status === "ok" && read.reload());
	const resume = useApiAction("grants", "resume");

	if (read.status === "loading" || read.status === "idle") return <LinearProgress />;
	if (read.status === "error") return <Alert severity="error">{read.error.message}</Alert>;
	const groupNames = new Map<string, string>(
		groups.status === "ok" ? groups.data.map((g: { id: string; name: string }) => [g.id, g.name]) : [],
	);
	const sourcesOf = (id: string) =>
		policy.status === "ok" ? (policy.data.sources.find((s) => s.grant_id === id)?.sources ?? []) : [];

	return (
		<Stack spacing={2}>
			{origin === "tailnet" && policy.status === "ok" && (
				<Alert severity="info">
					Policy grants carry values under <code>{policy.data.capability}</code> to{" "}
					<code>{policy.data.destination}</code>.{" "}
					{policy.data.configured
						? policy.data.read_at
							? <>Read <TimeAgo timestamp={policy.data.read_at} />.</>
							: "The policy has not been read yet."
						: "Canopy is not configured to read the policy."}{" "}
					<Link href="https://login.tailscale.com/admin/acls/file" target="_blank" rel="noreferrer">
						Edit the policy in Tailscale
					</Link>
				</Alert>
			)}
			{canWrite && origin === "machine" && (
				<Box>
					<GradedAction opens="grants/create" action="Create a grant">
						<Button startIcon={<AddIcon />} variant="contained" onClick={() => setEditing({})}>
							Create grant
						</Button>
					</GradedAction>
				</Box>
			)}
			{canWrite && origin === "tailnet" && (
				<Box>
					<GradedAction opens="grants/create" action="Create a grant">
						<Button startIcon={<AddIcon />} variant="contained" onClick={() => setEditing({})}>
							Create grant
						</Button>
					</GradedAction>
				</Box>
			)}
			<Paper variant="outlined">
				<Table aria-label="Grants">
					<TableHead>
						<TableRow>
							<TableCell>Grant</TableCell>
							<TableCell>Condition</TableCell>
							<TableCell>Roles</TableCell>
							<TableCell>Holders</TableCell>
							<TableCell>Last used</TableCell>
							<TableCell />
						</TableRow>
					</TableHead>
					<TableBody>
						{read.data.map((grant) => (
							<TableRow key={grant.id} aria-label={grant.name ?? "Default case"}>
								<TableCell>
									{grant.is_default ? "Default case" : grant.name}
									{grant.suspended_at && (
										<Chip size="small" color="warning" label="Suspended" sx={{ ml: 1 }} />
									)}
								</TableCell>
								<TableCell>
									<Typography variant="body2" sx={mono}>
										{describe(grant, groupNames)}
									</Typography>
									{sourcesOf(grant.id).map((source) => (
										<Typography key={source.source} variant="caption" color="text.secondary" component="div">
											<Box component="span" sx={mono}>
												{source.source}
											</Box>
										</Typography>
									))}
								</TableCell>
								<TableCell>{grant.role_names.join(", ")}</TableCell>
								<TableCell>{grant.holders}</TableCell>
								<TableCell>
									{grant.last_used_at ? <TimeAgo timestamp={grant.last_used_at} /> : "never"}
								</TableCell>
								<TableCell align="right">
									{canWrite && (
										<Stack direction="row" spacing={0.5} sx={{ justifyContent: "flex-end" }}>
											<GradedAction opens="grants/update" action={`Edit ${grant.name ?? "the default case"}`}>
												<Button size="small" onClick={() => setEditing({ grant })}>
													Edit
												</Button>
											</GradedAction>
											{grant.suspended_at ? (
												<GradedAction calls="grants/resume" action={`Resume ${grant.name ?? "the default case"}`}>
													<Button
														size="small"
														onClick={async () => {
															await resume.call({ id: grant.id });
															read.reload();
														}}
													>
														Resume
													</Button>
												</GradedAction>
											) : (
												<GradedAction calls="grants/suspend" action={`Suspend ${grant.name ?? "the default case"}`}>
													<Button
														size="small"
														color="warning"
														onClick={() =>
															suspend.run({ id: grant.id, reason: "Suspended from the grants page" })
														}
													>
														Suspend
													</Button>
												</GradedAction>
											)}
											{!grant.is_default && (
												<GradedAction calls="grants/delete" action={`Delete ${grant.name}`}>
													<Button size="small" color="error" onClick={() => remove.run({ id: grant.id })}>
														Delete
													</Button>
												</GradedAction>
											)}
										</Stack>
									)}
								</TableCell>
							</TableRow>
						))}
					</TableBody>
				</Table>
			</Paper>
			{remove.error && <Alert severity="error">{remove.error.message}</Alert>}
			{suspend.error && <Alert severity="error">{suspend.error.message}</Alert>}
			{remove.dialog}
			{suspend.dialog}
			{origin === "tailnet" && policy.status === "ok" && policy.data.uncovered.length > 0 && (
				<Paper variant="outlined">
					<Typography variant="subtitle2" sx={{ p: 2, pb: 0 }}>
						Values in the policy that no grant meets
					</Typography>
					<Table size="small" aria-label="Uncovered values">
						<TableBody>
							{policy.data.uncovered.map((value) => (
								<TableRow key={`${value.key}-${JSON.stringify(value.value)}`}>
									<TableCell sx={mono}>
										{value.key}: {JSON.stringify(value.value)}
									</TableCell>
									<TableCell align="right">
										{canWrite && (
											<GradedAction opens="grants/create" action="Create a grant for this value">
												<Button
													size="small"
													onClick={() => setEditing({ seed: { key: value.key, value: value.value } })}
												>
													Create a grant
												</Button>
											</GradedAction>
										)}
									</TableCell>
								</TableRow>
							))}
						</TableBody>
					</Table>
				</Paper>
			)}
			{editing && (
				<EditDialog
					origin={origin}
					grant={editing.grant}
					seed={editing.seed}
					roles={roles.status === "ok" ? roles.data.map((r) => r.role) : []}
					groups={groups.status === "ok" ? groups.data : []}
					onClose={() => setEditing(null)}
					onDone={() => {
						setEditing(null);
						read.reload();
						if (policy.status === "ok") policy.reload();
					}}
				/>
			)}
		</Stack>
	);
}

function EditDialog({
	origin,
	grant,
	seed,
	roles,
	groups,
	onClose,
	onDone,
}: {
	origin: Origin;
	grant?: Grant;
	seed?: { key: string; value: unknown };
	roles: Array<{ id: string; name: string }>;
	groups: Array<{ id: string; name: string }>;
	onClose: () => void;
	onDone: () => void;
}) {
	const isDefault = grant?.is_default ?? false;
	const initial = grant?.condition;
	const [name, setName] = useState(grant?.name ?? "");
	const [roleIds, setRoleIds] = useState<Set<string>>(new Set(grant?.role_ids ?? []));
	const [key, setKey] = useState(initial?.kind === "tailnet" ? initial.key : (seed?.key ?? ""));
	const [operator, setOperator] = useState(initial?.kind === "tailnet" ? initial.operator : "equals");
	const [value, setValue] = useState(
		initial?.kind === "tailnet"
			? String(initial.value)
			: seed
				? String(seed.value)
				: "",
	);
	const machine = initial?.kind === "machine" ? initial.condition : undefined;
	const [field, setField] = useState<string>(machine?.field ?? "group");
	const [machineValue, setMachineValue] = useState<string>(
		machine ? String(machine.value) : "",
	);

	const create = useAccessChange("grants", "create", onDone);
	const update = useAccessChange("grants", "update", onDone);
	const change = grant ? update : create;

	const condition = () => {
		if (origin === "tailnet") {
			const parsed =
				value === "true" ? true : value === "false" ? false : value !== "" && !Number.isNaN(Number(value)) ? Number(value) : value;
			return { kind: "tailnet", key, operator, value: parsed };
		}
		const boolean = field === "cloud" || field === "managed_by_ansible";
		return {
			kind: "machine",
			condition: { field, value: boolean ? machineValue === "true" : machineValue },
		};
	};

	const submit = () => {
		const role_ids = [...roleIds];
		if (grant) {
			change.run({
				id: grant.id,
				...(isDefault ? {} : { name, condition: condition() }),
				role_ids,
			});
		} else {
			change.run({ origin, name, condition: condition(), role_ids });
		}
	};

	return (
		<Dialog open onClose={onClose} fullWidth maxWidth="sm">
			<DialogTitle>{grant ? (isDefault ? "Edit the default case" : `Edit ${grant.name}`) : "Create grant"}</DialogTitle>
			<DialogContent>
				<Stack spacing={2} sx={{ pt: 1 }}>
					{!isDefault && (
						<>
							<TextField label="Name" value={name} onChange={(e) => setName(e.target.value)} />
							{origin === "tailnet" ? (
								<Stack direction="row" spacing={1}>
									<TextField label="Key" value={key} onChange={(e) => setKey(e.target.value)} />
									<TextField select label="Operator" value={operator} onChange={(e) => setOperator(e.target.value as typeof operator)} sx={{ minWidth: 130 }}>
										<MenuItem value="equals">equals</MenuItem>
										<MenuItem value="contains">contains</MenuItem>
									</TextField>
									<TextField label="Value" value={value} onChange={(e) => setValue(e.target.value)} />
								</Stack>
							) : (
								<Stack direction="row" spacing={1}>
									<TextField select label="Field" value={field} onChange={(e) => { setField(e.target.value); setMachineValue(""); }} sx={{ minWidth: 190 }}>
										{MACHINE_FIELDS.map(([v, l]) => (
											<MenuItem key={v} value={v}>{l}</MenuItem>
										))}
									</TextField>
									<TextField select label="Equals" value={machineValue} onChange={(e) => setMachineValue(e.target.value)} sx={{ minWidth: 190 }}>
										{field === "group" && groups.map((g) => <MenuItem key={g.id} value={g.id}>{g.name}</MenuItem>)}
										{field === "rank" && RANKS.map((r) => <MenuItem key={r} value={r}>{r}</MenuItem>)}
										{(field === "cloud" || field === "managed_by_ansible") && [
											<MenuItem key="t" value="true">true</MenuItem>,
											<MenuItem key="f" value="false">false</MenuItem>,
										]}
									</TextField>
								</Stack>
							)}
						</>
					)}
					<Box>
						<Typography variant="subtitle2">Roles it gives</Typography>
						{roles.map((role) => (
							<FormControlLabel
								key={role.id}
								control={
									<Checkbox
										checked={roleIds.has(role.id)}
										onChange={() => {
											const next = new Set(roleIds);
											if (next.has(role.id)) next.delete(role.id);
											else next.add(role.id);
											setRoleIds(next);
										}}
									/>
								}
								label={role.name}
								sx={{ display: "block" }}
							/>
						))}
					</Box>
					{change.error && <Alert severity="error">{change.error.message}</Alert>}
				</Stack>
			</DialogContent>
			<DialogActions>
				<Button onClick={onClose}>Cancel</Button>
				<GradedAction calls={grant ? "grants/update" : "grants/create"} action="Save the grant">
					<Button variant="contained" disabled={change.pending || (!isDefault && name.trim() === "")} onClick={submit}>
						Save
					</Button>
				</GradedAction>
			</DialogActions>
			{change.dialog}
		</Dialog>
	);
}
