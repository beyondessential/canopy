import {
	Alert,
	Box,
	Button,
	Chip,
	IconButton,
	LinearProgress,
	Paper,
	Stack,
	TextField,
	Tooltip,
	Typography,
} from "@mui/material";
import AddIcon from "@mui/icons-material/Add";
import DeleteIcon from "@mui/icons-material/Delete";
import WarningAmberIcon from "@mui/icons-material/WarningAmber";
import { useState } from "react";
import { useApi, useApiAction } from "../api";
import { GradedAction } from "./GradedAction";
import { useIsAdmin } from "../hooks/useIsAdmin";
import TimeAgo from "./TimeAgo";

/// The domains this group controls, on the group detail page. A claim covers
/// every name beneath it and excludes every other group from overlapping it,
/// which is what authorises the group's servers to manage names there.
/// See `database::server_domains` for the matching backend.
// spec: DOM
export default function GroupDomainsSection({ groupId }: { groupId: string }) {
	const isAdmin = useIsAdmin() === true;
	const [tick, setTick] = useState(0);
	const reload = () => setTick((t) => t + 1);

	const domains = useApi(
		"domains",
		"for_group",
		{ server_group_id: groupId },
		[groupId, tick],
	);
	// Only the claim form reads the zones, and only an admin is shown it: a
	// reader below that either has no claims, and the section renders nothing,
	// or has some, and the list stands on its own.
	const zones = useApi("domains", "zones", {}, [isAdmin], { skip: !isAdmin });

	if (domains.status === "loading" || domains.status === "idle") {
		return (
			<Paper variant="outlined" sx={{ p: 2 }}>
				<SectionHeading />
				<LinearProgress />
			</Paper>
		);
	}
	if (domains.status === "error") {
		return (
			<Paper variant="outlined" sx={{ p: 2 }}>
				<SectionHeading />
				<Alert severity="error">{domains.error.message}</Alert>
			</Paper>
		);
	}

	const rows = domains.data;
	const zoneList = zones.status === "ok" ? zones.data.zones : [];

	// Nothing claimed and nothing an operator can do about it: stay out of the
	// way rather than showing an empty box to every reader.
	if (rows.length === 0 && !isAdmin) return null;

	// Nothing claimed and no zone to claim into: the feature isn't in use here,
	// so say nothing at all rather than sitting a standing warning on every
	// group page of a Canopy instance that hasn't been given zones yet.
	// spec: DOM#when-the-zone-configuration-changes
	if (rows.length === 0 && zones.status === "ok" && zoneList.length === 0)
		return null;

	return (
		<Paper variant="outlined" sx={{ p: 2 }}>
			<SectionHeading />
			<Stack spacing={2}>
				{rows.length === 0 ? (
					<Alert severity="info">
						This group controls no domains yet.
					</Alert>
				) : (
					<Stack spacing={1}>
						{rows.map((row) => (
							<DomainRow
								key={row.id}
								id={row.id}
								domain={row.domain}
								zone={row.zone}
								createdAt={row.created_at}
								createdBy={row.created_by}
								isAdmin={isAdmin}
								onChanged={reload}
							/>
						))}
					</Stack>
				)}

				{/* Wait for the zone list before offering the form: an empty
				    list mid-fetch would claim Canopy has no zones at all. */}
				{isAdmin && zones.status === "ok" && (
					<ClaimForm
						groupId={groupId}
						hasZones={zoneList.length > 0}
						onClaimed={reload}
					/>
				)}
			</Stack>
		</Paper>
	);
}

function SectionHeading() {
	return (
		<Typography variant="h6" component="h2" gutterBottom>
			Domains
			<Typography
				component="span"
				variant="body2"
				color="text.secondary"
				sx={{ ml: 1 }}
			>
				— this group controls every name beneath each of these, and no other
				group can claim a name overlapping them.
			</Typography>
		</Typography>
	);
}

function DomainRow({
	id,
	domain,
	zone,
	createdAt,
	createdBy,
	isAdmin,
	onChanged,
}: {
	id: string;
	domain: string;
	zone: string | null;
	createdAt: string;
	createdBy: string | null;
	isAdmin: boolean;
	onChanged: () => void;
}) {
	const release = useApiAction("domains", "release");
	const onRelease = async () => {
		if (
			!window.confirm(
				`Release ${domain}? The group loses control of it and every name beneath it.`,
			)
		)
			return;
		try {
			await release.call({ id });
			onChanged();
		} catch {
			/* surfaced via release.error */
		}
	};

	return (
		<Box>
			<Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
				<Typography variant="body1" sx={{ fontFamily: "monospace" }}>
					{domain}
				</Typography>
				{zone ? (
					<Chip size="small" variant="outlined" label={`zone ${zone}`} />
				) : (
					<Tooltip title="No configured DNS zone covers this domain any more, so Canopy can act on no name beneath it. Restore the zone to Canopy's configuration, or release the claim.">
						<Chip
							size="small"
							color="warning"
							variant="outlined"
							icon={<WarningAmberIcon />}
							label="no matching zone"
						/>
					</Tooltip>
				)}
				<Box sx={{ flex: 1 }} />
				<Typography variant="caption" color="text.secondary">
					claimed <TimeAgo timestamp={createdAt} />
					{createdBy && ` by ${createdBy}`}
				</Typography>
				{isAdmin && (
					<GradedAction
						calls="domains/release"
						action={`Release domain ${domain}`}
					>
						<IconButton
							size="small"
							aria-label={`Release ${domain}`}
							onClick={onRelease}
							disabled={release.pending}
						>
							<DeleteIcon fontSize="small" />
						</IconButton>
					</GradedAction>
				)}
			</Stack>
			{release.error && (
				<Alert severity="error" sx={{ mt: 1 }}>
					{release.error.message}
				</Alert>
			)}
		</Box>
	);
}

function ClaimForm({
	groupId,
	hasZones,
	onClaimed,
}: {
	groupId: string;
	hasZones: boolean;
	onClaimed: () => void;
}) {
	const [domain, setDomain] = useState("");
	const claim = useApiAction("domains", "claim");

	const onSubmit = async (e: React.FormEvent) => {
		e.preventDefault();
		if (domain.trim() === "") return;
		try {
			await claim.call({ server_group_id: groupId, domain: domain.trim() });
			setDomain("");
			onClaimed();
		} catch {
			/* surfaced via claim.error */
		}
	};

	return (
		<Stack spacing={1} component="form" onSubmit={onSubmit}>
			{!hasZones ? (
				<Alert severity="warning">
					Canopy has no managed DNS zones configured, so no domain can be
					claimed. Zones are set by the infrastructure that provisions Canopy.
				</Alert>
			) : (
				<Stack direction="row" spacing={1} sx={{ alignItems: "flex-start" }}>
					<TextField
						label="Domain"
						size="small"
						value={domain}
						onChange={(e) => setDomain(e.target.value)}
						disabled={claim.pending}
						sx={{ flex: 1, maxWidth: 420 }}
					/>
					<GradedAction
						calls="domains/claim"
						action="Claim domain for group"
					>
						<Button
							type="submit"
							variant="outlined"
							startIcon={<AddIcon />}
							disabled={claim.pending || domain.trim() === ""}
						>
							Claim
						</Button>
					</GradedAction>
				</Stack>
			)}
			{claim.error && <Alert severity="error">{claim.error.message}</Alert>}
		</Stack>
	);
}
