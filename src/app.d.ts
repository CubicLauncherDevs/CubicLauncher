declare const __APP_VERSION__: string;

interface Window {
	__cubicBooted?: boolean;
}

declare module "@static/icons/*.svg?raw" {
	const content: string;
	export default content;
}
