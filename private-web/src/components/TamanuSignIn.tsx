import LoginIcon from "@mui/icons-material/Login";
import { Box, Button, Typography } from "@mui/material";
import { type ReactNode, useState } from "react";

import { ApiError, callApi } from "../api";
import type { SignInOffer } from "../types";
import { useAccessLevel } from "../hooks/useIsAdmin";
import ActionButton from "./ActionButton";

/// Set to `1` in a browser's local storage to offer sign-in where everything
/// else holds but no source declares the Tamanu accepts sign-in tokens, for
/// testing a Tamanu and agent before their reporter says so.
/// spec: TSI#sign-in-offer
export const DEV_MODE_KEY = "canopy:dev:tamanu-sign-in";

function devMode(): boolean {
	try {
		return localStorage.getItem(DEV_MODE_KEY) === "1";
	} catch {
		return false;
	}
}

/// Whether sign-in is shown for `offer`: to a caller at the PM level or above,
/// where a source declares the Tamanu accepts tokens, or anywhere a token can
/// be issued in a browser set for testing. The projects view and an
/// application's page are read by every level, but only a PM can be issued a
/// token, so below that the control is left out rather than refused on click.
/// spec: ACC#reporting-permissions-to-a-caller, TSI#sign-in-offer
export function useShownOffer(): (offer: SignInOffer | null | undefined) => boolean {
	const level = useAccessLevel();
	const atLevel = level === "pm" || level === "admin";
	return (offer) => atLevel && !!offer && (offer.declared || devMode());
}

function why(err: unknown): string {
	if (err instanceof ApiError) {
		if (err.status === 429) return "Too many sign-ins, try again shortly";
		const problem = err.detail as { title?: unknown } | null;
		if (problem && typeof problem.title === "string") {
			return problem.title;
		}
	}
	return "Sign-in failed";
}

/// Issues a token at the moment of choosing and opens the Tamanu's sign-in
/// address in a new tab, or says why not.
/// spec: TSI#signing-in
function useSignIn(applicationId: string, offer: SignInOffer) {
	const [pending, setPending] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const signIn = async () => {
		setError(null);
		// Opened within the click: a tab opened once the token has arrived is
		// blocked as a popup. Without one there is nowhere to sign in, so no
		// token is issued.
		const tab = window.open("", "_blank");
		if (!tab) {
			setError("Allow pop-ups to sign in");
			return;
		}
		tab.opener = null;
		setPending(true);
		try {
			const { url } = await callApi("tamanu_sign_in", "issue", {
				application_id: applicationId,
				address: offer.address,
			});
			// Closed while the token was issued: the person has moved on.
			if (!tab.closed) tab.location.href = url;
		} catch (err) {
			tab.close();
			setError(why(err));
		} finally {
			setPending(false);
		}
	};
	return { signIn, pending, error };
}

function Refusal({ error }: { error: string | null }) {
	if (!error) return null;
	return (
		<Typography component="span" variant="caption" color="error" role="alert" sx={{ ml: 1 }}>
			{error}
		</Typography>
	);
}

const SLOT = { width: 28, height: 24, mr: 1, verticalAlign: "middle" } as const;

/// An address in a list, with sign-in in front of it where sign-in is shown.
/// `aligned` keeps the button's space where this address has none, so the
/// addresses in a column line up.
export function SignInBefore({
	applicationId,
	offer,
	aligned,
	children,
}: {
	applicationId: string;
	offer: SignInOffer | null | undefined;
	aligned: boolean;
	children: ReactNode;
}) {
	const shown = useShownOffer();
	if (offer && shown(offer)) {
		return (
			<SignInBeforeShown applicationId={applicationId} offer={offer}>
				{children}
			</SignInBeforeShown>
		);
	}
	return (
		<>
			{aligned && <Box component="span" sx={{ ...SLOT, display: "inline-block" }} />}
			{children}
		</>
	);
}

function SignInBeforeShown({
	applicationId,
	offer,
	children,
}: {
	applicationId: string;
	offer: SignInOffer;
	children: ReactNode;
}) {
	const { signIn, pending, error } = useSignIn(applicationId, offer);
	return (
		<>
			<Button
				variant="contained"
				color="success"
				size="small"
				aria-label="Sign in"
				title="Sign in"
				onClick={signIn}
				disabled={pending}
				disableElevation
				sx={{ ...SLOT, minWidth: 0, p: 0 }}
			>
				<LoginIcon fontSize="small" />
			</Button>
			{children}
			<Refusal error={error} />
		</>
	);
}

/// Sign-in in an application page's row of actions, beside its link.
export function SignInAction({
	applicationId,
	offer,
}: {
	applicationId: string;
	offer: SignInOffer | null | undefined;
}) {
	const shown = useShownOffer();
	if (!offer || !shown(offer)) return null;
	return <SignInActionShown applicationId={applicationId} offer={offer} />;
}

function SignInActionShown({ applicationId, offer }: { applicationId: string; offer: SignInOffer }) {
	const { signIn, pending, error } = useSignIn(applicationId, offer);
	return (
		<>
			<ActionButton
				icon={<LoginIcon />}
				label="Sign in"
				color="success"
				variant="contained"
				onClick={signIn}
				disabled={pending}
			/>
			<Refusal error={error} />
		</>
	);
}
