import { invoke } from "@tauri-apps/api/core";
import type { ModDto } from "#lib/types/types.js";
import { invokeThrowing, invokeVoid, invokeWithFallback } from "./invoke";

export async function getInstanceMods(
	id: string,
	includeIcons = true,
): Promise<ModDto[]> {
	return invoke<ModDto[]>("get_instance_mods", { id, includeIcons });
}

export interface ModIconRequest {
	filename: string;
	revision: string;
}
export interface ModIconResult extends ModIconRequest {
	icon: string | null;
}
export function getInstanceModIcons(
	id: string,
	files: ModIconRequest[],
): Promise<ModIconResult[]> {
	return invoke("get_instance_mod_icons", { id, files });
}

export async function toggleInstanceMod(
	id: string,
	filename: string,
	enable: boolean,
	strict = false,
): Promise<void> {
	if (strict) return invoke("toggle_instance_mod", { id, filename, enable });
	return invokeVoid("toggle_instance_mod", { id, filename, enable });
}

export async function getInstanceResourcePacks(id: string): Promise<ModDto[]> {
	return (
		(await invokeWithFallback<ModDto[]>("get_instance_resourcepacks", {
			id,
		})) ?? []
	);
}

export async function getInstanceShaderPacks(
	instanceId: string,
): Promise<ModDto[]> {
	return (
		(await invokeWithFallback<ModDto[]>("get_instance_shaderpacks", {
			id: instanceId,
		})) ?? []
	);
}

export async function deleteInstanceFile(
	id: string,
	subDir: string,
	filename: string,
	strict = false,
): Promise<void> {
	if (strict) return invoke("delete_instance_file", { id, subDir, filename });
	return invokeVoid("delete_instance_file", { id, subDir, filename });
}

export async function addInstanceFile(
	id: string,
	subDir: string,
	sourcePath: string,
	overwrite = true,
): Promise<void> {
	if (!overwrite)
		return invoke("add_instance_file", {
			id,
			subDir,
			sourcePath,
			overwrite,
		});
	return invokeThrowing("add_instance_file", { id, subDir, sourcePath });
}

export interface ModDownloadInfo {
	source?: "modrinth" | "curseforge";
	url: string;
	filename: string;
	projectTitle?: string;
	iconUrl?: string;
	project_id?: string;
	version_id?: string;
	headers?: Record<string, string>;
}

export async function downloadMods(
	instanceId: string,
	mods: ModDownloadInfo[],
): Promise<void> {
	return invokeThrowing("download_mods", { instanceId, mods });
}

export async function downloadResourcePacks(
	instanceId: string,
	packs: ModDownloadInfo[],
): Promise<void> {
	return invokeThrowing("download_resourcepacks", { instanceId, packs });
}

export async function downloadShaderPacks(
	instanceId: string,
	packs: ModDownloadInfo[],
): Promise<void> {
	return invokeThrowing("download_shaderpacks", { instanceId, packs });
}
