import { invoke } from "@tauri-apps/api/core";
import type {
	FabricGameVersion,
	LoaderCatalogLoader,
	LoaderVersion,
	LoaderVersionCatalog,
} from "#lib/types/types.js";
import { invokeThrowing, invokeWithFallback, invokeVoid } from "./invoke";

export async function getFabricVersions(): Promise<FabricGameVersion[]> {
	return (
		(await invokeWithFallback<FabricGameVersion[]>(
			"get_fabric_versions",
			null,
		)) ?? []
	);
}

export async function getFabricLoaderVersions(
	gameVersion: string,
): Promise<LoaderVersion[]> {
	return (
		(await invokeWithFallback<LoaderVersion[]>(
			"get_fabric_loader_versions",
			{ gameVersion },
		)) ?? []
	);
}

export async function downloadFabric(
	gameVersion: string,
	loaderVersion?: string,
): Promise<string | null> {
	return (
		(await invokeWithFallback<string>("download_fabric", {
			gameVersion,
			loaderVersion: loaderVersion ?? null,
		})) ?? null
	);
}

export async function getLoaderVersionCatalog(
	loader: LoaderCatalogLoader,
	refresh = false,
): Promise<LoaderVersionCatalog> {
	return invoke<LoaderVersionCatalog>("get_loader_version_catalog", {
		loader,
		refresh,
	});
}

export async function downloadOptiFine(
	gameVersion: string,
	optifineVersion: string,
): Promise<void> {
	return invokeThrowing("download_optifine", {
		gameVersion,
		optifineVersion,
	});
}

export async function downloadForge(
	gameVersion: string,
	forgeVersion: string,
): Promise<void> {
	return invokeVoid("download_forge", { gameVersion, forgeVersion });
}

export async function downloadNeoForge(
	gameVersion: string,
	neoforgeVersion: string,
): Promise<string | null> {
	return (
		(await invokeWithFallback<string>("download_neoforge", {
			gameVersion,
			neoforgeVersion,
		})) ?? null
	);
}

export async function getQuiltVersions(): Promise<FabricGameVersion[]> {
	return (
		(await invokeWithFallback<FabricGameVersion[]>(
			"get_quilt_versions",
			null,
		)) ?? []
	);
}

export async function getQuiltLoaderVersions(
	gameVersion: string,
): Promise<LoaderVersion[]> {
	return (
		(await invokeWithFallback<LoaderVersion[]>(
			"get_quilt_loader_versions",
			{ gameVersion },
		)) ?? []
	);
}

export async function downloadQuilt(
	gameVersion: string,
	loaderVersion?: string,
): Promise<string | null> {
	return (
		(await invokeWithFallback<string>("download_quilt", {
			gameVersion,
			loaderVersion: loaderVersion ?? null,
		})) ?? null
	);
}
