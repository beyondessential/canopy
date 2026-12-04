import { Alert, AlertTitle, Box, Button } from "@mui/material";
import { usePermissionsStatus } from "../hooks/usePermissions";

/// Shown while the question of what the caller may do has never been answered and its last attempt failed.
/// Without it the failure is invisible: controls beyond reading are simply
/// absent, and an operator who holds them has no way to tell "you can't do
/// this" from "canopy couldn't work out whether you can".
///
/// Only the unresolved case is worth a banner. Once the answer has arrived, the
/// provider keeps that answer sticky, so a later blip changes nothing on screen
/// — and if the answer was stale, the action itself fails loudly with a 403.
export default function PermissionsBanner() {
	const { resolved, error, reload } = usePermissionsStatus();
	if (resolved || !error) return null;

	return (
		<Box sx={{ px: 3, pt: 2 }}>
			<Alert
				severity="warning"
				action={
					<Button color="inherit" size="small" onClick={reload}>
						Retry
					</Button>
				}
			>
				<AlertTitle sx={{ mb: 0 }}>
					Couldn't check your permissions
				</AlertTitle>
				Controls beyond reading are hidden until this succeeds. Retrying
				automatically. ({error.message})
			</Alert>
		</Box>
	);
}
