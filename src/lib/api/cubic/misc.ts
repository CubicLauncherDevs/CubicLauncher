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

export async function getDownloadQueue(): Promise<
	{
		version: string;
		status: string;
		current: number;
		total: number;
	}[]
> {
	return (
		(await invokeWithFallback<
			{
				version: string;
				status: string;
				current: number;
				total: number;
			}[]
		>("get_download_queue", null)) ?? []
	);
}
