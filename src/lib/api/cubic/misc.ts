import { invoke } from "@tauri-apps/api/core";
import { invokeVoid, invokeWithFallback } from "./invoke";

export async function openUrl(url: string): Promise<void> {
	return invokeVoid("open_url", { url });
}

export async function getInstanceScreenshotDir(
	instanceId: string,
): Promise<string> {
	return await invoke<string>("get_instance_screenshot_dir", { instanceId });
}

export type DownloadQueueStatus =
	"pending" | "downloading" | "done" | { error: string };

export interface DownloadQueueSnapshot {
	version: string;
	status: DownloadQueueStatus;
	current: number;
	total: number;
}

export async function getDownloadQueue(): Promise<DownloadQueueSnapshot[]> {
	return (
		(await invokeWithFallback<DownloadQueueSnapshot[]>(
			"get_download_queue",
			null,
		)) ?? []
	);
}
