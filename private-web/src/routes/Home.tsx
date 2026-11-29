import { useEffect } from "react";
import { Navigate, useLocation, useNavigate } from "react-router-dom";
import { FALLBACK_HOMEPAGE, useHomepage } from "../hooks/useHomepage";

/** Marks the fallback the root opened while the homepage couldn't be read, so
 * {@link HomeFollowUp} can move on once the read answers. */
const AWAITING_HOMEPAGE = "awaitingHomepage";

/** The root: opens the person's homepage. A homepage that names no page opens
 * as any missing page does, through the catch-all route. While the homepage
 * can't be read it opens the status page rather than leave the root blank.
 * spec: HOME */
export function HomeRedirect() {
	const { effective, error } = useHomepage();
	if (effective !== undefined) return <Navigate to={effective} replace />;
	if (error) {
		return (
			<Navigate
				to={FALLBACK_HOMEPAGE}
				replace
				state={{ [AWAITING_HOMEPAGE]: true }}
			/>
		);
	}
	return null;
}

/** Once a homepage read that failed at the root answers, opens the homepage in
 * place of the status page the root fell back to, unless the person has gone
 * elsewhere meanwhile, which leaves the mark behind. Mounted once, inside the
 * router. */
export function HomeFollowUp() {
	const { effective } = useHomepage();
	const location = useLocation();
	const navigate = useNavigate();
	const awaiting =
		(location.state as Record<string, unknown> | null)?.[AWAITING_HOMEPAGE] ===
		true;
	useEffect(() => {
		// Replacing the entry clears the mark even where the homepage is the
		// status page, so a later change of homepage doesn't move them.
		if (awaiting && effective !== undefined) navigate(effective, { replace: true });
	}, [awaiting, effective, navigate]);
	return null;
}
