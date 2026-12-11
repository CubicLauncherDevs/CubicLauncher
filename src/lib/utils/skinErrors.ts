import { t } from "#lib/i18n/index.js";
import { rawTextureError } from "#lib/utils/skin3dStage.js";

export function describeTextureError(error: unknown, url: string): string {
	const message = rawTextureError(error);
	if (message !== null) return message;
	return url.startsWith("data:")
		? t("userMenu.skinCape.textureLoadErrorEmbedded")
		: t("userMenu.skinCape.textureLoadError", { url });
}
