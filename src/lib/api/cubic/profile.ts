import { invoke } from "@tauri-apps/api/core";
import type {
	ElySkinProfile,
	MinecraftProfileResponse,
	YggdrasilSkinProfile,
} from "#lib/types/types.js";
import { invokeThrowingSilent, invokeWithFallback } from "./invoke";

export async function getMinecraftProfile(
	uuid: string,
): Promise<MinecraftProfileResponse | null> {
	return (
		(await invokeWithFallback<MinecraftProfileResponse>(
			"get_minecraft_profile",
			{ uuid },
		)) ?? null
	);
}

export async function getSkinPreviewData(filePath: string): Promise<string> {
	return invoke<string>("read_skin_preview_data", { filePath });
}

export async function getElySkinProfile(uuid: string): Promise<ElySkinProfile> {
	return invoke<ElySkinProfile>("get_ely_skin_profile", { uuid });
}

export async function getYggdrasilSkinProfile(
	uuid: string,
): Promise<YggdrasilSkinProfile> {
	return invoke<YggdrasilSkinProfile>("get_yggdrasil_skin_profile", {
		uuid,
	});
}

export async function uploadYggdrasilSkin(
	uuid: string,
	filePath: string,
	model: "classic" | "slim",
): Promise<void> {
	return invoke<void>("upload_yggdrasil_skin", { uuid, filePath, model });
}

export async function uploadYggdrasilSkinUrl(
	uuid: string,
	skinUrl: string,
	model: "classic" | "slim",
): Promise<void> {
	return invoke<void>("upload_yggdrasil_skin_url", { uuid, skinUrl, model });
}

export async function uploadSkinFile(
	uuid: string,
	filePath: string,
	model: "slim" | "classic",
): Promise<void> {
	return invokeThrowingSilent("upload_skin_file", {
		uuid,
		filePath,
		model,
	});
}

export async function uploadSkinUrl(
	uuid: string,
	skinUrl: string,
	variant: "slim" | "classic",
): Promise<void> {
	return invokeThrowingSilent("upload_skin_url", {
		uuid,
		skinUrl,
		variant,
	});
}

export async function equipCape(uuid: string, capeId: string): Promise<void> {
	return invokeThrowingSilent("equip_cape", { uuid, capeId });
}

export async function unequipCape(uuid: string): Promise<void> {
	return invokeThrowingSilent("unequip_cape", { uuid });
}
