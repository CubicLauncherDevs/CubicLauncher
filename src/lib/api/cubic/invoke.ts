import { invoke } from "@tauri-apps/api/core";
import { invokeMarket } from "../marketRequest";
import { showErrorParsed } from "#lib/state/state.svelte.js";

export async function invokeWithFallback<T>(
	cmd: string,
	args?: Record<string, unknown> | null,
	fallback?: T,
): Promise<T | undefined> {
	try {
		return await invoke<T>(cmd, args ?? {});
	} catch (err) {
		showErrorParsed(err);
		return fallback;
	}
}

export function invokeMarketOrFallback<T>(
	command: string,
	args: Record<string, unknown>,
	signal?: AbortSignal,
): Promise<T | undefined> {
	return signal
		? invokeMarket<T>(command, args, signal)
		: invokeWithFallback<T>(command, args);
}

export async function invokeWithCallback(
	cmd: string,
	args?: Record<string, unknown> | null,
	callback?: () => void,
	onError?: (err: unknown) => void,
): Promise<void> {
	try {
		await invoke(cmd, args ?? {});
		callback?.();
	} catch (err) {
		showErrorParsed(err);
		onError?.(err);
	}
}

export async function invokeVoid(
	cmd: string,
	args?: Record<string, unknown> | null,
): Promise<void> {
	try {
		await invoke(cmd, args ?? {});
	} catch (err) {
		showErrorParsed(err);
	}
}

export async function invokeThrowing(
	cmd: string,
	args?: Record<string, unknown> | null,
): Promise<void> {
	try {
		await invoke(cmd, args ?? {});
	} catch (err) {
		showErrorParsed(err);
		throw err;
	}
}

export async function invokeThrowingSilent(
	cmd: string,
	args?: Record<string, unknown> | null,
): Promise<void> {
	await invoke(cmd, args ?? {});
}
