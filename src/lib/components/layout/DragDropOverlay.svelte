<script lang="ts">
	import { t } from "#lib/i18n/index.js";
	import Icon from "#lib/icons/Icon.svelte";
</script>

<div class="drag-overlay">
	<div class="drag-overlay-content">
		<div class="drag-icon">
			<Icon name="instance:box" size={48} />
		</div>
		<h2>{t("main.dropOverlayTitle")}</h2>
		<p>{t("main.dropOverlayDesc")}</p>
	</div>
</div>

<style>
	.drag-overlay {
		position: fixed;
		inset: 0;
		z-index: 9999;
		background: var(--bg-overlay);
		display: flex;
		align-items: center;
		justify-content: center;
		backdrop-filter: blur(var(--backdrop-blur-overlay, 4px));
	}

	.drag-overlay-content {
		text-align: center;
		color: var(--media-overlay-text);
	}

	.drag-overlay-content .drag-icon {
		display: flex;
		justify-content: center;
		align-items: center;
		margin-bottom: 16px;
	}

	.drag-overlay-content h2 {
		font-size: 1.5rem;
		margin-bottom: 8px;
	}

	.drag-overlay-content p {
		font-size: 0.9rem;
		opacity: 0.8;
	}
</style>
