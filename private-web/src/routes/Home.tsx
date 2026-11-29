import { useEffect, useRef, useState } from "react";
import { Navigate, useLocation, useNavigate } from "react-router-dom";
import { FALLBACK_HOMEPAGE, useHomepage } from "../hooks/useHomepage";

/** Marks the fallback the root opened while the homepage couldn't be read, so
 * {@link HomeFollowUp} can move on once the read answers. */
const AWAITING_HOMEPAGE = "awaitingHomepage";

/** How long the root waits on the homepage read before showing the status
 * page meanwhile. Short enough not to read as a blank page, long enough that a
 * read answering at its usual pace never flashes another page first. */
const ROOT_PATIENCE_MS = 1_000;

/** The root: opens the person's homepage. A homepage that names no page opens
 * as any missing page does, through the catch-all route. While the homepage
 * can't be read, or is slow to, it opens the status page rather than leave the
 * root blank, and {@link HomeFollowUp} moves on once the read answers.
 * spec: HOME */
export function HomeRedirect() {
	const { effective, error } = useHomepage();
	const [waitedOut, setWaitedOut] = useState(false);
	useEffect(() => {
		const id = window.setTimeout(() => setWaitedOut(true), ROOT_PATIENCE_MS);
		return () => window.clearTimeout(id);
	}, []);
	if (effective !== undefined) return <Navigate to={effective} replace />;
	if (error || waitedOut) {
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
 * place of the status page the root fell back to, while the person is still on
 * that landing. Once they have left it, coming Back to it moves them nowhere.
 * Mounted once, inside the router. */
export function HomeFollowUp() {
	const { effective } = useHomepage();
	const location = useLocation();
	const navigate = useNavigate();
	const awaiting =
		(location.state as Record<string, unknown> | null)?.[AWAITING_HOMEPAGE] ===
		true;
	// History entries the follow-up is done with: those it has moved on from,
	// and every one the person has left. The mark stays on an entry in the
	// browser's history, so this is what keeps a Back from acting on it again.
	const done = useRef(new Set<string>());
	const current = useRef<string | null>(null);
	useEffect(() => {
		if (current.current !== null && current.current !== location.key) {
			done.current.add(current.current);
		}
		current.current = location.key;
	}, [location.key]);
	useEffect(() => {
		if (!awaiting || effective === undefined || done.current.has(location.key)) {
			return;
		}
		done.current.add(location.key);
		navigate(effective, { replace: true });
	}, [awaiting, effective, navigate, location.key]);
	return null;
}
