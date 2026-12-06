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
		__memo(() => import('./nodes/1.js')),
		__memo(() => import('./nodes/2.js')),
		__memo(() => import('./nodes/3.js'))
	],
	remotes: {
		
	},
	routes: [
		{
			id: "/",
			pattern: /^\/$/,
			params: [],
			page: { layouts: [0,], errors: [1,], leaf: 2 },
			endpoint: null
		},
		{
			id: "/preview",
			pattern: /^\/preview\/?$/,
			params: [],
			page: { layouts: [0,], errors: [1,], leaf: 3 },
			endpoint: null
		}
	],
	prerendered_routes: new Set([]),
	matchers: async () => {
		return {};
	},
	server_assets: {}
}
})();
