import { invoke } from "@tauri-apps/api/core";
import type { InstanceDto, InstanceImportPlan } from "#lib/types/types.js";
import { showErrorParsed } from "#lib/state/state.svelte.js";
import { invokeWithFallback } from "./invoke";

export async function detectInstanceZip(
	path: string,
): Promise<InstanceImportPlan | null> {
	return (
		(await invokeWithFallback<InstanceImportPlan>("detect_instance_zip", {
			path,
		})) ?? null
	);
}

export async function importInstanceZip(
	previewToken: string,
	name: string,
	callback?: () => void,
	onError?: (err: unknown) => void,
): Promise<InstanceDto | null> {
	try {
		const result = await invoke<InstanceDto>("import_instance_zip", {
			previewToken,
			name,
		});
		callback?.();
		return result;
	} catch (err) {
		showErrorParsed(err);
		onError?.(err);
		return null;
	}
}

export async function cancelInstanceImport(
	previewToken: string,
): Promise<void> {
	try {
		await invoke("cancel_instance_import", { previewToken });
	} catch (err) {
		console.error("Error cancelando preview de importación:", err);
	}
}
