import { IconButton, Snackbar, Tooltip } from "@mui/material";
import HomeIcon from "@mui/icons-material/Home";
import HomeOutlinedIcon from "@mui/icons-material/HomeOutlined";
import { useState } from "react";
import { useLocation } from "react-router-dom";
import { useHomepage } from "../hooks/useHomepage";

/** A path with any trailing `/` taken off, which names the same page. */
function samePage(path: string | null | undefined): string | null | undefined {
	return path == null ? path : path.replace(/\/+$/, "") || "/";
}

/**
 * The home toggle beside the Canopy mark: faint at rest, filled and stronger
 * on the person's homepage, full strength under the pointer. It chooses the
 * current page as the homepage, or clears the choice on the chosen page; on a
 * page that is home only by default it shows on and does nothing.
 *
 * Choosing a homepage is the person's own preference, so it needs no raised
 * mode. spec: HOME
 */
export function HomeToggle() {
	const { pathname } = useLocation();
	const homepage = useHomepage();
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);

	const loaded = homepage.effective !== undefined;
	const here = samePage(pathname);
	const on = samePage(homepage.effective) === here;
	const chosen = samePage(homepage.chosen) === here;
	const label = !loaded
		? homepage.error
			? "Couldn't load your homepage. Retrying."
			: "Homepage"
		: !on
			? "Make this my homepage"
			: chosen
				? "Clear my homepage"
				: "This is your default homepage";

	const activate = async () => {
		if (!loaded || busy || (on && !chosen)) return;
		setBusy(true);
		try {
			if (chosen) await homepage.clear();
			else await homepage.set(pathname);
		} catch (err) {
			setError(err instanceof Error ? err.message : String(err));
		} finally {
			setBusy(false);
		}
	};

	return (
		<>
			<Tooltip title={label}>
				{/* The span keeps the tooltip working while the button is disabled. */}
				<span>
					<IconButton
						size="small"
						aria-label={label}
						aria-pressed={on}
						disabled={!loaded}
						onClick={activate}
						sx={{
							color: "text.primary",
							opacity: on ? 0.6 : 0.2,
							"&:hover, &:focus-visible": { opacity: 1 },
							"&.Mui-disabled": { color: "text.primary" },
						}}
					>
						{on ? (
							<HomeIcon fontSize="small" />
						) : (
							<HomeOutlinedIcon fontSize="small" />
						)}
					</IconButton>
				</span>
			</Tooltip>
			<Snackbar
				open={error !== null}
				autoHideDuration={5000}
				onClose={() => setError(null)}
				message={`Couldn't change your homepage: ${error ?? ""}`}
			/>
		</>
	);
}
