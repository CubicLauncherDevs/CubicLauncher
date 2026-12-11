import { invoke } from "@tauri-apps/api/core";
import type {
	DeviceCode,
	MinecraftUser,
	YggdrasilServerInfo,
} from "#lib/types/types.js";
import { invokeVoid, invokeWithFallback } from "./invoke";

export async function getDeviceCode(): Promise<DeviceCode> {
	return await invoke<DeviceCode>("get_device_code");
}

export async function authenticateWithDeviceCode(
	deviceCode: string,
	interval: number,
	expiresIn: number,
): Promise<MinecraftUser> {
	return await invoke<MinecraftUser>("authenticate_with_device_code", {
		deviceCode,
		interval,
		expiresIn,
	});
}

export async function startWebviewAuth(): Promise<MinecraftUser> {
	return await invoke<MinecraftUser>("start_webview_auth");
}

export async function logout(): Promise<void> {
	return invokeVoid("logout");
}

export async function switchUser(idx: number): Promise<MinecraftUser | null> {
	return (
		(await invokeWithFallback<MinecraftUser>("switch_user", { idx })) ??
		null
	);
}

export async function removeUser(uuid: string): Promise<void> {
	return invokeVoid("remove_user", { uuid });
}

export async function getAvatarImage(uuid: string): Promise<string> {
	return invoke<string>("get_avatar_image", { uuid });
}

export async function getYggdrasilServerInfo(
	url: string,
): Promise<YggdrasilServerInfo> {
	return await invoke<YggdrasilServerInfo>("get_yggdrasil_server_info", {
		url,
	});
}

export async function yggdrasilAuthenticate(
	serverUrl: string,
	username: string,
	password: string,
): Promise<MinecraftUser> {
	return await invoke<MinecraftUser>("yggdrasil_authenticate", {
		serverUrl,
		username,
		password,
	});
}
