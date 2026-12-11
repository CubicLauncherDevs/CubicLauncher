import type { Settings } from "#lib/types/types.js";
import { invokeWithFallback, invokeVoid } from "./invoke";

export async function getSettings(): Promise<Settings | null> {
	return (await invokeWithFallback<Settings>("get_settings", null)) ?? null;
}

export async function updateSettings(settings: Settings): Promise<void> {
	return invokeVoid("update_settings", { newSettings: settings });
}

export async function getRecommendedRam(): Promise<{
	total_gb: number;
	min_gb: number;
	max_gb: number;
}> {
	const fallback = { total_gb: 8, min_gb: 1, max_gb: 2 };
	return (
		(await invokeWithFallback<{
			total_gb: number;
			min_gb: number;
			max_gb: number;
		}>("get_recommended_ram", null, fallback)) ?? fallback
	);
}
