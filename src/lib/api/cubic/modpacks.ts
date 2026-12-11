import { invoke } from "@tauri-apps/api/core";
import type { LocalModpackInfo, MrpackInfo } from "#lib/types/types.js";
import { showErrorParsed } from "#lib/state/state.svelte.js";
import { invokeWithFallback } from "./invoke";

export async function parseLocalModpack(
	path: string,
): Promise<LocalModpackInfo | null> {
	return (
		(await invokeWithFallback<LocalModpackInfo>("parse_local_modpack", {
			path,
		})) ?? null
	);
}

export async function installMrpack(
	path: string,
	instanceName: string,
	iconUrl?: string,
	callback?: () => void,
	onError?: (err: unknown) => void,
): Promise<MrpackInfo | null> {
	try {
		const result = await invoke<MrpackInfo>("install_mrpack", {
			path,
			instanceName,
			iconUrl: iconUrl ?? null,
		});
		callback?.();
		return result;
	} catch (err) {
		showErrorParsed(err);
		onError?.(err);
		return null;
	}
}

export async function installMrpackWithUpstream(
	path: string,
	instanceName: string,
	projectId?: string,
	versionId?: string,
	iconUrl?: string,
	callback?: () => void,
	onError?: (err: unknown) => void,
): Promise<MrpackInfo | null> {
	try {
		const result = await invoke<MrpackInfo>("install_mrpack", {
			path,
			instanceName,
			projectId: projectId ?? null,
			modrinthVersionId: versionId ?? null,
			iconUrl: iconUrl ?? null,
		});
		callback?.();
		return result;
	} catch (err) {
		showErrorParsed(err);
		onError?.(err);
		return null;
	}
}
