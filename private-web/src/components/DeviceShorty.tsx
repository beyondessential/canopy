import { Box, Chip, Link as MuiLink, Stack } from "@mui/material";
import { Link as RouterLink } from "react-router-dom";
import type { DeviceInfo } from "../types";
import { KIND_LABEL } from "../routes/access/Principals";

/// What the device is known by, or null when nothing names it yet.
export function deviceName(info: DeviceInfo): string | null {
	const namedKey = info.keys.findLast(
		(k) => k.name && k.name !== "Initial Key",
	);
	return (
		namedKey?.name ||
		info.device.tailscale_node_name ||
		info.tailnet_live?.display_name ||
		info.latest_connection?.ip ||
		null
	);
}

/// How a device reads where all that is known of it is a name, possibly none.
export function deviceLabel(name: string | null | undefined): string {
	return name || "Unnamed device";
}

export function deviceDisplayName(info: DeviceInfo): string {
	return deviceLabel(deviceName(info));
}

export default function DeviceShorty({ device }: { device: DeviceInfo }) {
	const name = deviceDisplayName(device);
	const hasTailnet = device.device.tailscale_node_id != null;
	const hasMtls = device.keys.length > 0;
	return (
		<MuiLink
			component={RouterLink}
			to={`/devices/${device.device.id}`}
			underline="none"
			color="inherit"
			sx={{ display: "block" }}
		>
			<Stack
				direction="row"
				spacing={2}
				sx={(theme) => ({
					p: 1.5,
					border: 1,
					borderColor: "divider",
					borderRadius: 1,
					alignItems: "center",
					transition: theme.transitions.create("background-color"),
					"&:hover": { bgcolor: "action.hover" },
				})}
			>
				<Box sx={{ fontWeight: 500 }}>{name}</Box>
				<Stack
					direction="row"
					spacing={0.5}
					sx={{ ml: "auto", alignItems: "center" }}
				>
					{hasTailnet && (
						<Chip
							size="small"
							variant="outlined"
							color="success"
							label="tailnet"
						/>
					)}
					{hasMtls && (
						<Chip
							size="small"
							variant="outlined"
							label="mTLS"
						/>
					)}
					<Chip
						size="small"
						variant="outlined"
						color="primary"
						label={KIND_LABEL[device.device.kind] ?? device.device.kind}
					/>
					{device.device.roles.map((role) => (
						<Chip key={role} size="small" variant="outlined" label={role} />
					))}
				</Stack>
			</Stack>
		</MuiLink>
	);
}
