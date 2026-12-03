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
	LinearProgress,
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
import { Fragment, useEffect, useMemo, useState } from "react";
import { Link as RouterLink, useNavigate, useParams } from "react-router-dom";
import { useApi, useApiAction } from "../../api";
import { GradedAction } from "../../components/GradedAction";
import { useCan } from "../../hooks/usePermissions";
import { usePageTitle } from "../../hooks/usePageTitle";
import NotFound from "../NotFound";
import { HowChip, mono, useAccessChange, useCatalogue } from "./shared";

/** The roles, with who holds each and a summary of what each allows.
 * spec: ACCROL#roles */
export function RolesList() {
	usePageTitle("Roles");
	const canRead = useCan("roles", "read");
	if (!canRead) return <NotFound />;
	return <ListPage />;
}

function ListPage() {
	const read = useApi("roles", "list");
	const canWrite = useCan("roles", "write");
	const [creating, setCreating] = useState(false);
	const [name, setName] = useState("");
	const navigate = useNavigate();
	const create = useApiAction("roles", "create");
	if (read.status === "loading" || read.status === "idle") return <LinearProgress />;
	if (read.status === "error") return <Alert severity="error">{read.error.message}</Alert>;
	return (
		<Stack spacing={2}>
			{canWrite && (
				<Box>
					<GradedAction opens="roles/create" action="Create a role">
						<Button startIcon={<AddIcon />} variant="contained" onClick={() => setCreating(true)}>
							Create role
						</Button>
					</GradedAction>
				</Box>
			)}
			<Paper variant="outlined">
				<Table aria-label="Roles">
					<TableHead>
						<TableRow>
							<TableCell>Role</TableCell>
							<TableCell>Members</TableCell>
							<TableCell>Allows</TableCell>
						</TableRow>
					</TableHead>
					<TableBody>
						{read.data.map((row) => (
							<TableRow key={row.role.id} aria-label={row.role.name}>
								<TableCell>
									<Typography
										component={RouterLink}
										to={`/settings/access/roles/${row.role.id}`}
										variant="body2"
										sx={{ ...mono, textDecoration: "none" }}
									>
										{row.role.name}
									</Typography>
									{row.role.suspended_at && (
										<Chip size="small" color="warning" label="Suspended" sx={{ ml: 1 }} />
									)}
								</TableCell>
								<TableCell>
									{row.direct} direct, {row.through_grants} through grants
								</TableCell>
								<TableCell>
									{row.permissions.length} permission{row.permissions.length === 1 ? "" : "s"}
								</TableCell>
							</TableRow>
						))}
					</TableBody>
				</Table>
			</Paper>
			<Dialog open={creating} onClose={() => setCreating(false)} fullWidth maxWidth="xs">
				<DialogTitle>Create role</DialogTitle>
				<DialogContent>
					<TextField
						label="Name"
						value={name}
						onChange={(e) => setName(e.target.value)}
						fullWidth
						autoFocus
						sx={{ mt: 1 }}
					/>
					{create.error && <Alert severity="error">{create.error.message}</Alert>}
				</DialogContent>
				<DialogActions>
					<Button onClick={() => setCreating(false)}>Cancel</Button>
					<GradedAction calls="roles/create" action="Create a role">
						<Button
							variant="contained"
							disabled={create.pending || name.trim() === ""}
							onClick={async () => {
								const role = (await create.call({ name, permissions: [] })) as { id: string };
								navigate(`/settings/access/roles/${role.id}`);
							}}
						>
							Create
						</Button>
					</GradedAction>
				</DialogActions>
			</Dialog>
		</Stack>
	);
}

/** A role: its permissions as a matrix of the catalogue, and its members.
 * spec: ACCROL#roles */
export function RoleDetail() {
	const canRead = useCan("roles", "read");
	if (!canRead) return <NotFound />;
	return <DetailPage />;
}

function DetailPage() {
	const { id = "" } = useParams<{ id: string }>();
	const read = useApi("roles", "get", { id }, [id]);
	const catalogue = useCatalogue();
	const canWrite = useCan("roles", "write");
	const navigate = useNavigate();
	const [name, setName] = useState("");
	const [held, setHeld] = useState<Set<string>>(new Set());
	const [suspending, setSuspending] = useState(false);
	const [reason, setReason] = useState("");
	const resume = useApiAction("roles", "resume");
	usePageTitle(read.status === "ok" ? read.data.role.name : "Role");

	const loaded = read.status === "ok" ? read.data : undefined;
	useEffect(() => {
		if (loaded) {
			setName(loaded.role.name);
			setHeld(new Set(loaded.permissions.map((p) => `${p.noun}:${p.verb}`)));
		}
	}, [loaded]);

	const update = useAccessChange("roles", "update", () => read.status === "ok" && read.reload());
	const suspend = useAccessChange("roles", "suspend", () => {
		setSuspending(false);
		if (read.status === "ok") read.reload();
	});
	const remove = useAccessChange("roles", "delete", () => navigate("/settings/access/roles"));

	const sections = useMemo(() => {
		const out = new Map<string, NonNullable<typeof catalogue>>();
		for (const noun of catalogue ?? []) {
			out.set(noun.section_label, [...(out.get(noun.section_label) ?? []), noun]);
		}
		return [...out.entries()];
	}, [catalogue]);

	if (read.status === "loading" || read.status === "idle") return <LinearProgress />;
	if (read.status === "error") return <Alert severity="error">{read.error.message}</Alert>;
	const { role, members } = read.data;

	const toggle = (noun: string, verb: string) => {
		const next = new Set(held);
		const key = `${noun}:${verb}`;
		if (next.has(key)) next.delete(key);
		else next.add(key);
		setHeld(next);
	};

	return (
		<Stack spacing={3}>
			<Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
				<TextField
					label="Name"
					size="small"
					value={name}
					onChange={(e) => setName(e.target.value)}
					disabled={!canWrite}
				/>
				{role.suspended_at && (
					<Chip color="warning" label={`Suspended: ${role.suspended_reason}`} />
				)}
			</Stack>
			<Paper variant="outlined">
				<Table size="small" aria-label="Permissions">
					<TableHead>
						<TableRow>
							<TableCell>Noun</TableCell>
							<TableCell align="center">Read</TableCell>
							<TableCell align="center">Write</TableCell>
						</TableRow>
					</TableHead>
					<TableBody>
						{sections.map(([section, nouns]) => (
							<Fragment key={section}>
								<TableRow>
									<TableCell colSpan={3} sx={{ fontWeight: 500 }}>
										{section}
									</TableCell>
								</TableRow>
								{nouns.map((noun) => (
									<TableRow key={noun.noun} aria-label={noun.label}>
										<TableCell>{noun.label}</TableCell>
										{(["read", "write"] as const).map((verb) => (
											<TableCell key={verb} align="center">
												{noun.verbs.includes(verb) && (
													<Checkbox
														size="small"
														checked={held.has(`${noun.noun}:${verb}`)}
														disabled={!canWrite}
														onChange={() => toggle(noun.noun, verb)}
														slotProps={{
															input: { "aria-label": `${verb} ${noun.label}` },
														}}
													/>
												)}
											</TableCell>
										))}
									</TableRow>
								))}
							</Fragment>
						))}
					</TableBody>
				</Table>
			</Paper>
			{canWrite && (
				<Stack direction="row" spacing={1}>
					<GradedAction calls="roles/update" action={`Save ${role.name}`}>
						<Button
							variant="contained"
							disabled={update.pending}
							onClick={() =>
								update.run({
									id: role.id,
									name,
									permissions: [...held].map((key) => {
										const [noun, verb] = key.split(":");
										return { noun, verb };
									}),
								})
							}
						>
							Save
						</Button>
					</GradedAction>
					{role.suspended_at ? (
						<GradedAction calls="roles/resume" action={`Resume ${role.name}`}>
							<Button
								onClick={async () => {
									await resume.call({ id: role.id });
									read.reload();
								}}
							>
								Resume
							</Button>
						</GradedAction>
					) : (
						<GradedAction opens="roles/suspend" action={`Suspend ${role.name}`}>
							<Button color="warning" onClick={() => setSuspending(true)}>
								Suspend
							</Button>
						</GradedAction>
					)}
					<GradedAction calls="roles/delete" action={`Delete ${role.name}`}>
						<Button color="error" onClick={() => remove.run({ id: role.id })}>
							Delete
						</Button>
					</GradedAction>
				</Stack>
			)}
			{update.error && <Alert severity="error">{update.error.message}</Alert>}
			{remove.error && <Alert severity="error">{remove.error.message}</Alert>}
			{update.dialog}
			{remove.dialog}
			{suspend.dialog}
			<Paper variant="outlined">
				<Typography variant="subtitle2" sx={{ p: 2, pb: 0 }}>
					Members
				</Typography>
				<Table size="small" aria-label="Members">
					<TableBody>
						{members.map((member) => (
							<TableRow key={`${member.principal_id}-${member.how}-${"grant_id" in member ? member.grant_id : ""}`}>
								<TableCell>
									<Typography
										component={RouterLink}
										to={`/settings/access/principals/${member.principal_id}`}
										variant="body2"
										sx={{ ...mono, textDecoration: "none" }}
									>
										{member.name}
									</Typography>
									{member.suspended && <Chip size="small" color="error" label="Suspended" sx={{ ml: 1 }} />}
								</TableCell>
								<TableCell>
									<HowChip how={member} />
								</TableCell>
							</TableRow>
						))}
					</TableBody>
				</Table>
			</Paper>
			<Dialog open={suspending} onClose={() => setSuspending(false)} fullWidth maxWidth="xs">
				<DialogTitle>Suspend {role.name}</DialogTitle>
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
					<GradedAction calls="roles/suspend" action={`Suspend ${role.name}`}>
						<Button
							color="warning"
							variant="contained"
							disabled={suspend.pending || reason.trim() === ""}
							onClick={() => suspend.run({ id: role.id, reason })}
						>
							Suspend
						</Button>
					</GradedAction>
				</DialogActions>
			</Dialog>
		</Stack>
	);
}
