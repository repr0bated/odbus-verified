export const manifest = (() => {
function __memo(fn) {
	let value;
	return () => value ??= (value = fn());
}

return {
	app_dir: "assets",
	app_path: "assets",
	assets: new Set([]),
	mime_types: {},
	client: {start:"assets/immutable/entry/start.DPBBH2oO.js",app:"assets/immutable/entry/app.DVcC8_RF.js",imports:["assets/immutable/entry/start.DPBBH2oO.js","assets/immutable/entry/payload.DSmR2FwN.js","assets/immutable/chunks/DclECHGd.js","assets/immutable/chunks/DfQW63du.js","assets/immutable/chunks/zkiHyP-T.js","assets/immutable/chunks/D0PVhfYh.js","assets/immutable/entry/app.DVcC8_RF.js"],stylesheets:[],fonts:[],uses_env_dynamic_public:false},
	
	nodes: [
		__memo(() => import('./nodes/0.js')),
		__memo(() => import('./nodes/1.js'))
	],
	remotes: {
		
	},
	routes: [
		
	],
	prerendered_routes: new Set(["/","/preview"]),
	matchers: async () => {
		return {};
	},
	server_assets: {}
}
})();
