import {
	Alert,
	Box,
	Button,
	Chip,
	Dialog,
	DialogActions,
	DialogContent,
	DialogTitle,
	LinearProgress,
	MenuItem,
	Paper,
	Stack,
	Table,
	TableBody,
	TableCell,
	TableRow,
	TextField,
	Typography,
} from "@mui/material";
import { useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { useApi, useApiAction } from "../../api";
import { GradedAction } from "../../components/GradedAction";
import TimeAgo from "../../components/TimeAgo";
import { useCan } from "../../hooks/usePermissions";
import { usePageTitle } from "../../hooks/usePageTitle";
import type { ApiResponse } from "../../types";
import NotFound from "../NotFound";
import { KIND_LABEL } from "./Principals";
import { HowChip, mono, permissionLabel, useAccessChange, useCatalogue } from "./shared";

type Detail = ApiResponse<"principals", "get">;
type Credential = Detail["credentials"][number];

/** One credential kind a principal's kind may hold. */
const CREDENTIAL_KINDS: Record<string, Array<[string, string]>> = {
	person: [],
	machine: [
		["tailnet_node", "Tailnet node"],
		["enrolled_key", "Enrolled key"],
	],
	service: [
		["tailnet_node", "Tailnet node"],
		["tailnet_tag", "Tailnet tag"],
		["enrolled_key", "Enrolled key"],
		["github_actions", "GitHub Actions claim"],
	],
	ci_workflow: [
		["github_actions", "GitHub Actions claim"],
		["tailnet_tag", "Tailnet tag"],
		["enrolled_key", "Enrolled key"],
	],
	fleet_query_agent: [["bearer_token", "Bearer token"]],
};

function describe(credential: Credential): string {
	const c = credential as Record<string, unknown>;
	switch (credential.kind) {
		case "tailnet_node":
			return `${c.node_id}${c.node_name ? ` (${c.node_name})` : ""}`;
		case "tailnet_tag":
			return String(c.tag);
		case "tailnet_login":
			return String(c.login);
		case "github_actions":
			return `${c.repository} ${c.workflow_file}${c.environment ? ` in ${c.environment}` : ""}`;
		case "bearer_token":
			return `expires ${String(c.expires_at).slice(0, 10)}`;
		default:
			return "public key";
	}
}

/** A principal: its credentials, roles and effective permissions.
 * spec: ACC#principals-list */
export default function PrincipalDetail() {
	const canRead = useCan("principals", "read");
	if (!canRead) return <NotFound />;
	return <Page />;
}

function Page() {
	const { id = "" } = useParams<{ id: string }>();
	const read = useApi("principals", "get", { id }, [id]);
	const catalogue = useCatalogue();
	usePageTitle(read.status === "ok" ? read.data.principal.name : "Principal");
	if (read.status === "loading" || read.status === "idle") return <LinearProgress />;
	if (read.status === "error") return <Alert severity="error">{read.error.message}</Alert>;
	const { principal, credentials, direct, effective } = read.data;

	return (
		<Stack spacing={3}>
			<Box>
				<Typography variant="h5" sx={mono}>
					{principal.name}
				</Typography>
				<Typography variant="body2" color="text.secondary">
					{KIND_LABEL[principal.kind]}
					{principal.suspended_at && (
						<>
							{" "}
							<Chip size="small" color="error" label="Suspended" /> by{" "}
							{principal.suspended_by}: {principal.suspended_reason}
						</>
					)}
				</Typography>
			</Box>
			<Actions detail={read.data} reload={read.reload} />
			<Credentials detail={read.data} reload={read.reload} />
			<Roles detail={read.data} reload={read.reload} />
			<Paper variant="outlined">
				<Typography variant="subtitle2" sx={{ p: 2, pb: 0 }}>
					Effective permissions
				</Typography>
				<Table size="small" aria-label="Effective permissions">
					<TableBody>
						{effective.roles
							.flatMap((held) =>
								held.permissions.map((permission) => ({ held, permission })),
							)
							.sort((a, b) =>
								permissionLabel(catalogue, a.permission).localeCompare(
									permissionLabel(catalogue, b.permission),
								),
							)
							.map(({ held, permission }) => (
								<TableRow key={`${held.role_id}-${permission.noun}-${permission.verb}`}>
									<TableCell>{permissionLabel(catalogue, permission)}</TableCell>
									<TableCell>{held.role_name}</TableCell>
								</TableRow>
							))}
					</TableBody>
				</Table>
			</Paper>
			<Typography variant="caption" color="text.secondary">
				{credentials.length} credential{credentials.length === 1 ? "" : "s"},{" "}
				{direct.length} direct holding{direct.length === 1 ? "" : "s"}
			</Typography>
		</Stack>
	);
}

function Actions({ detail, reload }: { detail: Detail; reload: () => void }) {
	const { principal } = detail;
	const canWrite = useCan("principals", "write");
	const navigate = useNavigate();
	const [suspending, setSuspending] = useState(false);
	const [reason, setReason] = useState("");
	const resume = useApiAction("principals", "resume");
	const suspend = useAccessChange("principals", "suspend", () => {
		setSuspending(false);
		reload();
	});
	const remove = useAccessChange("principals", "delete", () =>
		navigate("/settings/access/principals"),
	);
	if (!canWrite) return null;
	const deletable = principal.kind !== "person" && principal.kind !== "machine";
	return (
		<Stack direction="row" spacing={1}>
			{principal.suspended_at ? (
				<GradedAction calls="principals/resume" action={`Resume ${principal.name}`}>
					<Button
						disabled={resume.pending}
						onClick={async () => {
							await resume.call({ id: principal.id });
							reload();
						}}
					>
						Resume
					</Button>
				</GradedAction>
			) : (
				<GradedAction opens="principals/suspend" action={`Suspend ${principal.name}`}>
					<Button color="warning" onClick={() => setSuspending(true)}>
						Suspend
					</Button>
				</GradedAction>
			)}
			{deletable && (
				<GradedAction calls="principals/delete" action={`Delete ${principal.name}`}>
					<Button
						color="error"
						onClick={() => remove.run({ id: principal.id })}
					>
						Delete
					</Button>
				</GradedAction>
			)}
			{remove.error && <Alert severity="error">{remove.error.message}</Alert>}
			{remove.dialog}
			{suspend.dialog}
			<Dialog open={suspending} onClose={() => setSuspending(false)} fullWidth maxWidth="xs">
				<DialogTitle>Suspend {principal.name}</DialogTitle>
				<DialogContent>
					<TextField
						label="Reason"
						value={reason}
						onChange={(e) => setReason(e.target.value)}
						fullWidth
						autoFocus
						sx={{ mt: 1 }}
					/>
					{suspend.error && <Alert severity="error">{suspend.error.message}</Alert>}
				</DialogContent>
				<DialogActions>
					<Button onClick={() => setSuspending(false)}>Cancel</Button>
					<GradedAction calls="principals/suspend" action={`Suspend ${principal.name}`}>
						<Button
							color="warning"
							variant="contained"
							disabled={suspend.pending || reason.trim() === ""}
							onClick={() => suspend.run({ id: principal.id, reason })}
						>
							Suspend
						</Button>
					</GradedAction>
				</DialogActions>
			</Dialog>
		</Stack>
	);
}

function Credentials({ detail, reload }: { detail: Detail; reload: () => void }) {
	const { principal, credentials } = detail;
	const canWrite = useCan("principals", "write");
	const [adding, setAdding] = useState(false);
	const [minted, setMinted] = useState<string | null>(null);
	const revoke = useAccessChange("principals", "revoke_credential", reload);
	const kinds = CREDENTIAL_KINDS[principal.kind] ?? [];

	return (
		<Paper variant="outlined">
			<Stack direction="row" sx={{ p: 2, alignItems: "center", justifyContent: "space-between" }}>
				<Typography variant="subtitle2">Credentials</Typography>
				{canWrite && kinds.length > 0 && (
					<GradedAction opens="principals/add_credential" action="Add a credential">
						<Button size="small" onClick={() => setAdding(true)}>
							Add credential
						</Button>
					</GradedAction>
				)}
			</Stack>
			<Table size="small" aria-label="Credentials">
				<TableBody>
					{credentials.map((credential) => (
						<TableRow key={credential.id} aria-label={credential.kind}>
							<TableCell>
								{credential.kind.replace(/_/g, " ")}
								{credential.name && (
									<Typography variant="caption" color="text.secondary" component="div">
										{credential.name}
									</Typography>
								)}
							</TableCell>
							<TableCell sx={mono}>{describe(credential)}</TableCell>
							<TableCell>
								{credential.last_matched_at ? (
									<>
										matched <TimeAgo timestamp={credential.last_matched_at} />
									</>
								) : (
									"never matched"
								)}
							</TableCell>
							<TableCell align="right">
								{credential.revoked_at ? (
									<Chip
										size="small"
										color="warning"
										label={`Revoked${credential.revoked_by ? ` by ${credential.revoked_by}` : ""}`}
									/>
								) : (
									canWrite && (
										<GradedAction
											calls="principals/revoke_credential"
											action={`Revoke ${credential.kind.replace(/_/g, " ")} of ${principal.name}`}
										>
											<Button
												size="small"
												color="error"
												onClick={() => revoke.run({ id: credential.id })}
											>
												Revoke
											</Button>
										</GradedAction>
									)
								)}
							</TableCell>
						</TableRow>
					))}
				</TableBody>
			</Table>
			{revoke.error && <Alert severity="error">{revoke.error.message}</Alert>}
			{revoke.dialog}
			<AddCredentialDialog
				open={adding}
				principalId={principal.id}
				kinds={kinds}
				onClose={() => setAdding(false)}
				onAdded={(secret) => {
					setAdding(false);
					setMinted(secret);
					reload();
				}}
			/>
			<Dialog open={minted !== null} onClose={() => setMinted(null)}>
				<DialogTitle>Bearer token</DialogTitle>
				<DialogContent>
					<Typography variant="body2" sx={{ mb: 1 }}>
						This is the only time the token is shown.
					</Typography>
					<Typography sx={{ ...mono, wordBreak: "break-all" }}>{minted}</Typography>
				</DialogContent>
				<DialogActions>
					<Button
						onClick={() => minted && navigator.clipboard.writeText(minted)}
					>
						Copy
					</Button>
					<Button variant="contained" onClick={() => setMinted(null)}>
						Done
					</Button>
				</DialogActions>
			</Dialog>
		</Paper>
	);
}

function AddCredentialDialog({
	open,
	principalId,
	kinds,
	onClose,
	onAdded,
}: {
	open: boolean;
	principalId: string;
	kinds: Array<[string, string]>;
	onClose: () => void;
	onAdded: (secret: string | null) => void;
}) {
	const [kind, setKind] = useState(kinds[0]?.[0] ?? "");
	const [fields, setFields] = useState<Record<string, string>>({});
	const add = useApiAction("principals", "add_credential");
	const set = (key: string) => (e: { target: { value: string } }) =>
		setFields({ ...fields, [key]: e.target.value });
	const text = (key: string, label: string) => (
		<TextField key={key} label={label} value={fields[key] ?? ""} onChange={set(key)} />
	);
	const submit = async () => {
		const added = (await add.call({
			principal_id: principalId,
			name: fields.name || null,
			credential: { kind, ...fields, name: undefined },
		})) as { secret?: string | null };
		setFields({});
		onAdded(added.secret ?? null);
	};
	return (
		<Dialog open={open} onClose={onClose} fullWidth maxWidth="xs">
			<DialogTitle>Add credential</DialogTitle>
			<DialogContent>
				<Stack spacing={2} sx={{ pt: 1 }}>
					<TextField select label="Kind" value={kind} onChange={(e) => setKind(e.target.value)}>
						{kinds.map(([value, label]) => (
							<MenuItem key={value} value={value}>
								{label}
							</MenuItem>
						))}
					</TextField>
					{text("name", "Name (optional)")}
					{kind === "tailnet_node" && text("node_id", "Node ID")}
					{kind === "tailnet_tag" && text("tag", "Tag, such as tag:server")}
					{kind === "enrolled_key" && text("key_data", "Public key (base64, PublicKeyInfo)")}
					{kind === "github_actions" && (
						<>
							{text("repository", "Repository, owner/name")}
							{text("workflow_file", "Workflow file, such as .github/workflows/release.yml")}
							{text("environment", "Environment (optional)")}
						</>
					)}
					{add.error && <Alert severity="error">{add.error.message}</Alert>}
				</Stack>
			</DialogContent>
			<DialogActions>
				<Button onClick={onClose}>Cancel</Button>
				<GradedAction calls="principals/add_credential" action="Add a credential">
					<Button variant="contained" disabled={add.pending || kind === ""} onClick={submit}>
						Add
					</Button>
				</GradedAction>
			</DialogActions>
		</Dialog>
	);
}

function Roles({ detail, reload }: { detail: Detail; reload: () => void }) {
	const { principal, direct, effective } = detail;
	const canWrite = useCan("principals", "write");
	const [adding, setAdding] = useState(false);
	const end = useAccessChange("principals", "end_holding", reload);
	return (
		<Paper variant="outlined">
			<Stack direction="row" sx={{ p: 2, alignItems: "center", justifyContent: "space-between" }}>
				<Typography variant="subtitle2">Roles</Typography>
				{canWrite && (
					<GradedAction opens="principals/give_role" action="Give a role">
						<Button size="small" onClick={() => setAdding(true)}>
							Add role
						</Button>
					</GradedAction>
				)}
			</Stack>
			<Table size="small" aria-label="Roles">
				<TableBody>
					{effective.roles.map((held) => {
						const holding =
							held.how === "direct"
								? direct.find((d) => d.holding.id === held.holding_id)
								: undefined;
						return (
							<TableRow key={`${held.role_id}-${held.how}-${"grant_id" in held ? held.grant_id : ""}`}>
								<TableCell>{held.role_name}</TableCell>
								<TableCell>
									<HowChip how={held} />
									{held.how === "direct" && held.ends_at && (
										<Typography variant="caption" component="div">
											ends <TimeAgo timestamp={held.ends_at} />
										</Typography>
									)}
									{held.how === "direct" && held.reason && (
										<Typography variant="caption" color="text.secondary" component="div">
											{held.reason}
										</Typography>
									)}
								</TableCell>
								<TableCell align="right">
									{holding && canWrite && (
										<GradedAction
											calls="principals/end_holding"
											action={`End ${held.role_name} for ${principal.name}`}
										>
											<Button
												size="small"
												color="error"
												onClick={() => end.run({ holding_id: holding.holding.id })}
											>
												End
											</Button>
										</GradedAction>
									)}
								</TableCell>
							</TableRow>
						);
					})}
				</TableBody>
			</Table>
			{end.error && <Alert severity="error">{end.error.message}</Alert>}
			{end.dialog}
			<GiveRoleDialog
				open={adding}
				principalId={principal.id}
				onClose={() => setAdding(false)}
				onGiven={() => {
					setAdding(false);
					reload();
				}}
			/>
		</Paper>
	);
}

function GiveRoleDialog({
	open,
	principalId,
	onClose,
	onGiven,
}: {
	open: boolean;
	principalId: string;
	onClose: () => void;
	onGiven: () => void;
}) {
	const roles = useApi("roles", "list");
	const [roleId, setRoleId] = useState("");
	const [ends, setEnds] = useState("");
	const [reason, setReason] = useState("");
	const give = useApiAction("principals", "give_role");
	const submit = async () => {
		await give.call({
			principal_id: principalId,
			role_id: roleId,
			ends_at: ends ? new Date(ends).toISOString() : null,
			reason: reason || null,
		});
		setRoleId("");
		setEnds("");
		setReason("");
		onGiven();
	};
	return (
		<Dialog open={open} onClose={onClose} fullWidth maxWidth="xs">
			<DialogTitle>Add role</DialogTitle>
			<DialogContent>
				<Stack spacing={2} sx={{ pt: 1 }}>
					<TextField select label="Role" value={roleId} onChange={(e) => setRoleId(e.target.value)}>
						{roles.status === "ok" &&
							roles.data.map((row) => (
								<MenuItem key={row.role.id} value={row.role.id}>
									{row.role.name}
								</MenuItem>
							))}
					</TextField>
					<TextField
						type="date"
						label="Ends (optional)"
						value={ends}
						onChange={(e) => setEnds(e.target.value)}
						slotProps={{ inputLabel: { shrink: true } }}
					/>
					<TextField label="Reason (optional)" value={reason} onChange={(e) => setReason(e.target.value)} />
					{give.error && <Alert severity="error">{give.error.message}</Alert>}
				</Stack>
			</DialogContent>
			<DialogActions>
				<Button onClick={onClose}>Cancel</Button>
				<GradedAction calls="principals/give_role" action="Give a role">
					<Button variant="contained" disabled={give.pending || roleId === ""} onClick={submit}>
						Add
					</Button>
				</GradedAction>
			</DialogActions>
		</Dialog>
	);
}
