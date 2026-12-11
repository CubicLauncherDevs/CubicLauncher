import { invokeVoid } from "./invoke";

export async function initDiscordPresence(): Promise<void> {
	return invokeVoid("init_discord_presence");
}

export async function shutdownDiscordPresence(): Promise<void> {
	return invokeVoid("shutdown_discord_presence");
}

export async function setDiscordPresenceStrings(
	playing: string,
	idle: string,
): Promise<void> {
	return invokeVoid("set_discord_presence_strings", { playing, idle });
}
