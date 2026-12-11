import type {
	ModrinthProjectFull,
	ModrinthSearchResult,
	ModrinthVersion,
	ModrinthVersionFull,
} from "#lib/types/types.js";
import { invokeMarketOrFallback, invokeWithFallback } from "./invoke";

export async function searchModrinth(
	query: string,
	loader: string,
	gameVersion?: string,
	category: string | null = null,
	index: string = "downloads",
	limit: number = 24,
	offset: number = 0,
	projectType: string = "mod",
	signal?: AbortSignal,
): Promise<ModrinthSearchResult | null> {
	return (
		(await invokeMarketOrFallback<ModrinthSearchResult>(
			"search_modrinth",
			{
				query,
				loader,
				gameVersion: gameVersion || null,
				category,
				index,
				limit,
				offset,
				projectType,
			},
			signal,
		)) ?? null
	);
}

export async function getModrinthProjectVersions(
	projectId: string,
	loader?: string,
	gameVersion?: string,
	signal?: AbortSignal,
): Promise<ModrinthVersion[]> {
	return (
		(await invokeMarketOrFallback<ModrinthVersion[]>(
			"get_modrinth_project_versions",
			{
				projectId,
				loader: loader || null,
				gameVersion: gameVersion || null,
			},
			signal,
		)) ?? []
	);
}

export async function getModrinthProject(
	projectId: string,
	signal?: AbortSignal,
): Promise<ModrinthProjectFull | null> {
	return (
		(await invokeMarketOrFallback<ModrinthProjectFull>(
			"get_modrinth_project",
			{
				projectId,
			},
			signal,
		)) ?? null
	);
}

export async function getModrinthVersionsByHashes(
	hashes: string[],
	algorithm: "sha1" | "sha512" = "sha1",
): Promise<Record<string, ModrinthVersionFull> | null> {
	return (
		(await invokeWithFallback<Record<string, ModrinthVersionFull>>(
			"get_modrinth_versions_by_hashes",
			{ hashes, algorithm },
		)) ?? null
	);
}

export async function downloadMrpack(
	url: string,
	versionId: string,
): Promise<string | null> {
	return (
		(await invokeWithFallback<string>("download_mrpack", {
			url,
			versionId,
		})) ?? null
	);
}
