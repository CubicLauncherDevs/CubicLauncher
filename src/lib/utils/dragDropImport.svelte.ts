export interface DragDropHandlers {
	/** `.zip`: puede ser un tema o el zip de una instancia. */
	onZip: (path: string) => void;
	/** `.mrpack`: abre el creador de instancia con el modpack cargado. */
	onMrpack: (path: string) => void;
	/** `.cbth`: tema empaquetado. */
	onCbth: (path: string) => void;
}

/**
 * Eventos de arrastre de la ventana Tauri. El clasificado por extensión queda
 * acá; cada callback decide cómo importar el archivo.
 */
export function useDragDropImport(handlers: DragDropHandlers) {
	let isDragOver = $state(false);
	let dragPaths = $state<string[]>([]);
	let destroyed = false;
	let unlisten: (() => void) | undefined;

	async function listen() {
		try {
			const { getCurrentWebview } =
				await import("@tauri-apps/api/webview");
			if (destroyed) return;
			const webview = getCurrentWebview();
			unlisten = await webview.onDragDropEvent((event) => {
				if (destroyed) return;
				if (event.payload.type === "enter") {
					const payload = event.payload as { paths: string[] };
					dragPaths = payload.paths ?? [];
					isDragOver =
						dragPaths.length > 0 &&
						dragPaths.some(
							(p) =>
								p.endsWith(".mrpack") ||
								p.endsWith(".zip") ||
								p.endsWith(".cbth"),
						);
				} else if (event.payload.type === "leave") {
					isDragOver = false;
					dragPaths = [];
				} else if (event.payload.type === "drop") {
					isDragOver = false;
					const paths =
						(event.payload as { paths: string[] }).paths ?? [];
					const zipFile = paths.find((p: string) =>
						p.endsWith(".zip"),
					);
					const mrpackFile = paths.find((p: string) =>
						p.endsWith(".mrpack"),
					);
					const cbth = paths.find((p: string) => p.endsWith(".cbth"));
					if (zipFile) {
						handlers.onZip(zipFile);
					} else if (mrpackFile) {
						handlers.onMrpack(mrpackFile);
					} else if (cbth) {
						handlers.onCbth(cbth);
					}
					dragPaths = [];
				}
			});
			if (destroyed) unlisten();
		} catch (e) {
			console.warn("Drag-drop not available:", e);
		}
	}

	function destroy() {
		destroyed = true;
		unlisten?.();
		unlisten = undefined;
	}

	return {
		get isDragOver() {
			return isDragOver;
		},
		get dragPaths() {
			return dragPaths;
		},
		listen,
		destroy,
	};
}
