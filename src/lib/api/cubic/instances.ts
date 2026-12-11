import { invoke } from "@tauri-apps/api/core";
import type { InstanceDto } from "#lib/types/types.js";
import {
	showErrorParsed,
	showJreInstallPrompt,
} from "#lib/state/state.svelte.js";
import { invokeVoid, invokeWithCallback, invokeWithFallback } from "./invoke";

export async function killInstance(
	uuid: string,
	callback?: () => void,
	onError?: (err: unknown) => void,
): Promise<void> {
	return invokeWithCallback("kill_instance", { uuid }, callback, onError);
}

export async function createInstance(
	name: string,
	version: string,
	icon: string | null,
	callback?: (uuid: string) => void,
	onError?: (err: unknown) => void,
): Promise<void> {
	try {
		const uuid = await invoke<string>("create_instance", {
			name,
			version,
			icon,
		});
		callback?.(uuid);
	} catch (err) {
		showErrorParsed(err);
		onError?.(err);
	}
}

export async function pinInstance(
	id: string,
	pinned: boolean,
	callback?: () => void,
	onError?: (err: unknown) => void,
): Promise<void> {
	return invokeWithCallback(
		"pin_instance",
		{ id, pinned },
		callback,
		onError,
	);
}

export async function launchInstance(
	instance: InstanceDto,
	callback?: () => void,
	onError?: (err: unknown) => void,
	serverAddress?: string,
): Promise<void> {
	try {
		await invoke("launch", { instanceId: instance.uuid, serverAddress });
		callback?.();
	} catch (err) {
		const errorStr = err as string;
		try {
			const parsed = JSON.parse(errorStr);
			if (parsed.code === "INST_JRE_MISSING" && parsed.params?.version) {
				const version = parseInt(parsed.params.version, 10);
				if ([8, 17, 21, 25].includes(version)) {
					showJreInstallPrompt(version, instance, serverAddress);
					return;
				}
			}
		} catch {
			// JSON parse failed, fall through
		}
		showErrorParsed(err);
		onError?.(err);
	}
}

export async function openInstanceDir(
	id: string,
	subDir?: string,
): Promise<void> {
	return invokeVoid("open_instance_dir", {
		id,
		subDir: subDir ?? null,
	});
}

export async function exportInstanceZip(
	instanceId: string,
	dest: string,
): Promise<string | null> {
	return (
		(await invokeWithFallback<string>("export_instance_zip", {
			id: instanceId,
			dest,
		})) ?? null
	);
}

export type ShortcutTarget = "desktop" | "applications";

export interface ShortcutEntry {
	target: ShortcutTarget;
	path: string;
	label: string;
}

export async function createInstanceShortcut(
	instanceId: string,
	targets: ShortcutTarget[],
): Promise<string[]> {
	return invoke<string[]>("create_instance_shortcut", {
		instanceId,
		targets,
	});
}

export async function listInstanceShortcuts(
	instanceId: string,
): Promise<ShortcutEntry[]> {
	return invoke<ShortcutEntry[]>("list_instance_shortcuts", { instanceId });
}

export async function deleteInstanceShortcut(
	instanceId: string,
	path: string,
): Promise<void> {
	return invoke("delete_instance_shortcut", { instanceId, path });
}

export async function reinstallVersion(versionId: string): Promise<void> {
	return invokeVoid("reinstall_version", { version: versionId });
}

export async function uploadCustomIcon(
	instanceId: string,
	sourcePath: string,
): Promise<string | null> {
	return (
		(await invokeWithFallback<string>("upload_custom_icon", {
			instanceId,
			sourcePath,
		})) ?? null
	);
}
