import {
	Alert,
	AlertTitle,
	LinearProgress,
	Paper,
	Stack,
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableRow,
	Typography,
} from "@mui/material";
import { useApi } from "../api";

/// The managed DNS zones Canopy is configured with, so an operator can check
/// the configuration Canopy was provisioned with and see which domains a group
/// can be given.
// spec: DOM#presentation
export default function DnsZones() {
	const configuration = useApi("domains", "zones", {}, []);

	if (configuration.status === "loading" || configuration.status === "idle") {
		return (
			<Paper variant="outlined" sx={{ p: 2 }}>
				<Heading />
				<LinearProgress />
			</Paper>
		);
	}
	if (configuration.status === "error") {
		return (
			<Paper variant="outlined" sx={{ p: 2 }}>
				<Heading />
				<Alert severity="error">{configuration.error.message}</Alert>
			</Paper>
		);
	}

	const { zones, problem } = configuration.data;
	const anyRole = zones.some((zone) => zone.role_arn);
	const mono = { fontFamily: "monospace", wordBreak: "break-all" } as const;

	return (
		<Paper variant="outlined" sx={{ p: 2 }}>
			<Heading />
			<Stack spacing={2}>
				{problem ? (
					<Alert severity="error">
						<AlertTitle>Canopy cannot read its DNS zone configuration</AlertTitle>
						{problem}
					</Alert>
				) : zones.length === 0 ? (
					<Alert severity="info">
						<AlertTitle>No DNS zones configured</AlertTitle>
						No domain can be claimed for a group. Zones are set by the
						infrastructure that provisions Canopy.
					</Alert>
				) : (
					<Table size="small">
						<TableHead>
							<TableRow>
								<TableCell>Apex</TableCell>
								<TableCell>Provider zone ID</TableCell>
								{anyRole && <TableCell>Role</TableCell>}
							</TableRow>
						</TableHead>
						<TableBody>
							{zones.map((zone) => (
								<TableRow key={zone.apex}>
									<TableCell>{zone.apex}</TableCell>
									<TableCell sx={mono}>{zone.provider_zone_id}</TableCell>
									{anyRole && (
										<TableCell sx={zone.role_arn ? mono : undefined}>
											{zone.role_arn ?? (
												<Typography variant="body2" color="text.secondary">
													Canopy's own
												</Typography>
											)}
										</TableCell>
									)}
								</TableRow>
							))}
						</TableBody>
					</Table>
				)}
			</Stack>
		</Paper>
	);
}

function Heading() {
	return (
		<Typography variant="h6" component="h2" gutterBottom>
			DNS zones
		</Typography>
	);
}
