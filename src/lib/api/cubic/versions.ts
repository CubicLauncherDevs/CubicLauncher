import type { MinecraftVersion } from "#lib/types/types.js";
import { invokeVoid, invokeWithFallback } from "./invoke";

export async function getInstalledVersions(): Promise<string[]> {
	return (
		(await invokeWithFallback<string[]>("get_installed_versions", null)) ??
		[]
	);
}

export async function getAvailableVersions(): Promise<MinecraftVersion[]> {
	return (
		(await invokeWithFallback<MinecraftVersion[]>(
			"get_available_versions",
			null,
		)) ?? []
	);
}

export async function refreshAvailableVersions(): Promise<MinecraftVersion[]> {
	return (
		(await invokeWithFallback<MinecraftVersion[]>(
			"refresh_versions",
			null,
		)) ?? []
	);
}

export async function addToQueue(version: string): Promise<void> {
	return invokeVoid("add_to_queue", { version });
}
