import { invoke } from "@tauri-apps/api/core";
import type {
	CurseForgeFile,
	CurseForgeModpackInfo,
	CurseForgeProject,
	CurseForgeSearchResult,
} from "#lib/types/types.js";
import { showErrorParsed } from "#lib/state/state.svelte.js";
import { invokeMarketOrFallback, invokeWithFallback } from "./invoke";

export async function searchCurseForge(
	query: string,
	loader: string,
	gameVersion?: string,
	category?: string | null,
	index: string = "popularity",
	limit: number = 24,
	offset: number = 0,
	classId?: number,
	signal?: AbortSignal,
): Promise<CurseForgeSearchResult | null> {
	return (
		(await invokeMarketOrFallback<CurseForgeSearchResult>(
			"search_curseforge",
			{
				query,
				loader,
				gameVersion: gameVersion || null,
				category: category || null,
				index,
				limit,
				offset,
				classId: classId ?? null,
			},
			signal,
		)) ?? null
	);
}

export async function getCurseForgeProject(
	modId: number,
	signal?: AbortSignal,
): Promise<CurseForgeProject | null> {
	return (
		(await invokeMarketOrFallback<CurseForgeProject>(
			"get_curseforge_project",
			{
				modId,
			},
			signal,
		)) ?? null
	);
}

export async function getCurseForgeProjectDescription(
	modId: number,
	signal?: AbortSignal,
): Promise<string | null> {
	return (
		(await invokeMarketOrFallback<string>(
			"get_curseforge_project_description",
			{ modId },
			signal,
		)) ?? null
	);
}

export async function getCurseForgeProjectFiles(
	modId: number,
	loader?: string,
	gameVersion?: string,
	signal?: AbortSignal,
): Promise<CurseForgeFile[]> {
	return (
		(await invokeMarketOrFallback<CurseForgeFile[]>(
			"get_curseforge_project_files",
			{
				modId,
				loader: loader || null,
				gameVersion: gameVersion || null,
			},
			signal,
		)) ?? []
	);
}

export async function getCurseForgeFileDownloadUrl(
	fileId: number,
	fileName: string,
): Promise<string> {
	return invoke<string>("get_curseforge_file_download_url", {
		fileId,
		fileName,
	});
}

export async function searchCurseForgeModpacks(
	query: string,
	loader: string,
	gameVersion?: string,
	category?: string | null,
	index: string = "popularity",
	limit: number = 10,
	offset: number = 0,
): Promise<CurseForgeSearchResult | null> {
	return (
		(await invokeWithFallback<CurseForgeSearchResult>(
			"search_curseforge_modpacks",
			{
				query,
				loader,
				gameVersion: gameVersion || null,
				category: category || null,
				index,
				limit,
				offset,
			},
		)) ?? null
	);
}

export async function downloadCurseForgeModpack(
	url: string,
	fileId: number,
): Promise<string | null> {
	return (
		(await invokeWithFallback<string>("download_curseforge_modpack", {
			url,
			fileId,
		})) ?? null
	);
}

export async function installCurseForgeModpack(
	path: string,
	instanceName: string,
	projectId?: number,
	fileId?: number,
	iconUrl?: string,
	callback?: () => void,
	onError?: (err: unknown) => void,
): Promise<CurseForgeModpackInfo | null> {
	try {
		const result = await invoke<CurseForgeModpackInfo>(
			"install_curseforge_modpack",
			{
				path,
				instanceName,
				projectId: projectId ?? null,
				fileId: fileId ?? null,
				iconUrl: iconUrl ?? null,
			},
		);
		callback?.();
		return result;
	} catch (err) {
		showErrorParsed(err);
		onError?.(err);
		return null;
	}
}
